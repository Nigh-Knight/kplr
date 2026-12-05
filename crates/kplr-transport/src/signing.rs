use std::collections::BTreeMap;

use hmac::{Hmac, Mac};
use kplr_core::Result;
use reqwest::{
    header::{HeaderMap, HeaderValue, AUTHORIZATION},
    Method, Url,
};
use sha2::{Digest, Sha256};

use crate::config::invalid;

// No Debug: both credentials and signed headers are sensitive.
pub(crate) struct Credentials {
    pub access: String,
    pub secret: String,
    pub token: Option<String>,
    pub region: String,
}

pub(crate) fn timestamp(milliseconds: u64) -> Result<String> {
    let seconds =
        i64::try_from(milliseconds / 1000).map_err(|_| invalid("invalid signing time"))?;
    let time = time::OffsetDateTime::from_unix_timestamp(seconds)
        .map_err(|_| invalid("invalid signing time"))?;
    if !(1970..=9999).contains(&time.year()) {
        return Err(invalid("invalid signing time"));
    }
    Ok(format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        time.year(),
        u8::from(time.month()),
        time.day(),
        time.hour(),
        time.minute(),
        time.second()
    ))
}

fn encode(bytes: &[u8], slash: bool) -> String {
    const HEX: &[u8] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) || (slash && b == b'/') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 15) as usize] as char);
        }
    }
    out
}

