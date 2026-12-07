# Working rules

- Work on `rebuild`; no RPIV stages or workflows. Read docs/DELIVERY.md, docs/DECISIONS.md and docs/INTERFACES.md for current work.
- Archive `/home/kepler/Projects/kplr-archive` is source-reference-only: never modify, build or execute there. Never open legacy personal catalog/config/secrets without approval. Never invoke or replace installed `~/.local/bin/kplr`.
- Use `cargo run -p kplr-cli -- ...` or `target/debug/kplr`; explicit dev config and `.dev/` state only. No live account mutations or deployments without approval. No sudo, profile installs or system configuration changes.
- No raw provider errors, keys, signed URLs, filenames or content in diagnostic logs. Never cache content or credentials in service workers. Latest user decision permits a private, unencrypted Drive appData bootstrap key and remembered-device IndexedDB; never store OAuth tokens in browser persistence. Supersedes earlier memory-only key rule.
- Catalog writes must be conditional; rotation must verify destination and publish placement before old-object retirement. Never remove local source files automatically.
- Tests use synthetic data/local stores. Mock conformance is not authenticated provider verification. Keep docs honest about stale/unknown health and always-on execution limits.
- Individual subagents need explicit `model: llamport/codex/gpt-6-astra` in this environment; initial default route returned 401. Parallel code work uses isolated worktrees. Review actual changes before cherry-picking.
