//! Synthetic-only real binary/HTTP integration. No provider accounts or legacy state.
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Output, Stdio},
    time::Duration,
};

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn start(data: &Path) -> (Server, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kplr"))
        .args(["dev-server", "--data"])
        .arg(data)
        .args(["--port", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut line = String::new();
        let result = reader.read_line(&mut line).map(|_| line);
        let _ = send.send(result);
    });
    let guard = Server(child);
    let line = receive
        .recv_timeout(Duration::from_secs(10))
        .expect("server startup deadline")
        .unwrap();
    let url = line
        .split_whitespace()
        .find(|part| part.starts_with("http://127.0.0.1:"))
        .expect("loopback listener announcement")
        .to_owned();
    (guard, url)
}
fn run(config: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kplr"))
        .arg("--config")
        .arg(config)
        .args(args)
        .env_remove("KPLR_DEV_CONFIG")
        .env_remove("_KPLR_KEYBOARD_PROBE")
        .output()
        .unwrap()
}
fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn private_init_upload_verify_recover_rotate_backup_restart() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("store");
    let (server, url) = start(&data);
    let config = temp.path().join("client.json");
    success(run(&config, &["init", "--dev-url", &url]));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&config).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let private_before = fs::read(&config).unwrap();
    assert!(!run(&config, &["init", "--dev-url", &url]).status.success());
    assert_eq!(fs::read(&config).unwrap(), private_before);
    let input = temp.path().join("synthetic.bin");
    let bytes: Vec<_> = (0..(1024 * 1024 + 77)).map(|n| (n % 251) as u8).collect();
    fs::write(&input, &bytes).unwrap();
    let upload = success(run(&config, &["upload", input.to_str().unwrap()]));
    let id = upload
        .split_whitespace()
        .nth(2)
        .unwrap()
        .trim_end_matches('.');
    assert!(success(run(&config, &["list"])).contains(id));
    assert!(success(run(&config, &["verify", id])).contains("recoverable=true"));
    let output = temp.path().join("recovered.bin");
    success(run(
        &config,
        &["recover", id, "--output", output.to_str().unwrap()],
    ));
    assert_eq!(fs::read(&output).unwrap(), bytes);
    assert!(!run(
        &config,
        &["recover", id, "--output", output.to_str().unwrap()]
    )
    .status
    .success());
    assert_eq!(fs::read(&output).unwrap(), bytes);
    assert_eq!(fs::read(&input).unwrap(), bytes, "source must be retained");
    success(run(&config, &["rename", id, "Synthetic renamed.bin"]));
    assert!(success(run(&config, &["list"])).contains("Synthetic renamed.bin"));
    let config_json: serde_json::Value = serde_json::from_slice(&private_before).unwrap();
    let spare = config_json["providers"].as_array().unwrap().last().unwrap()["id"]
        .as_str()
        .unwrap();
    success(run(&config, &["rotate", id, "--to", spare]));
    for _ in 0..8 {
        success(run(&config, &["run"]));
    }
    assert!(success(run(&config, &["jobs"]))
        .to_lowercase()
        .contains("complete"));
    success(run(&config, &["backup-catalog"]));
    let recovered = temp.path().join("after-rotation.bin");
    success(run(
        &config,
        &["recover", id, "--output", recovered.to_str().unwrap()],
    ));
    assert_eq!(fs::read(recovered).unwrap(), bytes);
    assert!(
        !run(&config, &["restore-catalog"]).status.success(),
        "must not overwrite present primary"
    );
    assert!(success(run(&config, &["health"])).contains("not a live probe"));
    let diagnostics = success(run(&config, &["diagnostics"]));
    assert!(!diagnostics.contains("Synthetic renamed.bin"));
    assert!(!diagnostics.contains(&url));
    assert!(!diagnostics.contains(config_json["key"].as_str().unwrap()));
    drop(server);
    let (_restarted, next_url) = start(&data);
    let mut restarted_config = config_json;
    for provider in restarted_config["providers"].as_array_mut().unwrap() {
        provider["endpoint"] =
            format!("{next_url}/stores/{}", provider["id"].as_str().unwrap()).into();
    }
    fs::write(&config, serde_json::to_vec(&restarted_config).unwrap()).unwrap();
    assert!(success(run(&config, &["list"])).contains(id));
    assert!(success(run(&config, &["verify", id])).contains("recoverable=true"));
}

#[test]
fn explicit_config_and_upload_limit_are_required() {
    let output = Command::new(env!("CARGO_BIN_EXE_kplr"))
        .arg("list")
        .env_remove("KPLR_DEV_CONFIG")
        .env_remove("_KPLR_KEYBOARD_PROBE")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Supply --config"));
    let temp = tempfile::tempdir().unwrap();
    let (_server, url) = start(&temp.path().join("store"));
    let config = temp.path().join("client.json");
    success(run(&config, &["init", "--dev-url", &url]));
    let large = temp.path().join("large.bin");
    fs::File::create(&large)
        .unwrap()
        .set_len(32 * 1024 * 1024 + 1)
        .unwrap();
    assert!(!run(&config, &["upload", large.to_str().unwrap()])
        .status
        .success());
    assert_eq!(success(run(&config, &["list"])).lines().count(), 1);
    let before = fs::read(&config).unwrap();
    assert!(
        !run(&config, &["init", "--dev-url", "https://external.invalid"])
            .status
            .success()
    );
    assert_eq!(fs::read(config).unwrap(), before);
}
