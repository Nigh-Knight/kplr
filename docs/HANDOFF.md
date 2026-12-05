# Session handoff — start here after resetting context

## User intent

The user plans to continue with a model they called "six Astra" in a fresh session. They explicitly requested a new project directory populated with enough documentation to continue without repeating the discussion. They do not want RPIV stages/workflows. Use direct engineering work.

They approved archiving the old `kplr` directory and reusing that path for the new project, retaining the same GitHub repository on a new rebuild branch rather than overwriting main.

Read README.md, PROJECT.md, ENGINEERING.md, PROVIDERS.md and COVERAGE-AUDIT.md (all except README under docs/). The audit adds smaller context, legacy continuity, deployment-command intent, a risk index and a distinction between user decisions and assistant proposals. These documents record the new priorities and unresolved feasibility checks. Do not treat an old AGENTS.md as the replacement specification.

## Filesystem and Git actions performed

- Renamed `/home/kepler/Projects/kplr` to `/home/kepler/Projects/kplr-archive`.
- Created a separate local clone at `/home/kepler/Projects/kplr` with `--no-hardlinks --no-checkout`, retaining committed history independently rather than using a shared Git worktree.
- Initially set origin to the legacy `https://github.com/Nigh-Knight/keplr.git`; GitHub's successful push reported the repository moved to `https://github.com/Nigh-Knight/kplr.git`. Updated the fresh clone's origin to that canonical URL; archive remote unchanged.
- Created orphan branch **rebuild**, deliberately empty of tracked legacy implementation.
- Wrote only documentation; no Cargo scaffolding or application implementation.
- Old checkout stays on main at **96c5b575d0b29058b940e1e431eb096c563a78df**. Legacy main remains in the new clone as historical reference.
- New root history means eventual replacement of main requires a deliberate operation. One non-force option later is a reviewed tree-replacement commit on a branch descending from main, retaining old main history. Do not force-push main or merge unrelated histories without explicit approval.
- Initial documentation was committed and pushed as c6bdb46; canonical GitHub URL correction was committed and pushed as 83a48a3. Subsequent audit commits are discoverable with git log. Always verify current git status and remote refs rather than infer later push success from this document.

## Archive contents and dirty worktree

The old project was about 12 GB at the time of the move. It was preserved intact rather than cleaned. Prior status (unchanged after move):

```
 M BACKLOG_v0.2.md
 m third_party/MEGAcmd
?? .codex
?? target-agent/
?? target-clippy/
?? target-clippy95/
?? target-codex/
?? third_party/vcpkg/
```

Do not assume untracked paths are disposable compiler output. `.codex`, submodules, source edits and credentials need separate treatment. No secret contents were inspected or copied into the rebuild.

The current agent session started in the old directory; after the move its process working directory may still refer to the archived inode. All subsequent tools should use explicit absolute paths or `cd /home/kepler/Projects/kplr`. Start the next session in the fresh directory.

## Existing installed application and personal state — protect these

Installed command:
`/home/kepler/.local/bin/kplr`

Existing state lives OUTSIDE the project:
- `/home/kepler/.config/kplr/config.toml`
- `/home/kepler/.config/kplr/manifest.db`
- `/home/kepler/.config/kplr/secrets/`

Credential filenames observed (contents NOT read):
`blomp.json`, `dropbox.json`, `filen.json`, `google.json`, `koofr.json`, `mega.json`, `onedrive.json`, `yandex_disk.json`.

All observed credential files had mode 0600. Config and manifest had mode 0644. Do not copy credentials/catalog into Git, print secrets, overwrite these paths, or run a new initialization against them without approval. Other provider tooling such as MEGAcmd may keep separate sessions; the inventory above is not a full system-wide secret audit.

Read-only SQLite connection showed **580 file records** and **3,147 fragment records**, with tables `files`, `fragments`, and `chunk_metadata`. These are catalog counts, not 580 verified healthy active backups.

Installed `kplr list` succeeded. Output included:
- `(ungrouped)`: 54 files, ~1.2 GB, 166/166 catalog fragments.
- `Obsidian Vault/`: 242 files, ~93.2 MB, 1452/1452 catalog fragments.
- `XMWF/`: 17 files, ~49.4 MB, 68/69 catalog fragments.

Only a bounded portion of output was examined; do not infer the rest of the inventory. The 68/69 discrepancy is NOT proof of data loss or live provider failure. Actual retrievability was not tested. No stored files were downloaded, deleted, migrated or uploaded in this session.

## Legacy implementation anchors

