use super::*;

fn dev() -> ProviderConfig {
    dev_config("http://127.0.0.1:8787", [7; 32])
        .providers
        .remove(0)
}

fn s3() -> ProviderConfig {
    ProviderConfig {
        id: "r2".into(),
        label: "R2 test".into(),
        failure_domain: "cloudflare".into(),
        kind: "s3".into(),
        endpoint: "https://0123456789abcdef0123456789abcdef.r2.cloudflarestorage.com".into(),
        bucket: Some("test-bucket".into()),
        region: Some("auto".into()),
        access_key: Some("synthetic-access".into()),
        secret_key: Some("synthetic-secret".into()),
        session_token: None,
    }
}

#[test]
fn endpoints_reject_injection_and_insecure_remote_access() {
    for value in [
        "http://example.com",
        "https://user:pass@example.com",
        "https://example.com?x=1",
        "https://example.com#x",
        "https://example.com/a/../b",
        "https://example.com/a/./b",
        "https://example.com/%2e%2e/b",
        "https://example.com/a\\b",
        " https://example.com",
        "https://example.com/\r\nx",
        "https://example.com/a//b",
        "file:///tmp/store",
    ] {
        assert!(config::validate_endpoint(value, false).is_err());
    }
    for value in [
        "http://example.com",
        "http://127.0.0.1.example.com",
        "https://localhost.example.com",
    ] {
        assert!(config::validate_endpoint(value, true).is_err());
    }
    for value in [
        "http://127.0.0.1:8787",
        "http://[::1]:8787",
        "http://localhost:8787",
    ] {
        assert!(config::validate_endpoint(value, true).is_ok());
    }
    assert_eq!(
        config::validate_endpoint("http://localhost:8787", true)
            .unwrap()
            .host_str(),
        Some("127.0.0.1")
    );
}

#[test]
fn untrusted_catalog_keys_never_change_url_structure() {
    let store = HttpStore::new(&dev()).unwrap();
    for key in [
        "",
        ".",
        "..",
        "../a",
        "a/../b",
        "/absolute",
        "a//b",
        "a/",
        "a?x=1",
        "a#f",
        "a%2fb",
        "a\\b",
        "a\nb",
        "https://evil.test/x",
        "é",
        "a b",
    ] {
        assert!(store.object_url(key).is_err());
    }
    assert!(store.object_url(&"x".repeat(1025)).is_err());
    assert_eq!(
        store.object_url("chunks/abc-12_34.bin").unwrap().as_str(),
        "http://127.0.0.1:8787/stores/local-a/objects/kplr-v1/chunks/abc-12_34.bin"
    );
    let store = HttpStore::new(&s3()).unwrap();
    assert_eq!(
        store.object_url("catalog.enc").unwrap().path(),
        "/test-bucket/kplr-v1/catalog.enc"
    );
}

#[test]
fn config_validation_preserves_catalog_safety() {
    let config = dev_config("http://127.0.0.1:8787/", [7; 32]);
    assert!(config.engine().is_ok());
    assert_eq!(config.providers.len(), 4);
    let mut bad = config.clone();
    bad.key = "SECRET-invalid-key".into();
    let error = bad.engine().err().unwrap();
    assert!(!error.to_string().contains("SECRET"));
    let mut bad = config.clone();
    bad.primary = "missing".into();
    assert!(bad.engine().is_err());
    let mut bad = config.clone();
    bad.recovery = Some(bad.primary.clone());
    assert!(bad.engine().is_err());
    let mut bad = config.clone();
    bad.providers[1].id = bad.providers[0].id.clone();
    assert!(bad.engine().is_err());
    let mut bad = config.clone();
    bad.providers[1].endpoint = bad.providers[0].endpoint.clone();
    assert!(bad.engine().is_err());
    let mut bad = config.clone();
    bad.providers[0].secret_key = Some("secret".into());
    assert!(bad.engine().is_err());
    let mut r2 = s3();
    r2.region = Some("us-east-1".into());
    assert!(HttpStore::new(&r2).is_err());
    for bucket in [
        "",
        "a",
        "../x",
        "UPPER",
        "a.b?query",
        "192.168.1.1",
        "a..b",
        "a/b",
    ] {
        let mut bad = s3();
        bad.bucket = Some(bucket.into());
        assert!(HttpStore::new(&bad).is_err());
    }
    let mut bad = s3();
    bad.access_key = Some("key/credential-injection".into());
    assert!(HttpStore::new(&bad).is_err());
    let mut bad = s3();
    bad.session_token = Some("token\r\nHost: evil".into());
    assert!(HttpStore::new(&bad).is_err());
    let r2_config = ConnectionConfig {
        key: config.key.clone(),
        primary: "r2".into(),
        recovery: None,
        providers: vec![s3()],
    };
    assert!(r2_config.engine().is_ok());
    let mut generic = r2_config.clone();
    generic.providers[0].endpoint = "https://s3.example.com".into();
    let error = generic.engine().err().unwrap().to_string();
    assert!(error.contains("atomic conditional PUT is not qualified"));
    let mut with_blob = config.clone();
    with_blob.providers.push(generic.providers.remove(0));
    assert!(with_blob.engine().is_ok());
    with_blob.recovery = Some("r2".into());
    assert!(with_blob.engine().is_err());
    for endpoint in [
        "https://r2.cloudflarestorage.com.evil.test",
        "https://evil.r2.cloudflarestorage.com",
        "https://0123456789abcdef0123456789abcdef.r2.cloudflarestorage.com:9443",
        "https://0123456789abcdef0123456789abcdef.r2.cloudflarestorage.com/proxy",
    ] {
        let mut bad = r2_config.clone();
        bad.providers[0].endpoint = endpoint.into();
        assert!(bad.engine().is_err());
    }
}

