//! Account-free loopback object store. Capability-relative IO contains path races.
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use cap_std::{ambient_authority, fs::Dir};
use fs2::FileExt;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr},
    path::{Component, Path as FsPath, PathBuf},
    sync::{Arc, Mutex, Weak},
};
use tower_http::cors::{AllowOrigin, CorsLayer};

const MARKER: &str = ".kplr-dev-store";
const MARKER_BYTES: &[u8] = b"kplr loopback development store v1\n";
const LOCAL_ERRORS: &[&str] = &[
    "development store marker must be a regular file",
    "refusing nonempty directory without .kplr-dev-store marker",
    "development store is already in use",
    "unrecognized development store marker",
    "development data path must not contain parent traversal",
    "development data path must not contain symlinks",
];
pub fn startup_error(error: &io::Error) -> String {
    let message = error.to_string();
    if LOCAL_ERRORS.contains(&message.as_str()) {
        return message;
    }
    match error.kind() {
        io::ErrorKind::AddrInUse => "loopback port is already in use; choose another --port".into(),
        io::ErrorKind::PermissionDenied => {
            "permission denied opening the explicit data directory or loopback port".into()
        }
        _ => format!("local storage or listener failed ({})", error.kind()),
    }
}
pub const MAX_OBJECT_BYTES: usize = 48 * 1024 * 1024;
type KeyLocks = Mutex<HashMap<String, Weak<Mutex<()>>>>;

struct Store {
    root: Dir,
    _marker_lock: File,
    locks: KeyLocks,
}

#[derive(Debug)]
struct ApiError(StatusCode, &'static str);
type ApiResult<T> = Result<T, ApiError>;
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}
fn io_error(error: io::Error) -> ApiError {
    match error.kind() {
        io::ErrorKind::NotFound => ApiError(StatusCode::NOT_FOUND, "object not found"),
        io::ErrorKind::PermissionDenied => ApiError(StatusCode::FORBIDDEN, "storage access denied"),
        _ if error.raw_os_error() == Some(28) => ApiError(
            StatusCode::INSUFFICIENT_STORAGE,
            "development storage is full",
        ),
        _ => ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "development storage IO failed",
        ),
    }
}
fn invalid() -> ApiError {
    ApiError(
        StatusCode::BAD_REQUEST,
        "invalid object path or write condition",
    )
}
fn local_error(message: &'static str) -> io::Error {
    io::Error::other(message)
}

/// No implicit old data adoption: an existing nonempty directory needs our marker.
/// The marker is also an exclusive process lock, so two servers cannot bypass CAS.
pub fn router(data: &FsPath) -> io::Result<Router> {
    reject_symlink_ancestors(data)?;
    fs::create_dir_all(data)?;
    reject_symlink_ancestors(data)?;
    let root = Dir::open_ambient_dir(data, ambient_authority())?;
    match root.symlink_metadata(MARKER) {
        Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => {
            return Err(local_error(
                "development store marker must be a regular file",
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if root.entries()?.next().is_some() {
                return Err(local_error(
                    "refusing nonempty directory without .kplr-dev-store marker",
                ));
            }
            let mut options = cap_std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            private_cap_options(&mut options);
            let mut marker = root.open_with(MARKER, &options)?;
            marker.write_all(MARKER_BYTES)?;
            marker.sync_all()?;
            sync_dir(&root)?;
        }
        Err(e) => return Err(e),
    }
    let marker = root.open(MARKER)?.into_std();
    marker
        .try_lock_exclusive()
        .map_err(|_| local_error("development store is already in use"))?;
    let mut marker_bytes = Vec::new();
    (&marker).take(128).read_to_end(&mut marker_bytes)?;
    if marker_bytes != MARKER_BYTES {
        return Err(local_error("unrecognized development store marker"));
    }
    let store = Arc::new(Store {
        root,
        _marker_lock: marker,
        locks: Mutex::new(HashMap::new()),
    });
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|value: &HeaderValue, _| {
            value.to_str().ok().is_some_and(local_origin)
        }))
        .allow_methods([Method::GET, Method::PUT, Method::DELETE, Method::OPTIONS])
        .allow_headers([
            header::CONTENT_TYPE,
            header::IF_MATCH,
            header::IF_NONE_MATCH,
        ])
        .expose_headers([header::ETAG]);
    Ok(Router::new()
        .route(
            "/stores/{id}/objects/{*key}",
            get(get_object).put(put_object).delete(delete_object),
        )
        .layer(DefaultBodyLimit::max(MAX_OBJECT_BYTES))
        .layer(cors)
        .layer(middleware::from_fn(loopback_request))
        .with_state(store))
}

