//! Synthetic Google-shaped HTTP server, never Google credentials or account data.
use super::*;
use kplr_core::{Engine, Policy, Redundancy, StoreHandle};
use std::{
    collections::BTreeMap,
    rc::Rc,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

const FOLDER: &str = "folder_fixture_01";
const CATALOG: &str = "catalog_fixture_01";
const TOKEN: &str = "synthetic_token_never_real";
#[derive(Clone)]
struct Object {
    metadata: Value,
    bytes: Vec<u8>,
    revision: usize,
}
#[derive(Default)]
struct State {
    objects: BTreeMap<String, Object>,
    sequence: usize,
    ignore_cas: bool,
    accept_duplicate: bool,
    fail_delete: bool,
    tear_read: bool,
    missing_etag: bool,
    paginate: bool,
    fail_after_bootstrap_create: bool,
    duplicate_after_bootstrap_create: bool,
    existing_library: bool,
    error: Option<(u16, &'static str)>,
    requests: Vec<(String, String, String)>,
}
struct Fixture {
    store: DriveStore,
    state: Arc<Mutex<State>>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}
fn config() -> DriveConfig {
    DriveConfig {
        folder_id: FOLDER.into(),
        catalog_id: CATALOG.into(),
        recovery_id: None,
    }
}
fn folder() -> Object {
    Object {
        metadata: json!({"id": FOLDER,"mimeType":FOLDER_MIME,"parents":[{"id":"root"}],"labels":{"trashed":false},"properties":[{"key":"kplr-format","value":"1","visibility":"PRIVATE"},{"key":"kplr-catalog","value":CATALOG,"visibility":"PRIVATE"}]}),
        bytes: vec![],
        revision: 1,
    }
}
fn response(code: u16, body: Vec<u8>) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {code} Fixture\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",body.len()).into_bytes();
    out.extend(body);
    out
}
fn json_response(code: u16, value: Value) -> Vec<u8> {
    response(code, serde_json::to_vec(&value).unwrap())
}
fn error(code: u16, reason: &str) -> Vec<u8> {
    json_response(
        code,
        json!({"error":{"message":"PRIVATE PROVIDER DATA MUST NOT LEAK","errors":[{"reason":reason}]}}),
    )
}
fn handle(state: &mut State, request: &[u8]) -> Vec<u8> {
    let head_end = request.windows(4).position(|b| b == b"\r\n\r\n").unwrap();
    let headers = String::from_utf8_lossy(&request[..head_end]);
    let mut first = headers.lines().next().unwrap().split(' ');
    let method = first.next().unwrap();
    let target = first.next().unwrap();
    let url = url::Url::parse(&format!("http://local{target}")).unwrap();
    let header = |name: &str| {
        headers.lines().skip(1).find_map(|l| {
            l.split_once(':')
                .filter(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.trim().to_owned())
        })
    };
    assert_eq!(
        header("authorization").as_deref(),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    let tag = header("if-match").unwrap_or_default();
    state
        .requests
        .push((method.into(), url.path().into(), tag.clone()));
    if let Some((code, reason)) = state.error {
        return error(code, reason);
    }
    if url.path() == "/drive/v2/files/generateIds" {
        state.sequence += 1;
        return json_response(
            200,
            json!({"ids":[format!("native_fixture_{:08}",state.sequence)]}),
        );
    }
    if method == "GET" && url.path() == "/drive/v2/files" {
        if url
            .query_pairs()
            .any(|(k, v)| k == "spaces" && v == "drive")
        {
            return json_response(
                200,
                if state.existing_library {
                    json!({"items":[{"id":FOLDER}]})
                } else {
                    json!({"items":[]})
                },
            );
        }
        assert!(url
            .query_pairs()
            .any(|(k, v)| k == "spaces" && v == "appDataFolder"));
        assert!(url
            .query_pairs()
            .any(|(k, v)| k == "q" && v.contains("kplr-bootstrap-v1.json")));
        let ids: Vec<_> = state
            .objects
            .iter()
            .filter(|(_, o)| {
                o.metadata["spaces"] == json!(["appDataFolder"])
                    && o.metadata["title"] == "kplr-bootstrap-v1.json"
            })
            .map(|(id, _)| json!({"id":id}))
            .collect();
        let second = url
            .query_pairs()
            .any(|(k, v)| k == "pageToken" && v == "second");
        return if state.paginate && !second {
            json_response(200, json!({"items":[],"nextPageToken":"second"}))
        } else {
            json_response(200, json!({"items":ids}))
        };
    }
    let body = &request[head_end + 4..];
    if method == "POST" && url.path() == "/drive/v2/files" {
        let mut metadata: Value = serde_json::from_slice(body).unwrap();
        let id = metadata["id"].as_str().unwrap().to_owned();
        if state.objects.contains_key(&id) {
            return error(409, "alreadyExists");
        }
        metadata["parents"] = json!([{"id":"root"}]);
        metadata["labels"] = json!({"trashed":false});
        state.objects.insert(
            id.clone(),
            Object {
                metadata,
                bytes: vec![],
                revision: 1,
            },
        );
        return json_response(200, json!({"id":id,"etag":"\"1\""}));
    }
    if method == "POST" && url.path() == "/upload/drive/v2/files" {
        let content = header("content-type").unwrap();
        let boundary = content.split("boundary=").nth(1).unwrap();
        let metadata_start = body.windows(4).position(|b| b == b"\r\n\r\n").unwrap() + 4;
        let delimiter = format!("\r\n--{boundary}\r\n");
        let metadata_end = body
            .windows(delimiter.len())
            .position(|b| b == delimiter.as_bytes())
            .unwrap();
        let mut metadata: Value =
            serde_json::from_slice(&body[metadata_start..metadata_end]).unwrap();
        let start = metadata_end + delimiter.len();
        let payload_start = start
            + body[start..]
                .windows(4)
                .position(|b| b == b"\r\n\r\n")
                .unwrap()
            + 4;
        let payload_end = body.len() - format!("\r\n--{boundary}--\r\n").len();
        let id = metadata["id"].as_str().unwrap().to_owned();
        if state.objects.contains_key(&id) && !state.accept_duplicate {
            return error(409, "alreadyExists");
        }
        metadata["labels"] = json!({"trashed":false});
        let bootstrap = metadata["parents"][0]["id"] == "appDataFolder";
        metadata["spaces"] = if bootstrap {
            json!(["appDataFolder"])
        } else {
            json!(["drive"])
        };
        if bootstrap && state.duplicate_after_bootstrap_create {
            let mut other = metadata.clone();
            other["id"] = json!("competing_bootstrap");
            state.objects.insert(
                "competing_bootstrap".into(),
                Object {
                    metadata: other,
                    bytes: vec![],
                    revision: 1,
                },
            );
        }
        state.objects.insert(
            id.clone(),
            Object {
                metadata,
                bytes: body[payload_start..payload_end].to_vec(),
                revision: 1,
            },
        );
        if bootstrap && state.fail_after_bootstrap_create {
            state.fail_after_bootstrap_create = false;
            return error(503, "backendError");
        }
        return json_response(200, json!({"id":id,"etag":"\"1\""}));
    }
    let id = url.path().rsplit('/').next().unwrap();
    let Some(object) = state.objects.get_mut(id) else {
        return error(404, "notFound");
    };
    let current = format!("\"{}\"", object.revision);
    // Actual Google v2 metadata ETags cannot be used as media GET validators.
    // The adapter must bracket media with metadata reads, keeping If-Match for writes.
    if method == "GET"
        && url.query_pairs().any(|(k, v)| k == "alt" && v == "media")
        && !tag.is_empty()
    {
        return error(412, "conditionNotMet");
    }
    if !tag.is_empty() && tag != current && !state.ignore_cas {
        return error(412, "conditionNotMet");
    }
    if method == "GET" {
        if url.query_pairs().any(|(k, v)| k == "alt" && v == "media") {
            let bytes = object.bytes.clone();
            if state.tear_read {
                object.revision += 1;
            }
            return response(200, bytes);
        }
        let mut value = object.metadata.clone();
        if !state.missing_etag {
            value["etag"] = Value::String(current);
        }
        return json_response(200, value);
    }
    if method == "PUT" {
        assert!(url.path().starts_with("/upload/drive/v2/files/"));
        assert!(url
            .query_pairs()
            .any(|(k, v)| k == "uploadType" && v == "media"));
        assert!(!tag.is_empty(), "unconditional mutation reached fixture");
        object.bytes = body.to_vec();
        object.revision += 1;
        return json_response(
            200,
            json!({"id":id,"etag":format!("\"{}\"",object.revision)}),
        );
    }
    if method == "DELETE" {
        if state.fail_delete {
            return error(503, "backendError");
        }
        state.objects.remove(id);
        return response(204, vec![]);
    }
    error(400, "badRequest")
}
async fn fixture() -> Fixture {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let state = Arc::new(Mutex::new(State::default()));
    state
        .lock()
        .unwrap()
        .objects
        .insert(FOLDER.into(), folder());
    let mut store = DriveStore::new(config(), TOKEN.into()).unwrap();
    store.test_origin = Some(format!("http://{}", listener.local_addr().unwrap()));
    let shared = state.clone();
    let task = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut data = Vec::new();
            let mut buffer = [0; 8192];
            loop {
                let n = socket.read(&mut buffer).await.unwrap();
                if n == 0 {
                    break;
                }
                data.extend_from_slice(&buffer[..n]);
                if let Some(end) = data.windows(4).position(|b| b == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&data[..end]);
                    let length = head
                        .lines()
                        .filter_map(|l| l.split_once(':'))
                        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                        .map(|(_, v)| v.trim().parse::<usize>().unwrap())
                        .unwrap_or(0);
                    if data.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            let result = handle(&mut shared.lock().unwrap(), &data);
            let _ = socket.write_all(&result).await;
            let _ = socket.shutdown().await;
        }
    });
    Fixture { store, state, task }
}
#[tokio::test]
async fn qualified_http_roundtrip_and_exact_catalog_cas() {
    let f = fixture().await;
    assert!(!f.store.is_qualified());
    assert!(f
        .store
        .put("catalog.enc", vec![1], PutCondition::Absent)
        .await
        .is_err());
    assert!(f.state.lock().unwrap().requests.is_empty());
    f.store.qualify().await.unwrap();
    assert!(f.store.is_qualified());
    assert!(!f.store.has_pending_probe());
    assert_eq!(f.state.lock().unwrap().objects.len(), 1);
    let tag = f
        .store
        .put("catalog.enc", b"catalog one".to_vec(), PutCondition::Absent)
        .await
        .unwrap();
    let next = f
        .store
        .put(
            "catalog.enc",
            b"catalog two".to_vec(),
            PutCondition::Match(tag.clone()),
        )
        .await
        .unwrap();
    assert_ne!(tag, next);
    assert!(matches!(
        f.store
            .put("catalog.enc", b"stale".to_vec(), PutCondition::Match(tag))
            .await,
        Err(Error::Conflict)
    ));
    assert_eq!(
        f.store.get("catalog.enc").await.unwrap().bytes,
        b"catalog two"
    );
    let key = f.store.allocate_key("objects/suggested").await.unwrap();
    assert!(key.starts_with("objects/native_fixture_"));
    let bytes = vec![0, 255, 13, 10, 0, 1];
    f.store
        .put(&key, bytes.clone(), PutCondition::Absent)
        .await
        .unwrap();
    assert_eq!(f.store.get(&key).await.unwrap().bytes, bytes);
    assert!(matches!(
        f.store.put(&key, vec![2], PutCondition::Absent).await,
        Err(Error::Conflict)
    ));
    f.store.delete(&key).await.unwrap();
    f.store.delete(&key).await.unwrap();
    assert!(f.store.delete("catalog.enc").await.is_err());
    assert!(f
        .store
        .put("catalog.enc", vec![], PutCondition::Any)
        .await
        .is_err());
    let state = f.state.lock().unwrap();
    assert!(state
        .requests
        .iter()
        .filter(|(m, _, _)| m == "PUT" || m == "DELETE")
        .all(|(_, _, t)| !t.is_empty()));
}
#[tokio::test]
async fn ignored_stale_cas_and_duplicate_creation_fail_closed() {
    for duplicate in [false, true] {
        let f = fixture().await;
        if duplicate {
            f.state.lock().unwrap().accept_duplicate = true;
        } else {
            f.state.lock().unwrap().ignore_cas = true;
        }
        assert!(f.store.qualify().await.is_err());
        assert!(!f.store.is_qualified());
        assert_eq!(f.state.lock().unwrap().objects.len(), 1);
        assert!(f
            .store
            .put("catalog.enc", vec![1], PutCondition::Absent)
            .await
            .is_err());
    }
}
#[tokio::test]
async fn cleanup_failure_keeps_pending_probe_and_gate_closed() {
    let f = fixture().await;
    f.state.lock().unwrap().fail_delete = true;
    assert!(matches!(f.store.qualify().await, Err(Error::Unavailable)));
    assert!(f.store.has_pending_probe());
    assert!(!f.store.is_qualified());
    f.state.lock().unwrap().fail_delete = false;
    f.store.qualify().await.unwrap();
    assert!(f.store.is_qualified());
    assert!(!f.store.has_pending_probe());
    assert_eq!(f.state.lock().unwrap().objects.len(), 1);
}
#[tokio::test]
async fn torn_read_missing_etag_and_foreign_objects_are_not_accepted() {
    let f = fixture().await;
    f.store.qualify().await.unwrap();
    f.store
        .put("catalog.enc", vec![1], PutCondition::Absent)
        .await
        .unwrap();
    f.state.lock().unwrap().tear_read = true;
    assert!(matches!(
        f.store.get("catalog.enc").await,
        Err(Error::Conflict)
    ));
    f.state.lock().unwrap().tear_read = false;
    f.state.lock().unwrap().missing_etag = true;
    assert!(f.store.get("catalog.enc").await.is_err());
    f.state.lock().unwrap().missing_etag = false;
    let key = f.store.allocate_key("unused").await.unwrap();
    f.store
        .put(&key, vec![1], PutCondition::Absent)
        .await
        .unwrap();
    let id = key.strip_prefix("objects/").unwrap();
    f.state
        .lock()
        .unwrap()
        .objects
        .get_mut(id)
        .unwrap()
        .metadata["parents"] = json!([{"id":"unrelated_folder"}]);
    assert!(f.store.get(&key).await.is_err());
    assert!(f.store.delete(&key).await.is_err());
    assert!(f.state.lock().unwrap().objects.contains_key(id));
}
#[tokio::test]
async fn wrong_folder_and_invalid_keys_never_mutate() {
    let f = fixture().await;
    f.state
        .lock()
        .unwrap()
        .objects
        .get_mut(FOLDER)
        .unwrap()
        .metadata["properties"] = json!([]);
    assert!(f.store.qualify().await.is_err());
    assert!(f
        .state
        .lock()
        .unwrap()
        .requests
        .iter()
        .all(|(m, _, _)| m == "GET"));
    for key in [
        "objects/../private",
        "objects/https://bad.invalid",
        "objects/catalog_fixture_01",
        "objects/folder_fixture_01",
        "objects/x?secret=y",
    ] {
        assert!(f.store.get(key).await.is_err());
    }
}
#[tokio::test]
async fn provider_errors_are_redacted_and_expiry_clears_write_gate() {
    let f = fixture().await;
    f.store.qualify().await.unwrap();
    for (code, reason, expected) in [
        (403, "storageQuotaExceeded", "quota"),
        (403, "rateLimitExceeded", "rate"),
        (401, "authError", "auth"),
        (429, "ignored", "rate"),
        (503, "backendError", "down"),
    ] {
        f.state.lock().unwrap().error = Some((code, reason));
        let err = f.store.get("catalog.enc").await.err().unwrap();
        assert!(!err.to_string().contains("PRIVATE"));
        assert!(!err.to_string().contains(TOKEN));
        assert!(matches!(
            (&err, expected),
            (Error::Quota, "quota")
                | (Error::RateLimited, "rate")
                | (Error::Unauthorized, "auth")
                | (Error::Unavailable, "down")
        ));
    }
    assert!(!f.store.is_qualified());
}
#[tokio::test]
async fn shared_core_can_store_verify_reopen_and_recover_native_ids() {
    let f = fixture().await;
    f.store.qualify().await.unwrap();
    // Keep fixture ownership for server cleanup; a second session qualifies independently.
    let mut store = DriveStore::new(config(), TOKEN.into()).unwrap();
    store.test_origin = f.store.test_origin.clone();
    store.qualify().await.unwrap();
    let store = Rc::new(store);
    let key = kplr_core::generate_key();
    let engine = || {
        Engine::new(
            key,
            vec![StoreHandle {
                id: "drive".into(),
                label: "Synthetic Drive".into(),
                failure_domain: "one-account".into(),
                store: store.clone(),
            }],
            "drive".into(),
            None,
        )
        .unwrap()
    };
    let e = engine();
    e.initialize().await.unwrap();
    let original: Vec<_> = (0..1_048_667).map(|i| (i % 251) as u8).collect();
    let id = e
        .upload(
            "fixture.bin".into(),
            &original,
            Policy {
                redundancy: Redundancy::Single,
                ..Policy::default()
            },
        )
        .await
        .unwrap();
    assert!(e.verify(&id).await.unwrap().recoverable);
    assert_eq!(engine().download(&id).await.unwrap(), original);
    e.rename(&id, "renamed.bin".into()).await.unwrap();
    assert_eq!(e.snapshot().await.unwrap().files[0].name, "renamed.bin");
}
#[tokio::test]
async fn planned_library_reserves_before_mutating_and_reuses_folder_identity() {
    let f = fixture().await;
    let config = f.store.plan().await.unwrap();
    assert_ne!(config.folder_id, config.catalog_id);
    assert_eq!(f.state.lock().unwrap().objects.len(), 1);
    let mut store = DriveStore::new(config.clone(), TOKEN.into()).unwrap();
    store.test_origin = f.store.test_origin.clone();
    store.create_folder().await.unwrap();
    store.create_folder().await.unwrap();
    assert_eq!(f.state.lock().unwrap().objects.len(), 2);
    store.qualify().await.unwrap();
    store
        .put("catalog.enc", b"new catalog".to_vec(), PutCondition::Absent)
        .await
        .unwrap();
    assert_eq!(
        store.get("catalog.enc").await.unwrap().bytes,
        b"new catalog"
    );
}

