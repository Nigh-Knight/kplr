use std::{collections::HashSet, rc::Rc};

use kplr_core::{parse_key, Engine, Error, Result, StoreHandle};
use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::HttpStore;

// Deliberately no Debug: these values include the vault key and provider secrets.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionConfig {
    pub key: String,
    pub primary: String,
    pub recovery: Option<String>,
    pub providers: Vec<ProviderConfig>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    pub id: String,
    pub label: String,
    pub failure_domain: String,
    pub kind: String,
    pub endpoint: String,
    pub bucket: Option<String>,
    pub region: Option<String>,
    pub access_key: Option<String>,
    pub secret_key: Option<String>,
    pub session_token: Option<String>,
}

pub(crate) fn invalid(message: &'static str) -> Error {
    Error::Invalid(message.into())
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}

impl ConnectionConfig {
    /// Build an engine without doing network I/O. Configuration is never logged.
    pub fn engine(&self) -> Result<Engine> {
        let key = parse_key(&self.key).map_err(|_| invalid("invalid vault key"))?;
        if self.providers.is_empty() || self.providers.len() > 32 {
            return Err(invalid("configuration requires between 1 and 32 providers"));
        }
        let mut ids = HashSet::new();
        let mut locations = HashSet::new();
        let mut stores = Vec::with_capacity(self.providers.len());
        for provider in &self.providers {
            let endpoint = provider.validate()?;
            if !ids.insert(provider.id.as_str()) {
                return Err(invalid("duplicate provider ID"));
            }
            if !locations.insert((endpoint.to_string(), provider.bucket.as_deref())) {
                return Err(invalid("providers must use distinct storage locations"));
            }
            if (provider.id == self.primary || self.recovery.as_ref() == Some(&provider.id))
                && provider.kind == "s3"
                && !is_r2(&endpoint)
            {
                return Err(invalid("catalog primary/recovery requires dev or Cloudflare R2: atomic conditional PUT is not qualified for this S3 endpoint"));
            }
            stores.push(StoreHandle {
                id: provider.id.clone(),
                label: provider.label.clone(),
                failure_domain: provider.failure_domain.clone(),
                store: Rc::new(HttpStore::new(provider)?),
            });
        }
        if !ids.contains(self.primary.as_str()) {
            return Err(invalid("primary provider does not exist"));
        }
        if let Some(recovery) = &self.recovery {
            if !ids.contains(recovery.as_str()) || recovery == &self.primary {
                return Err(invalid(
                    "recovery must name a different configured provider",
                ));
            }
        }
        Engine::new(key, stores, self.primary.clone(), self.recovery.clone())
    }
}

impl ProviderConfig {
    pub(crate) fn validate(&self) -> Result<Url> {
        if !identifier(&self.id) || !identifier(&self.failure_domain) {
            return Err(invalid("invalid provider ID or failure domain"));
        }
        if self.label.is_empty()
            || self.label.len() > 128
            || self.label.chars().any(char::is_control)
        {
            return Err(invalid("invalid provider label"));
        }
        if self.kind != "dev" && self.kind != "s3" {
            return Err(invalid("provider kind must be dev or s3"));
        }
        let endpoint = validate_endpoint(&self.endpoint, self.kind == "dev")?;
        if self.kind == "dev" {
            if self.bucket.is_some()
                || self.region.is_some()
                || self.access_key.is_some()
                || self.secret_key.is_some()
                || self.session_token.is_some()
            {
                return Err(invalid(
                    "development stores do not accept S3 credentials or options",
                ));
            }
        } else {
            let bucket = self.bucket.as_deref().unwrap_or("");
            if !(3..=63).contains(&bucket.len())
                || !bucket
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b".-".contains(&c))
                || !bucket.as_bytes()[0].is_ascii_alphanumeric()
                || !bucket.as_bytes()[bucket.len() - 1].is_ascii_alphanumeric()
                || bucket.contains("..")
                || bucket.contains(".-")
                || bucket.contains("-.")
                || bucket.parse::<std::net::Ipv4Addr>().is_ok()
            {
                return Err(invalid("invalid S3 bucket"));
            }
            let region = self.region.as_deref().unwrap_or("");
            if !identifier(region) {
                return Err(invalid("S3 region is required"));
            }
            if is_r2(&endpoint) && region != "auto" {
                return Err(invalid("Cloudflare R2 requires region auto"));
            }
            if !self.access_key.as_deref().is_some_and(identifier)
                || !self
                    .secret_key
                    .as_deref()
                    .is_some_and(|s| visible_ascii(s, 256))
                || self
                    .session_token
                    .as_deref()
                    .is_some_and(|s| !visible_ascii(s, 16384))
            {
                return Err(invalid("invalid or missing S3 credentials"));
            }
        }
        Ok(endpoint)
    }
}