#[test]
fn condition_headers_are_signed_and_exact() {
    let store = HttpStore::new(&s3()).unwrap();
    let request = store
        .request(
            Method::PUT,
            "catalog",
            vec![1, 2, 3],
            PutCondition::Match("\"previous\"".into()),
        )
        .unwrap();
    assert_eq!(request.headers()[IF_MATCH], "\"previous\"");
    assert!(!request.headers().contains_key(IF_NONE_MATCH));
    let auth = request.headers()["authorization"].to_str().unwrap();
    assert!(
        auth.contains("SignedHeaders=content-type;host;if-match;x-amz-content-sha256;x-amz-date")
    );
    assert!(!request.headers().contains_key("host"));
    assert!(!request.headers().contains_key("content-length"));
    let request = store
        .request(Method::PUT, "catalog", vec![], PutCondition::Absent)
        .unwrap();
    assert_eq!(request.headers()[IF_NONE_MATCH], "*");
    assert!(request.headers()["authorization"]
        .to_str()
        .unwrap()
        .contains(";if-none-match;"));
    for etag in [
        "",
        "*",
        "raw",
        "W/\"weak\"",
        "\"one\", \"two\"",
        "\"x\r\nInjected: yes\"",
    ] {
        assert!(store
            .request(
                Method::PUT,
                "catalog",
                vec![],
                PutCondition::Match(etag.into())
            )
            .is_err());
    }
}

#[test]
fn error_mapping_never_echoes_provider_data_or_makes_conflicts_retryable() {
    for (status, expected) in [
        (404, "notfound"),
        (409, "conflict"),
        (412, "conflict"),
        (401, "unauthorized"),
        (403, "unauthorized"),
        (429, "limited"),
        (507, "quota"),
        (503, "unavailable"),
    ] {
        let error = map_status(
            StatusCode::from_u16(status).unwrap(),
            b"SECRET signed-url private-filename",
        );
        let actual = match error {
            Error::NotFound => "notfound",
            Error::Conflict => "conflict",
            Error::Unauthorized => "unauthorized",
            Error::RateLimited => "limited",
            Error::Quota => "quota",
            Error::Unavailable => "unavailable",
            _ => "unexpected",
        };
        assert_eq!(actual, expected);
        assert!(!error.to_string().contains("SECRET"));
    }
    for code in [
        "ExpiredToken",
        "InvalidToken",
        "RequestExpired",
        "TokenRefreshRequired",
        "RequestTimeTooSkewed",
    ] {
        let body = format!("<Error><Code>{code}</Code><Message>SECRET</Message></Error>");
        let error = map_status(StatusCode::BAD_REQUEST, body.as_bytes());
        assert!(matches!(error, Error::Unauthorized));
        assert_eq!(retry_class(&error), RetryClass::RefreshCredentials);
    }
    assert_eq!(
        retry_class(&Error::Conflict),
        RetryClass::ReloadAndResolveConflict
    );
    assert_eq!(
        retry_class(&Error::Unavailable),
        RetryClass::BackoffAndReconcileWrites
    );
    assert_eq!(retry_class(&Error::Quota), RetryClass::Never);
    assert!(matches!(
        map_status(StatusCode::SERVICE_UNAVAILABLE, b"<Code>SlowDown</Code>"),
        Error::RateLimited
    ));
    assert!(matches!(
        map_status(StatusCode::BAD_REQUEST, b"<Code>QuotaExceeded</Code>"),
        Error::Quota
    ));
    assert!(!map_status(StatusCode::BAD_REQUEST, b"SECRET")
        .to_string()
        .contains("SECRET"));
}

#[test]
fn etags_are_required_not_synthesized() {
    assert!(etag(&HeaderMap::new()).is_err());
    let mut headers = HeaderMap::new();
    headers.insert(ETAG, signing::header("\"opaque-2\"").unwrap());
    assert_eq!(etag(&headers).unwrap(), "\"opaque-2\"");
    headers.append(ETAG, signing::header("\"second\"").unwrap());
    assert!(etag(&headers).is_err());
}