#[tokio::test]
async fn appdata_discovery_cross_device_and_ambiguous_creation_preserve_key() {
    let f = fixture().await;
    assert!(f.store.discover(false).await.unwrap().is_none());
    f.state.lock().unwrap().fail_after_bootstrap_create = true;
    assert!(matches!(
        f.store.discover(true).await,
        Err(Error::Unavailable)
    ));
    let first = f.store.discover(false).await.unwrap().unwrap();
    f.state.lock().unwrap().paginate = true;
    let mut other = DriveStore::new(config(), TOKEN.into()).unwrap();
    other.test_origin = f.store.test_origin.clone();
    let second = other.discover(true).await.unwrap().unwrap();
    assert_eq!(first.id, second.id);
    assert_eq!(first.key, second.key);
    assert_eq!(first.drive.catalog_id, second.drive.catalog_id);
    assert_eq!(f.state.lock().unwrap().objects.len(), 2);
    let object = f
        .state
        .lock()
        .unwrap()
        .objects
        .get(&first.id)
        .unwrap()
        .clone();
    assert_eq!(object.metadata["parents"][0]["id"], "appDataFolder");
    assert!(String::from_utf8(object.bytes)
        .unwrap()
        .contains(&first.key));
}
#[tokio::test]
async fn appdata_conflicts_and_malformed_keys_never_create_replacement_library() {
    let f = fixture().await;
    f.state.lock().unwrap().duplicate_after_bootstrap_create = true;
    assert!(f.store.discover(true).await.is_err());
    let before = f.state.lock().unwrap().objects.len();
    assert!(f.store.discover(true).await.is_err());
    assert_eq!(before, f.state.lock().unwrap().objects.len());
    let g = fixture().await;
    let record = g.store.discover(true).await.unwrap().unwrap();
    g.state
        .lock()
        .unwrap()
        .objects
        .get_mut(&record.id)
        .unwrap()
        .bytes = b"{\"key\":\"bad\"}".to_vec();
    assert!(g.store.discover(true).await.is_err());
    assert_eq!(g.state.lock().unwrap().objects.len(), 2);
}