Under `/home/kepler/Projects/kplr-archive`:

- `README.md`: stale CLI-only/local-manifest and inconsistent 4-of-6 description.
- `architecture/WEEKEND_PRD.md`, `FEATURE_LIST.md`, `PROJECT_SCAFFOLD.md`, `CODEX_PROMPTS.md`: mostly old fixed-catalog, full-file Shamir 4-of-8 plans; requirements checklists do not prove completion.
- `BACKLOG_v0.2.md`: "kplr everywhere" modular direction: core/CLI/daemon/FFI, plugins, integrations. These are proposals, not all implemented or approved now.
- `Cargo.toml`: one `kplr` package, not yet the proposed split workspace.
- `src/storage/config.rs`: seven-provider catalog, default erasure threshold 5, 10 GiB max file and 1 GiB chunk defaults; state-path logic.
- `src/storage/secrets.rs`: credential load/save and owner-only file modes.
- `src/cli/commands/shard.rs`: new upload path uses ErasureCoder, compress → encrypt → code; capacity-aware placement and remote operations.
- `src/crypto/fragmentation.rs`: Reed–Solomon implementation plus legacy Shamir Fragmenter.
- `src/cli/commands/recover.rs`: erasure reconstruction and legacy Shamir recovery paths; needs catalog salt/metadata, not passphrase alone.
- `src/storage/manifest.rs`, `src/models/`: actual catalog schema/format evidence.
- `src/cli/mod.rs`: includes delete and cleanup-partials despite older exactly-five-command instructions.
- `src/providers/`: active and obsolete adapters coexist. Presence of source is not evidence live provider works.
- MEGA integration uses vendored/bundled/native MEGAcmd tools, not browser-ready by assumption.

Legacy AGENTS.md contradicts itself on catalog/threshold and forbids several features now expressly wanted. It was retained in the archive, not copied into the fresh project.

## Corrections to avoid repeating

- User does NOT want provider-native galleries/players or routine provider-site visits.
- TUI is remote library plus global management, not a general local filesystem explorer.
- User does NOT want to build a recipient-facing sharing viewer or buy a domain.
- Remote catalog is intended, not laptop-authoritative metadata.
- Static hosting alone does not execute unattended jobs, but do not silently make laptop uptime mandatory.
- Browser clients can hold user-scoped authorization; do not incorrectly claim all credentials force a server. Shared privileged secrets must not be bundled into static assets.
- Encryption overhead is tiny; current erasure coding is not full-file Shamir.
- No custom scrambling/steganography as a capacity/privacy shortcut.
- Public hosting and private encrypted contents are separate properties; assess honestly rather than blanket rejecting encrypted objects on public-link hosts.
- "View without downloading" means no required save/full download, not zero byte transfer or impossible capture. Trusted recipient copying is accepted.
- Provider research is incomplete; do not convert unknowns or transient HTTP errors into definitive guarantees/rejections.

## Suggested next execution sequence

1. Verify location, branch, documentation commit and archive safety. Read current documents; do not restart open-ended brainstorming.
2. Inspect legacy catalog/recovery requirements read-only and isolate rebuild test state. Decide minimum compatibility/migration path before touching existing backups.
3. Choose a small first vertical slice and establish Rust workspace/Nix tooling and tests. Scope Core versus native/browser adapters explicitly.
4. Resolve remote catalog/bootstrap/concurrency and automation execution choices with concrete trade-offs where user decisions are necessary.
5. Obtain approval for disposable account-backed provider tests; public checks are the only tests authorized so far.
6. Implement incrementally, update docs with actual state, verify and commit each finished chunk. Keep new work away from the archived personal library until safely tested.

## Validation status at handoff

The rebuild now has a tested local first release. See `docs/DELIVERY.md` and `docs/TEST-RESULTS.md` for current evidence. Workspace tests, strict clippy, release WASM/static bundle, pinned Chromium browser checks against the actual Rust loopback service, PTY TUI checks, legacy synthetic recovery tests, and `nix build --no-link` passed. No personal catalog/config/secrets were opened, and no live provider account, test upload, deployment, billing, or account setting was touched.

Next human-controlled steps are: approve a disposable provider/account test plan; qualify authenticated provider reads/writes and browser CORS; choose a Cloudflare Pages project and approve deployment; decide whether/where an always-on executor is acceptable; and separately approve any read-only export/recovery exercise for the existing personal library. Large-file streaming, external temporary-sharing API conformance, real-phone memory/performance, and independent paid safety review remain open. User wants regular commits while building; never stage archive changes into rebuild commits.