// Synthetic loopback only; never connects to a provider/account.
#[cfg(not(target_arch = "wasm32"))]
mod network {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    async fn server(responses: Vec<Vec<u8>>) -> (HttpStore, tokio::task::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = dev();
        config.endpoint = format!("http://{}/stores/local-a", listener.local_addr().unwrap());
        let handle = tokio::spawn(async move {
            let mut seen = Vec::new();
            for response in responses {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 4096];
                loop {
                    let count = stream.read(&mut buffer).await.unwrap();
                    if count == 0 {
                        break;
                    }
                    request.extend_from_slice(&buffer[..count]);
                    if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..end]);
                        let length = headers
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .and_then(|s| s.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        if request.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                seen.push(String::from_utf8_lossy(&request).into_owned());
                let _ = stream.write_all(&response).await;
                let _ = stream.shutdown().await;
            }
            seen
        });
        (HttpStore::new(&config).unwrap(), handle)
    }

    #[tokio::test]
    async fn real_http_transmits_conditional_headers_and_round_trips() {
        let (store, server) = server(vec![
            b"HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec(),
            b"HTTP/1.1 200 OK\r\nETag: \"v2\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec(),
            b"HTTP/1.1 200 OK\r\nETag: \"v2\"\r\nContent-Length: 3\r\nConnection: close\r\n\r\nxyz"
                .to_vec(),
            b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".to_vec(),
        ])
        .await;
        assert_eq!(
            store
                .put("catalog", b"abc".to_vec(), PutCondition::Absent)
                .await
                .unwrap(),
            "\"v1\""
        );
        assert_eq!(
            store
                .put(
                    "catalog",
                    b"xyz".to_vec(),
                    PutCondition::Match("\"v1\"".into())
                )
                .await
                .unwrap(),
            "\"v2\""
        );
        let object = store.get("catalog").await.unwrap();
        assert_eq!(object.bytes, b"xyz");
        assert_eq!(object.etag, "\"v2\"");
        store.delete("catalog").await.unwrap();
        let seen = server.await.unwrap();
        assert!(seen[0].starts_with("PUT /stores/local-a/objects/kplr-v1/catalog HTTP/1.1"));
        assert!(seen[0].contains("if-none-match: *\r\n"));
        assert!(seen[1].contains("if-match: \"v1\"\r\n"));
    }

    #[tokio::test]
    async fn redirect_is_not_followed() {
        let destination = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (store, server) = server(vec![format!("HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{}/leak\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", destination.local_addr().unwrap()).into_bytes()]).await;
        assert!(matches!(
            store.put("catalog", vec![1], PutCondition::Absent).await,
            Err(Error::Invalid(_))
        ));
        assert_eq!(server.await.unwrap().len(), 1);
        assert!(
            tokio::time::timeout(Duration::from_millis(100), destination.accept())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn conflicts_are_returned_without_retry() {
        let (store, server) = server(vec![b"HTTP/1.1 412 Precondition Failed\r\nContent-Length: 6\r\nConnection: close\r\n\r\nSECRET".to_vec()]).await;
        assert!(matches!(
            store.put("catalog", vec![], PutCondition::Absent).await,
            Err(Error::Conflict)
        ));
        assert_eq!(server.await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn missing_etag_and_truncated_response_fail() {
        for response in [
            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            b"HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: 10\r\nConnection: close\r\n\r\nx"
                .to_vec(),
        ] {
            let (store, server) = server(vec![response]).await;
            assert!(store.get("catalog").await.is_err());
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn request_timeout_is_redacted() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config = dev();
        config.endpoint = format!("http://{}/stores/local-a", listener.local_addr().unwrap());
        let store = HttpStore::new(&config).unwrap();
        let server = tokio::spawn(async move {
            let (_stream, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_millis(150)).await;
        });
        let mut request = store
            .request(Method::GET, "private-object", vec![], PutCondition::Any)
            .unwrap();
        assert_eq!(request.timeout(), Some(&REQUEST_TIMEOUT));
        *request.timeout_mut() = Some(Duration::from_millis(30));
        let error = store.execute(request).await.err().unwrap();
        assert!(matches!(error, Error::Unavailable));
        assert!(!error.to_string().contains("private-object"));
        assert!(!error.to_string().contains("127.0.0.1"));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn missing_put_etag_and_oversized_errors_fail_safely() {
        let (store, task) = server(vec![
            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        ])
        .await;
        assert!(matches!(
            store.put("catalog", vec![], PutCondition::Absent).await,
            Err(Error::Invalid(_))
        ));
        task.await.unwrap();
        let response = format!(
            "HTTP/1.1 403 Forbidden\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            MAX_ERROR_BYTES + 1
        )
        .into_bytes();
        let (store, task) = server(vec![response]).await;
        assert!(matches!(
            store.get("catalog").await,
            Err(Error::Unauthorized)
        ));
        task.await.unwrap();
    }

    #[tokio::test]
    async fn received_sizes_are_bounded_with_and_without_content_length() {
        let oversized = format!(
            "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            MAX_OBJECT_BYTES + 1
        )
        .into_bytes();
        let mut streamed = b"HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n".to_vec();
        streamed.resize(streamed.len() + MAX_OBJECT_BYTES + 1, b'x');
        for response in [oversized, streamed] {
            let (store, server) = server(vec![response]).await;
            assert!(matches!(store.get("catalog").await, Err(Error::Invalid(_))));
            server.await.unwrap();
        }
    }
}
