# keplr v0.2.0 Backlog
Features deferred from earlier planning:

Promoted to the v1 architecture spec:
- Multi-file sharding via `keplr shard <file> [more_files...]`
- Optional `--delete-after-upload` behavior on `shard`

## Integrate MEGAcmd as Managed Submodule
- **Why proposed:** Vendored MEGAcmd integration under Nix surfaced repeated dependency and build-environment issues that are easier to address with a dedicated later-version integration pass.
- **Estimated complexity:** High
- **Dependencies:** Final MEGA provider command-path strategy, packaged MEGAcmd install flow, and a defined cross-platform distribution approach for Linux and macOS
- **Out of scope reason:** v1 only needs MEGA support to work; turning MEGAcmd submodule management into a maintained product path adds packaging and toolchain complexity beyond the current scope
