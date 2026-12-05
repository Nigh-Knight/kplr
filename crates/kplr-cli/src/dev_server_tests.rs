use super::*;
use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use tower::ServiceExt;

const OBJECT: &str = "/stores/local-a/objects/kplr-v1/synthetic.bin";
async fn request(
    app: &Router,
    method: Method,
    path: &str,
    condition: Option<(&str, &str)>,
    body: &[u8],
) -> Response {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some((header, value)) = condition {
        builder = builder.header(header, value);
    }
    app.clone()
        .oneshot(builder.body(Body::from(body.to_vec())).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn create_get_restart_delete() {
    let temp = tempfile::tempdir().unwrap();
    let app = router(temp.path()).unwrap();
    let put = request(
        &app,
        Method::PUT,
        OBJECT,
        Some(("if-none-match", "*")),
        b"synthetic\0bytes",
    )
    .await;
    assert_eq!(put.status(), StatusCode::OK);
    let tag = put.headers()[header::ETAG].clone();
    let get = request(&app, Method::GET, OBJECT, None, b"").await;
    assert_eq!(get.headers()[header::ETAG], tag);
    assert_eq!(
        get.into_body().collect().await.unwrap().to_bytes(),
        "synthetic\0bytes"
    );
    assert!(
        router(temp.path()).is_err(),
        "two writers must not share a store"
    );
    drop(app);
    let app = router(temp.path()).unwrap();
    assert_eq!(
        request(&app, Method::GET, OBJECT, None, b"")
            .await
            .headers()[header::ETAG],
        tag
    );
    assert_eq!(
        request(&app, Method::DELETE, OBJECT, None, b"")
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, Method::GET, OBJECT, None, b"").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn concurrent_create_and_compare_exchange_have_one_winner() {
    let temp = tempfile::tempdir().unwrap();
    let app = router(temp.path()).unwrap();
    let mut tasks = Vec::new();
    for n in 0..16u8 {
        let app = app.clone();
        tasks.push(tokio::spawn(async move {
            request(
                &app,
                Method::PUT,
                OBJECT,
                Some(("if-none-match", "*")),
                &[n],
            )
            .await
            .status()
        }));
    }
    let mut winners = 0;
    for task in tasks {
        match task.await.unwrap() {
            StatusCode::OK => winners += 1,
            StatusCode::PRECONDITION_FAILED => {}
            status => panic!("unexpected {status}"),
        }
    }
    assert_eq!(winners, 1);
    let current = request(&app, Method::GET, OBJECT, None, b"").await;
    let etag = current.headers()[header::ETAG].to_str().unwrap().to_owned();
    let mut tasks = Vec::new();
    for n in 20..36u8 {
        let app = app.clone();
        let etag = etag.clone();
        tasks.push(tokio::spawn(async move {
            request(&app, Method::PUT, OBJECT, Some(("if-match", &etag)), &[n])
                .await
                .status()
        }));
    }
    let mut winners = 0;
    for task in tasks {
        match task.await.unwrap() {
            StatusCode::OK => winners += 1,
            StatusCode::PRECONDITION_FAILED => {}
            status => panic!("unexpected {status}"),
        }
    }
    assert_eq!(winners, 1);
}

#[tokio::test]
async fn failed_conditions_leave_original_bytes_and_no_temporaries() {
    let temp = tempfile::tempdir().unwrap();
    let app = router(temp.path()).unwrap();
    request(&app, Method::PUT, OBJECT, None, b"before").await;
    let stale = format!("\"{}\"", "0".repeat(64));
    assert_eq!(
        request(
            &app,
            Method::PUT,
            OBJECT,
            Some(("if-match", &stale)),
            b"after"
        )
        .await
        .status(),
        StatusCode::PRECONDITION_FAILED
    );
    assert_eq!(
        request(
            &app,
            Method::PUT,
            OBJECT,
            Some(("if-none-match", "*")),
            b"after"
        )
        .await
        .status(),
        StatusCode::PRECONDITION_FAILED
    );
    assert_eq!(
        request(
            &app,
            Method::PUT,
            OBJECT,
            Some(("if-match", "bad")),
            b"after"
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        fs::read(temp.path().join("local-a/kplr-v1/synthetic.bin")).unwrap(),
        b"before"
    );
    assert_eq!(
        fs::read_dir(temp.path().join("local-a/kplr-v1"))
            .unwrap()
            .count(),
        1
    );
}

#[tokio::test]
async fn traversal_and_symlink_targets_are_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let app = router(temp.path()).unwrap();
    for path in [
        "/stores/../objects/kplr-v1/thing",
        "/stores/local-a/objects/kplr-v1/../escape",
        "/stores/local-a/objects/kplr-v1/%2e%2e/escape",
        "/stores/local-a/objects/kplr-v1/%252e%252e/escape",
        "/stores/local-a/objects/kplr-v1/a%5cb",
        "/stores/local-a/objects/kplr-v1/a//b",
        "/stores/local-a/objects/not-the-prefix/a",
        "/stores/local-a/objects/kplr-v1/%00",
    ] {
        assert!(
            request(&app, Method::PUT, path, None, b"bad")
                .await
                .status()
                .is_client_error(),
            "{path}"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("sentinel"), b"safe").unwrap();
        symlink(outside.path(), temp.path().join("local-a")).unwrap();
        assert!(request(&app, Method::PUT, OBJECT, None, b"bad")
            .await
            .status()
            .is_client_error());
        assert_eq!(fs::read(outside.path().join("sentinel")).unwrap(), b"safe");
        fs::remove_file(temp.path().join("local-a")).unwrap();
        fs::create_dir_all(temp.path().join("local-a/kplr-v1")).unwrap();
        symlink(
            outside.path().join("sentinel"),
            temp.path().join("local-a/kplr-v1/synthetic.bin"),
        )
        .unwrap();
        for method in [Method::GET, Method::PUT, Method::DELETE] {
            assert!(request(&app, method, OBJECT, None, b"bad")
                .await
                .status()
                .is_client_error());
        }
        assert_eq!(fs::read(outside.path().join("sentinel")).unwrap(), b"safe");
    }
}

#[test]
fn fresh_directory_marker_and_symlink_rules() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("unrelated"), b"safe").unwrap();
    assert!(router(temp.path()).is_err());
    fs::remove_file(temp.path().join("unrelated")).unwrap();
    fs::write(temp.path().join(MARKER), b"not our marker").unwrap();
    assert!(router(temp.path()).is_err());
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        let link = temp.path().join("link");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        assert!(router(&link).is_err());
    }
}

