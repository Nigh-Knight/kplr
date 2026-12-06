# Implementation contract v1

This is a build contract, not a claim of completeness. Paths owned by concurrent agents are separate worktrees.

## Workspace

- `crates/kplr-core`: pure portable engine, models, crypto, jobs; no reqwest/fs.
- `crates/kplr-transport`: native/browser HTTP development + S3 stores; config.
- `crates/kplr-cli`: binary `kplr`, CLI/TUI. Dev service in separate module.
- `crates/kplr-wasm`: thin wasm-bindgen wrapper.
- `web/`: static PWA shell and browser integration, generated `web/pkg/` ignored.

## Core public API (names fixed)

`pub use` all types from crate root. Async trait `#[async_trait(?Send)] pub trait ObjectStore`:
- `async fn allocate_key(&self, suggested: &str) -> Result<String>` defaults to the suggested key. ID-based providers reserve a stable key before upload or durable job creation; reservation must not replace/delete objects. Returned object keys must pass Core validation. Rotation retries reuse the recorded key, never allocate again.
- `async fn get(&self, key: &str) -> Result<StoredObject>`
- `async fn put(&self, key: &str, bytes: Vec<u8>, condition: PutCondition) -> Result<String>` returns opaque ETag
- `async fn delete(&self, key: &str) -> Result<()>`

`StoredObject { bytes: Vec<u8>, etag: String }`; `PutCondition::{Any, Absent, Match(String)}`. `Error` thiserror variants `NotFound, Conflict, Unauthorized, Quota, RateLimited, Unavailable, Integrity, Invalid(String)`; errors must not include provider response body/URL or secrets. `Result<T>` alias.

`StoreHandle { pub id: String, pub label: String, pub failure_domain: String, pub store: Rc<dyn ObjectStore> }`.
`Engine::new(key: [u8;32], stores: Vec<StoreHandle>, primary: String, recovery: Option<String>) -> Result<Engine>`.
Functions `generate_key() -> [u8;32]`, `now_ms() -> u64` (WASM-compatible), `hex_key(&[u8;32])->String`, `parse_key(&str)->Result<[u8;32]>`.

Async Engine methods:
- `initialize() -> Result<()>` only creates absent catalog; never overwrites.
- `snapshot() -> Result<Catalog>` fetch/decrypt current authoritative catalog.
- `upload(name: String, bytes: &[u8], policy: Policy) -> Result<String>` returns random file ID; 32 MiB cap.
- `download(file_id: &str) -> Result<Vec<u8>>` exact bytes.
- `verify(file_id: &str) -> Result<Verification>` performs actual read/reconstruct/hash and durably records evidence.
- `rename(file_id: &str, name: String) -> Result<()>`.
- `schedule_rotation(file_id: &str, destination: &str, not_before_ms: u64, retire_source: bool) -> Result<String>` moves ALL shards for that file NOT already on destination? See correction below.
- `run_jobs(now: u64) -> Result<usize>` bounded single progression pass, advances durable jobs one step each; retry explicit.
- `retry_job(job_id: &str) -> Result<()>`.
- `backup_catalog() -> Result<()>` encrypted recovery snapshot; health describes last success and limitations.
- `restore_catalog() -> Result<()>` only if primary absent, authenticated backup; never overwrites present primary.
- `diagnostics() -> Result<serde_json::Value>` redacted, excludes filenames, keys, URLs, object keys, provider credential data.

ROTATION correction: each rotation moves ONE selected source-provider's shard per chunk to destination, choosing the first file shard provider that differs from destination; destination MUST NOT already hold another shard of the file for erasure policy and MUST have an independent failure_domain. The job records exact source/target object keys and source placements. Source objects are deleted only after verified destination and CAS-published placement, with stale jobs forbidden from changing superseded placement. Unique per-job target keys. Retire false is safe default. Rotation should support any old provider → spare destination, not collapse shards onto one backend.

## Models (serde snake_case enums, serde Serialize/Deserialize structs)

`Policy { confidentiality: Confidentiality, redundancy: Redundancy, placement: Vec<String>, importance: Importance, replaceable: bool }`; `Default`: encrypted, resilient, empty placement (engine selects), important, false.
`Confidentiality::{Encrypted, Plain}`; `Redundancy::{Single, Resilient}` (2+1); `Importance::{Ordinary, Important, Unique}`.
`Catalog { version: u32, revision: u64, files: Vec<FileRecord>, jobs: Vec<Job>, events: Vec<Event>, recovery_copy_at_ms: Option<u64> }`.
`FileRecord { id: String, name: String, size: u64, created_at_ms: u64, policy: Policy, chunks: Vec<Chunk>, sha256: String, verified_at_ms: Option<u64>, health: String }` (health `unknown`, `verified`, `degraded`, `unrecoverable`; timestamps can become stale). Chunk/shard internals Core-defined. Expose `FileRecord::provider_ids() -> Vec<String>`.
`Verification { file_id: String, checked_at_ms: u64, recoverable: bool, available: usize, expected: usize, detail: String }`.
`Job { id: String, file_id: String, source: String, destination: String, state: JobState, not_before_ms: u64, updated_at_ms: u64, attempts: u32, last_error: Option<String>, retire_source: bool, ... internal checkpoint fields }`.
`JobState::{Pending, Copied, Verified, Published, Complete, Failed}`; failures retain retry checkpoint.
`Event { at_ms: u64, level: String, code: String, subject: Option<String> }` bounded 200 entries, IDs only.