async fn loopback_request(request: axum::extract::Request, next: Next) -> Response {
    // CORS response headers alone do not reject non-browser requests or DNS rebinding.
    if request
        .headers()
        .get(header::ORIGIN)
        .is_some_and(|origin| !origin.to_str().ok().is_some_and(local_origin))
        || request.headers().get(header::HOST).is_some_and(|host| {
            !host
                .to_str()
                .ok()
                .and_then(|h| h.parse::<axum::http::uri::Authority>().ok())
                .is_some_and(|authority| matches!(authority.host(), "localhost" | "127.0.0.1"))
        })
    {
        return ApiError(
            StatusCode::FORBIDDEN,
            "development service accepts loopback origins and hosts only",
        )
        .into_response();
    }
    next.run(request).await
}

fn local_origin(origin: &str) -> bool {
    let Ok(url) = url::Url::parse(origin) else {
        return false;
    };
    matches!(url.scheme(), "http" | "https")
        && matches!(url.host_str(), Some("localhost" | "127.0.0.1"))
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
        && url.origin().ascii_serialization() == origin
}

fn reject_symlink_ancestors(path: &FsPath) -> io::Result<()> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut walked = PathBuf::new();
    for part in absolute.components() {
        if part == Component::ParentDir {
            return Err(local_error(
                "development data path must not contain parent traversal",
            ));
        }
        walked.push(part);
        match fs::symlink_metadata(&walked) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(local_error(
                    "development data path must not contain symlinks",
                ))
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
fn private_cap_options(options: &mut cap_std::fs::OpenOptions) {
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.mode(0o600);
    }
}
fn sync_dir(dir: &Dir) -> io::Result<()> {
    dir.open(".")?.sync_all()
}

fn object_path(id: &str, key: &str) -> ApiResult<String> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(invalid());
    }
    if key.len() > 1024 || !key.starts_with("kplr-v1/") {
        return Err(invalid());
    }
    for component in key.split('/') {
        if component.is_empty()
            || component.starts_with('.')
            || component.len() > 180
            || !component
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(invalid());
        }
    }
    Ok(format!("{id}/{key}"))
}

impl Store {
    fn lock(&self, path: &str) -> ApiResult<Arc<Mutex<()>>> {
        let mut locks = self
            .locks
            .lock()
            .map_err(|_| io_error(local_error("lock poisoned")))?;
        locks.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = locks.get(path).and_then(Weak::upgrade) {
            return Ok(lock);
        }
        let lock = Arc::new(Mutex::new(()));
        locks.insert(path.to_owned(), Arc::downgrade(&lock));
        Ok(lock)
    }
    fn parent(&self, path: &str, create: bool) -> ApiResult<(Dir, String)> {
        let mut parts: Vec<_> = path.split('/').collect();
        let name = parts.pop().ok_or_else(invalid)?.to_owned();
        let mut dir = self.root.try_clone().map_err(io_error)?;
        for part in parts {
            if create {
                match dir.create_dir(part) {
                    Ok(()) => sync_dir(&dir).map_err(io_error)?,
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(io_error(e)),
                }
            }
            let meta = dir.symlink_metadata(part).map_err(io_error)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(invalid());
            }
            dir = dir.open_dir(part).map_err(io_error)?;
        }
        if let Ok(meta) = dir.symlink_metadata(&name) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(invalid());
            }
        }
        Ok((dir, name))
    }
    fn read(&self, path: &str) -> ApiResult<Vec<u8>> {
        let (dir, name) = self.parent(path, false)?;
        let file = dir.open(name).map_err(io_error)?;
        if file.metadata().map_err(io_error)?.len() > MAX_OBJECT_BYTES as u64 {
            return Err(ApiError(
                StatusCode::PAYLOAD_TOO_LARGE,
                "stored object exceeds development limit",
            ));
        }
        let mut bytes = Vec::new();
        file.take(MAX_OBJECT_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(io_error)?;
        if bytes.len() > MAX_OBJECT_BYTES {
            return Err(ApiError(
                StatusCode::PAYLOAD_TOO_LARGE,
                "stored object exceeds development limit",
            ));
        }
        Ok(bytes)
    }
    fn write(&self, path: &str, body: &[u8], condition: Condition) -> ApiResult<String> {
        let lock = self.lock(path)?;
        let _guard = lock
            .lock()
            .map_err(|_| io_error(local_error("lock poisoned")))?;
        let existing = match self.read(path) {
            Ok(bytes) => Some(etag(&bytes)),
            Err(ApiError(StatusCode::NOT_FOUND, _)) => None,
            Err(e) => return Err(e),
        };
        match condition {
            Condition::Absent if existing.is_some() => {
                return Err(ApiError(
                    StatusCode::PRECONDITION_FAILED,
                    "object already exists",
                ))
            }
            Condition::Match(expected) if existing.as_ref() != Some(&expected) => {
                return Err(ApiError(
                    StatusCode::PRECONDITION_FAILED,
                    "object changed; reload before retrying",
                ))
            }
            _ => {}
        }
        let (parent, name) = self.parent(path, true)?;
        let mut random = [0; 16];
        getrandom::getrandom(&mut random)
            .map_err(|_| io_error(local_error("random source unavailable")))?;
        let temp = format!(".kplr-put-{}", hex::encode(random));
        let mut options = cap_std::fs::OpenOptions::new();
        options.create_new(true).write(true);
        private_cap_options(&mut options);
        let mut file = parent.open_with(&temp, &options).map_err(io_error)?;
        let result = (|| {
            file.write_all(body)?;
            file.sync_all()?;
            parent.rename(&temp, &parent, &name)?;
            sync_dir(&parent)
        })();
        if result.is_err() {
            let _ = parent.remove_file(&temp);
        }
        result.map_err(io_error)?;
        Ok(etag(body))
    }
    fn delete(&self, path: &str) -> ApiResult<()> {
        let lock = self.lock(path)?;
        let _guard = lock
            .lock()
            .map_err(|_| io_error(local_error("lock poisoned")))?;
        let (parent, name) = self.parent(path, false)?;
        parent.remove_file(name).map_err(io_error)?;
        sync_dir(&parent).map_err(io_error)
    }
}
fn etag(bytes: &[u8]) -> String {
    format!("\"{}\"", hex::encode(Sha256::digest(bytes)))
}