#[tokio::test]
async fn absent_bootstrap_with_existing_library_does_not_replace_key() {
    let f = fixture().await;
    f.state.lock().unwrap().existing_library = true;
    assert!(f.store.discover(true).await.is_err());
    assert!(f
        .state
        .lock()
        .unwrap()
        .requests
        .iter()
        .all(|(m, _, _)| m == "GET"));
    assert_eq!(f.state.lock().unwrap().objects.len(), 1);
}
#[tokio::test]
async fn initialized_bootstrap_is_cas_updated_without_changing_key() {
    let f = fixture().await;
    let record = f.store.discover(true).await.unwrap().unwrap();
    let mut store = DriveStore::new(record.drive.clone(), TOKEN.into()).unwrap();
    store.test_origin = f.store.test_origin.clone();
    assert!(!record.initialized);
    assert!(store.mark_library_initialized(&record).await.is_err());
    store.create_folder().await.unwrap();
    store.qualify().await.unwrap();
    store.mark_library_initialized(&record).await.unwrap();
    let reopened = f.store.discover(false).await.unwrap().unwrap();
    assert!(reopened.initialized);
    assert_eq!(reopened.key, record.key);
    store.mark_library_initialized(&reopened).await.unwrap();
    let mut wrong = reopened.clone();
    wrong.key = kplr_core::hex_key(&kplr_core::generate_key());
    assert!(store.confirm_library(&wrong).await.is_err());
}
#[test]
fn connection_serialization_never_contains_tokens() {
    let text = serde_json::to_string(&config()).unwrap();
    assert!(!text.contains(TOKEN));
    for id in ["", "x/../../y", "x?token", "eight sp", "x\n12345678"] {
        let mut c = config();
        c.folder_id = id.into();
        assert!(DriveStore::new(c, TOKEN.into()).is_err());
    }
    for token in ["", "Bearer value", "secret\r\nHeader: x"] {
        assert!(DriveStore::new(config(), token.into()).is_err());
    }
}
