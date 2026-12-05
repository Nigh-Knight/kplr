# Native CLI, terminal UI and local object service

This crate owns the `kplr` binary. Core owns storage/recovery policy; transport owns HTTP/provider authentication. No installed executable, implicit home config, legacy state or live account is used by tests.

## Isolated local start

From the merged workspace, create an explicit `.dev` directory, then:

```sh
cargo run -p kplr-cli -- dev-server --data .dev/store --port 8787
# In a second terminal:
cargo run -p kplr-cli -- --config .dev/client.json init --dev-url http://127.0.0.1:8787
cargo run -p kplr-cli -- --config .dev/client.json tui
```

Config must be explicit (`--config` or `KPLR_DEV_CONFIG`). Parent directories are not implicitly created for config, upload or recovery outputs. Native config creation is exclusive and mode 0600 on Unix. Existing broad-access Unix configs are refused. Keep a separate, private recovery copy of this config/key; never commit it. Initialization persists the key before making the remote request. If remote initialization fails, the config remains intentionally: completion may be unknown, so inspect the selected store rather than discarding the key or attempting an overwrite.

`--help` lists every documented command. CLI upload checks that input is a regular, nonsymlink file and at most 32 MiB **before reading**, then applies a bounded read to catch growth. Recovery reserves a new mode-0600 output **before downloading**, never overwrites anything and fsyncs successful output. Failed recovery can leave an empty or partial reserved file; inspect it and choose a new path. Original input is never automatically removed.

## Terminal controls

| Control | Action |
| --- | --- |
| Tab / Shift+Tab, 1–5 | Library / Providers / Jobs / Health / Logs |
| Up/Down, j/k, Home/End | Select row |
| `/`, Enter, Esc | Edit filter, finish filter, clear/back |
| Enter | Toggle details (replaces list on narrow terminals) |
| p / J / f | Related providers / jobs / files or event subject |
| v / r / o / n | Verify / recover / schedule rotation / rename selected file |
| y / g | Retry selected job / run one durable progression pass |
| b / R | Copy encrypted catalog / confirm restore of absent primary |
| u / ! / ? | Refresh / full status / help |
| q / Ctrl+C | Exit and restore terminal |

Rotation from the TUI retains source objects. CLI `--retire-source` is explicit and delegates all verification/publication/backup safeguards to Core. There is no deletion action or automatic executor. Jobs progress only while a foreground action or `run --watch` is running. Configured providers are not labeled healthy without evidence; recorded verification may be stale.

Remote actions have a visible elapsed timer and a 120-second deadline; navigation remains active. One action runs at a time. Timeout/exit during a write does not prove rollback: refresh state before retrying. Help and full status scroll with Up/Down. Below 48×14, mutation shortcuts are disabled until resize. No content previews, provider URLs or credentials are rendered.

Terminal setup uses an RAII guard. Kitty keyboard support is queried by crossterm, not inferred from `$TERM`: a helper process bounds the query at 2.5 seconds and falls back to standard keys. The helper inherits terminal stdout so crossterm can send its protocol query even if writing `/dev/tty` fails. Abnormal process termination such as SIGKILL cannot run cleanup.

## Development HTTP store safety

- Bind only `127.0.0.1`; no authentication or production-service claim.
- Adopt only an empty/new data directory, or one containing the exact `.kplr-dev-store` marker. An exclusive marker lock rejects a second server process.
- API: `GET/PUT/DELETE /stores/{id}/objects/{*key}`; only the `kplr-v1/` namespace, safe path components, no traversal or symlinks. Capability-relative IO contains path resolution races.
- Per-object mutex serializes conditional PUT and DELETE. PUT writes a random exclusive temporary file, fsyncs it, atomically renames it, then fsyncs its parent. Directory creation also fsyncs parents. Failed conditions leave prior data untouched.
- ETags are quoted SHA-256 digests. PUT accepts no condition, `If-None-Match: *`, or one exact `If-Match`. Failed preconditions return 412. Errors are redacted and meaningful.
- Requests and stored objects are capped at 48 MiB. No object-list endpoint.
- CORS permits only exact HTTP(S) localhost/127.0.0.1 origins and exposes ETag. Foreign Origin/Host values are rejected to reduce cross-origin/DNS-rebinding exposure. Local processes and pages on allowed local origins can still access this intentionally unauthenticated service.
- Development provider directories are simulated failure domains on one disk, **not independent backups**. The directory is server-owned; hostile local users with filesystem write access are outside this development service's trust model. A crash may leave an unreachable dot-prefixed temporary file; it is never served as an object.

## Verification

In the merged workspace:

```sh
cargo test -p kplr-cli
cargo clippy -p kplr-cli --all-targets -- -D warnings
cargo fmt --all -- --check
cargo build -p kplr-cli
python3 crates/kplr-cli/tests/terminal_smoke.py target/debug/kplr
```

Implementation evidence: **18 unit/component tests + 2 real-binary integration tests passed** against exact Core `a761586` and transport `c63d7b3` snapshots. Shared root manifest and lock were not modified; validation used a disposable nested workspace under the owned crate, removed before commit. Clippy passed with warnings denied on that same integration. Tests exercise concurrent create/CAS (one winner), failed conditions, traversal, symlinks, marker/reopen/process locking, restart persistence, CORS/host restrictions, body cap, redacted filesystem failure, private/exclusive local files, bounded reads, clap help, TestBackend rendering, search, relationship navigation, dialogs, narrow/zero-size layouts, busy actions, and actual CLI upload/recover/verify/rotate/copy/restart with synthetic bytes.

Unix PTY smoke passed for standard keyboard fallback and simulated Kitty response, including navigation, resize, alternate-screen restoration and original terminal attributes. TestBackend output was visually inspected as a 120×30 synthetic library/detail view. This is not a real Kitty GUI screenshot, authenticated provider qualification, fault injection for power-loss/fsync failures, or a Windows permission test. Rust tests use the current toolchain; Rust 1.85 MSRV still needs a compatible resolved lock/toolchain check. The integration must be rerun after merging any subsequent shared Core/transport changes (including automatic retry backoff).