fn visible_ascii(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| (33..=126).contains(&b))
}

pub(crate) fn validate_endpoint(value: &str, dev: bool) -> Result<Url> {
    // Check the original spelling before Url normalizes dot segments or backslashes.
    if value.len() > 2048
        || !value.is_ascii()
        || value
            .bytes()
            .any(|b| b <= 32 || b >= 127 || b"\\%?#@".contains(&b))
    {
        return Err(invalid(
            "endpoint must not contain credentials, escapes, query or fragment",
        ));
    }
    let (_, authority_path) = value
        .split_once("://")
        .ok_or_else(|| invalid("invalid endpoint"))?;
    if let Some((_, path)) = authority_path.split_once('/') {
        let path = path.trim_end_matches('/');
        if !path.is_empty() && !safe_key(path) {
            return Err(invalid("invalid endpoint path"));
        }
    }
    let mut url = Url::parse(value).map_err(|_| invalid("invalid endpoint"))?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.host_str().is_none()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid("invalid endpoint authority"));
    }
    let loopback = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain("localhost")) => true,
        _ => false,
    };
    if dev {
        if !loopback || !matches!(url.scheme(), "http" | "https") {
            return Err(invalid(
                "development endpoint must be loopback HTTP or HTTPS",
            ));
        }
        if url.host_str() == Some("localhost") {
            // Pin localhost rather than relying on DNS or host-file resolution.
            url.set_host(Some("127.0.0.1"))
                .map_err(|_| invalid("invalid loopback endpoint"))?;
        }
    } else if url.scheme() != "https" {
        return Err(invalid("remote object stores require HTTPS"));
    }
    let path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&path);
    Ok(url)
}

pub(crate) fn safe_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 1024
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
        && key
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != "..")
}

fn is_r2(endpoint: &Url) -> bool {
    let Some(host) = endpoint.host_str() else {
        return false;
    };
    let Some(prefix) = host.strip_suffix(".r2.cloudflarestorage.com") else {
        return false;
    };
    let account = prefix
        .strip_suffix(".eu")
        .or_else(|| prefix.strip_suffix(".fedramp"))
        .unwrap_or(prefix);
    account.len() == 32
        && account.bytes().all(|c| c.is_ascii_hexdigit())
        && endpoint.port_or_known_default() == Some(443)
        && endpoint.path() == "/"
}

/// Four folders on one loopback server, NOT four independent durability domains.
/// Domain names are deliberately prefixed `simulated-`; this config is for tests/dev only.
pub fn dev_config(base_url: &str, key: [u8; 32]) -> ConnectionConfig {
    ConnectionConfig {
        key: kplr_core::hex_key(&key),
        primary: "local-a".into(),
        recovery: Some("local-b".into()),
        providers: ["local-a", "local-b", "local-c", "spare"]
            .into_iter()
            .map(|id| ProviderConfig {
                id: id.into(),
                label: format!("{id} (simulated)"),
                failure_domain: format!("simulated-{id}"),
                kind: "dev".into(),
                endpoint: format!("{}/stores/{id}", base_url.trim_end_matches('/')),
                bucket: None,
                region: None,
                access_key: None,
                secret_key: None,
                session_token: None,
            })
            .collect(),
    }
}