## Transport public API

`ConnectionConfig { key: String, primary: String, recovery: Option<String>, providers: Vec<ProviderConfig> }` (serde).
`ProviderConfig { id: String, label: String, failure_domain: String, kind: String, endpoint: String, bucket: Option<String>, region: Option<String>, access_key: Option<String>, secret_key: Option<String>, session_token: Option<String> }`.
`ConnectionConfig::engine(&self) -> kplr_core::Result<Engine>` constructs stores and validates config. Kind `dev` HTTP API or `s3` HTTPS path-style SigV4. Reject query/fragment/userinfo in endpoints and non-HTTPS except loopback dev. Prefix always `kplr-v1/` inside provider. No Debug output of config. `dev_config(base_url: &str, key: [u8;32]) -> ConnectionConfig`: 4 providers (local-a/b/c/spare), primary local-a, recovery local-b. Simulated failure domains explicitly documented.
Dev requests `GET/PUT/DELETE {endpoint}/objects/{key}`, ETag, If-Match, If-None-Match `*`, standard 404/409/412/401/403/429/507. Endpoint from dev_config `{base}/stores/{id}`. Server strictly loopback, no auth/account semantics. Storage only explicitly supplied --data path, require `.kplr-dev-store` marker when reopening. Prefix traversal rejected; atomic put and conditional write serialized.

## Browser bridge

`import init, { Vault, new_key } from './pkg/kplr_wasm.js'`.
`await init()`, `new_key()->string hex`.
`new Vault(config_json)`; methods async `initialize()`, `snapshot()->JSON string`, `upload(name, Uint8Array, policy_json)->id`, `download(id)->Uint8Array`, `verify(id)->JSON`, `rename(id,name)`, `schedule_rotation(id,dest,due_ms,retire)->id`, `run_jobs()->number`, `retry_job(id)`, `backup_catalog()`, `restore_catalog()`, `diagnostics()->JSON`. `now_ms` in JS Date.now. Config never saved to local/session storage; export only by explicit recovery kit download. Worker possible after baseline works. JS renders textContent, not untrusted innerHTML. No API-returned HTML rendering or automatic navigation to provider URLs.

## Google Drive session boundary (experimental)

Separate from dev/S3 `ConnectionConfig`: `DriveConfig { folder_id, catalog_id, recovery_id }` contains no tokens. `DriveStore::new(config, access_token)` receives session authorization separately. `plan_library(token)` reserves folder/catalog IDs without creating content; `create_folder()` creates/validates the reserved marked folder; `qualify()` performs an explicitly consented fresh disposable conditional-write probe. Write authorization is in-memory per store instance, never a trusted serialized boolean. Reads validate role/parent/private app markers and consistent ETag before/after media. All Google URLs are fixed in Rust production code.

WASM exports `plan_drive_library(token)`, `Vault.from_drive(config_json, key, token)`, `create_drive_folder()`, `qualify_drive()`, `drive_probe_pending()`. Existing Engine methods remain the same. First browser Drive kit is `{format:1, kind:"google-drive", client_id, key, drive:{folder_id,catalog_id,recovery_id:null}}`; tokens and UI-only provider descriptors are excluded by a whitelist. Native CLI Drive-kit consumption is not yet integrated. The single account is one failure domain and single-copy only, with no independent catalog recovery copy.

## Native commands

`kplr dev-server --data .dev/store --port 8787` loopback object service only.
`kplr --config .dev/client.json init --dev-url http://127.0.0.1:8787` creates config/key exclusively with 0600, initializes remote catalog, provides backup instruction; `init` never overwrites.
`kplr --config ... tui`, `list`, `upload PATH [--single] [--plain]`, `recover ID --output PATH` create_new only, `verify [ID]`, `health`, `jobs`, `rotate ID --to PROVIDER [--after-seconds N] [--retire-source]`, `run [--watch]`, `retry ID`, `backup-catalog`, `restore-catalog`, `diagnostics`, `rename ID NAME`.
No defaults point to old config; config explicit or `KPLR_DEV_CONFIG`. No credentials in flags/logs. TUI gets constructed Engine + config public provider descriptors, integrated tabs, filtering, actions, no deletion.