fn canonical_path(url: &Url) -> String {
    // Preserve segment separators, including a percent-encoded slash within a segment.
    url.path()
        .split('/')
        .map(|s| {
            encode(
                &percent_encoding::percent_decode_str(s).collect::<Vec<_>>(),
                false,
            )
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn canonical_query(url: &Url) -> String {
    let Some(query) = url.query().filter(|q| !q.is_empty()) else {
        return String::new();
    };
    let mut pairs: Vec<_> = query
        .split('&')
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            // Unlike form decoding, literal '+' is a plus, not a space.
            (
                encode(
                    &percent_encoding::percent_decode_str(key).collect::<Vec<_>>(),
                    false,
                ),
                encode(
                    &percent_encoding::percent_decode_str(value).collect::<Vec<_>>(),
                    false,
                ),
            )
        })
        .collect();
    pairs.sort();
    pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn hmac(key: &[u8], value: &[u8]) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(value);
    mac.finalize().into_bytes().to_vec()
}

pub(crate) fn header(value: &str) -> Result<HeaderValue> {
    HeaderValue::from_str(value).map_err(|_| invalid("invalid HTTP header value"))
}

/// Sign the exact URL/method/body and conditional headers sent on the wire.
/// Host is canonicalized here but left to reqwest/Fetch to transmit (forbidden in browsers).
pub(crate) fn sign(
    method: &Method,
    url: &Url,
    headers: &mut HeaderMap,
    body: &[u8],
    credentials: &Credentials,
    date: &str,
) -> Result<()> {
    if date.len() != 16 || !date.is_ascii() {
        return Err(invalid("invalid signing date"));
    }
    let payload_hash = hex::encode(Sha256::digest(body));
    headers.insert("x-amz-date", header(date)?);
    headers.insert("x-amz-content-sha256", header(&payload_hash)?);
    if let Some(token) = &credentials.token {
        let mut value = header(token)?;
        value.set_sensitive(true);
        headers.insert("x-amz-security-token", value);
    }
    let host = &url[url::Position::BeforeHost..url::Position::AfterPort];
    let mut canonical = BTreeMap::from([("host".to_owned(), host.to_owned())]);
    for name in headers.keys() {
        let values = headers
            .get_all(name)
            .iter()
            .map(|value| {
                let text = value
                    .to_str()
                    .map_err(|_| invalid("invalid signing header"))?;
                Ok(text.split_ascii_whitespace().collect::<Vec<_>>().join(" "))
            })
            .collect::<Result<Vec<_>>>()?;
        canonical.insert(name.as_str().to_owned(), values.join(","));
    }
    let signed_headers = canonical.keys().cloned().collect::<Vec<_>>().join(";");
    let canonical_headers: String = canonical
        .iter()
        .map(|(key, value)| format!("{key}:{value}\n"))
        .collect();
    let request = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        method.as_str(),
        canonical_path(url),
        canonical_query(url),
        canonical_headers,
        signed_headers,
        payload_hash
    );
    let day = &date[..8];
    let scope = format!("{day}/{}/s3/aws4_request", credentials.region);
    let to_sign = format!(
        "AWS4-HMAC-SHA256\n{date}\n{scope}\n{}",
        hex::encode(Sha256::digest(request.as_bytes()))
    );
    let date_key = hmac(
        format!("AWS4{}", credentials.secret).as_bytes(),
        day.as_bytes(),
    );
    let region_key = hmac(&date_key, credentials.region.as_bytes());
    let service_key = hmac(&region_key, b"s3");
    let signing_key = hmac(&service_key, b"aws4_request");
    let signature = hex::encode(hmac(&signing_key, to_sign.as_bytes()));
    let mut authorization = header(&format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}", credentials.access))?;
    authorization.set_sensitive(true);
    headers.insert(AUTHORIZATION, authorization);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_aws_s3_get_vector() {
        // https://docs.aws.amazon.com/AmazonS3/latest/API/sig-v4-header-based-auth.html
        let credentials = Credentials {
            access: "AKIAIOSFODNN7EXAMPLE".into(),
            secret: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
            token: None,
            region: "us-east-1".into(),
        };
        let mut headers = HeaderMap::new();
        headers.insert("range", HeaderValue::from_static("bytes=0-9"));
        sign(
            &Method::GET,
            &Url::parse("https://examplebucket.s3.amazonaws.com/test.txt").unwrap(),
            &mut headers,
            b"",
            &credentials,
            "20130524T000000Z",
        )
        .unwrap();
        assert!(headers[AUTHORIZATION].to_str().unwrap().ends_with(
            "Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        ));
        assert!(headers[AUTHORIZATION].is_sensitive());
        assert!(!headers.contains_key("host"));
    }

    #[test]
    fn canonical_query_sorts_encoded_pairs_and_preserves_plus() {
        let url =
            Url::parse("https://example.com/a%20b/c%2Fd?z=last&tag=b&tag=a&acl&x=+&x=%20&%C3%A9=1")
                .unwrap();
        assert_eq!(canonical_path(&url), "/a%20b/c%2Fd");
        assert_eq!(
            canonical_query(&url),
            "%C3%A9=1&acl=&tag=a&tag=b&x=%20&x=%2B&z=last"
        );
    }

    #[test]
    fn path_style_put_matches_independent_python_hmac_oracle() {
        let credentials = Credentials {
            access: "synthetic-access".into(),
            secret: "synthetic-secret".into(),
            token: Some("synthetic-token".into()),
            region: "auto".into(),
        };
        let mut headers = HeaderMap::new();
        headers.insert(
            "content-type",
            HeaderValue::from_static("application/octet-stream"),
        );
        headers.insert("if-match", HeaderValue::from_static("\"old-tag\""));
        sign(
            &Method::PUT,
            &Url::parse(
                "https://objects.example.test:9443/bucket/kplr-v1/a.txt?tag=z&x=+&tag=a&a=1",
            )
            .unwrap(),
            &mut headers,
            b"hello",
            &credentials,
            "20260102T030405Z",
        )
        .unwrap();
        assert!(headers[AUTHORIZATION].to_str().unwrap().ends_with(
            "Signature=1f37661d27b45faebe28548dac6e65542087bee2f23c1530250a9d4929d829e0"
        ));
        assert!(headers["x-amz-security-token"].is_sensitive());
    }

    #[test]
    fn portable_time_is_utc() {
        assert_eq!(timestamp(0).unwrap(), "19700101T000000Z");
        assert_eq!(timestamp(1_369_353_600_000).unwrap(), "20130524T000000Z");
        assert!(timestamp(u64::MAX).is_err());
    }
}