#[tokio::test]
async fn cors_allows_only_local_origins_and_exposes_etag() {
    let temp = tempfile::tempdir().unwrap();
    let app = router(temp.path()).unwrap();
    for (origin, allowed) in [
        ("http://localhost:5173", true),
        ("http://127.0.0.1:8787", true),
        ("https://localhost", true),
        ("https://evil.example", false),
        ("http://localhost.evil.example", false),
        ("null", false),
        ("http://user@localhost", false),
        ("http://localhost/path", false),
    ] {
        let response = request(&app, Method::GET, OBJECT, Some(("origin", origin)), b"").await;
        assert_eq!(
            response
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN),
            allowed,
            "{origin}"
        );
        if !allowed {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        if allowed {
            assert_eq!(
                response.headers()[header::ACCESS_CONTROL_EXPOSE_HEADERS],
                "etag"
            );
        }
    }
}

#[tokio::test]
async fn dns_rebinding_hosts_are_rejected_before_mutation() {
    let temp = tempfile::tempdir().unwrap();
    let app = router(temp.path()).unwrap();
    let response = request(
        &app,
        Method::PUT,
        OBJECT,
        Some(("host", "attacker.example:8787")),
        b"blocked",
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(!temp.path().join("local-a").exists());
    let response = request(
        &app,
        Method::PUT,
        OBJECT,
        Some(("origin", "https://attacker.example")),
        b"blocked",
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(!temp.path().join("local-a").exists());
}

#[tokio::test]
async fn body_limit_is_enforced_before_persistence() {
    let temp = tempfile::tempdir().unwrap();
    let app = router(temp.path()).unwrap();
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(OBJECT)
                .header(header::CONTENT_LENGTH, MAX_OBJECT_BYTES + 1)
                .body(Body::from(vec![0; MAX_OBJECT_BYTES + 1]))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert!(!temp.path().join("local-a").exists());
}

#[tokio::test]
async fn filesystem_failure_returns_redacted_error_not_success() {
    let temp = tempfile::tempdir().unwrap();
    let app = router(temp.path()).unwrap();
    fs::write(temp.path().join("local-a"), b"blocked").unwrap();
    let response = request(&app, Method::PUT, OBJECT, None, b"test").await;
    assert!(!response.status().is_success());
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert!(!String::from_utf8_lossy(&body).contains(temp.path().to_str().unwrap()));
    assert_eq!(fs::read(temp.path().join("local-a")).unwrap(), b"blocked");
}