enum Condition {
    Any,
    Absent,
    Match(String),
}
fn condition(headers: &HeaderMap) -> ApiResult<Condition> {
    if headers.get_all(header::IF_MATCH).iter().count() > 1
        || headers.get_all(header::IF_NONE_MATCH).iter().count() > 1
    {
        return Err(invalid());
    }
    match (
        headers.get(header::IF_MATCH),
        headers.get(header::IF_NONE_MATCH),
    ) {
        (None, None) => Ok(Condition::Any),
        (None, Some(value)) if value == "*" => Ok(Condition::Absent),
        (Some(value), None) => {
            let value = value.to_str().map_err(|_| invalid())?;
            if value.len() != 66
                || !value.starts_with('"')
                || !value.ends_with('"')
                || !value[1..65].bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(invalid());
            }
            Ok(Condition::Match(value.to_owned()))
        }
        _ => Err(invalid()),
    }
}
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| io_error(local_error("storage worker failed")))?
}
async fn get_object(
    State(store): State<Arc<Store>>,
    Path((id, key)): Path<(String, String)>,
) -> ApiResult<Response> {
    let path = object_path(&id, &key)?;
    let bytes = blocking(move || store.read(&path)).await?;
    Ok((
        [
            (header::ETAG, etag(&bytes)),
            (header::CONTENT_TYPE, "application/octet-stream".into()),
            (header::CACHE_CONTROL, "no-store".into()),
        ],
        bytes,
    )
        .into_response())
}
async fn put_object(
    State(store): State<Arc<Store>>,
    Path((id, key)): Path<(String, String)>,
    headers: HeaderMap,
    bytes: Bytes,
) -> ApiResult<Response> {
    let path = object_path(&id, &key)?;
    let condition = condition(&headers)?;
    let etag = blocking(move || store.write(&path, &bytes, condition)).await?;
    Ok((StatusCode::OK, [(header::ETAG, etag)]).into_response())
}
async fn delete_object(
    State(store): State<Arc<Store>>,
    Path((id, key)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let path = object_path(&id, &key)?;
    blocking(move || store.delete(&path)).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn serve(data: PathBuf, port: u16) -> io::Result<()> {
    let app = router(&data)?;
    let listener =
        tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await?;
    eprintln!("Development store: http://{} (loopback only; simulated failure domains, not archival storage)", listener.local_addr()?);
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}

#[cfg(test)]
#[path = "dev_server_tests.rs"]
mod tests;
