# Verification record

## Core increment

Commands executed in rebuild (not archive):

- `cargo test -p kplr-core`: 1 crypto unit test + 8 storage integration tests passed.
- `cargo clippy -p kplr-core --all-targets -- -D warnings`: passed.
- `cargo check -p kplr-core --target wasm32-unknown-unknown`: passed.
- `cargo fmt --all`: applied.

Tests cover authenticated envelope round trip, every-byte truncation/tamper, wrong keys/context, nonce variation, empty/plain/encrypted/single/resilient objects, multichunk exact recovery, missing and corrupt pieces, catalog CAS rejection, safe rotation at each persisted state, retry after quota failure and partial retirement, conflicting publication, corrupt destination, explicit catalog copy/restore, authorization failure, redacted diagnostic exports, and 200-event retention.

Evidence boundary: these are synthetic in-memory stores. HTTP adapters, actual applications, browser-origin provider behavior, real phone memory, and live accounts are not yet verified.
