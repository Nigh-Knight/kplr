# Native terminal surface

Mode: Operate. The detailed brief and docs/DECISIONS.md pin this surface; no speculative visual alternatives or external imagery are needed.

## Direction contract

THESIS: A library with evidence beside actions, not a dashboard of decorative metrics. Originals remain the user's responsibility.

OWN-WORLD: Black terminal ground, near-black working panes, blue-violet selected navigation, mint positive actions and amber uncertainty. Text labels accompany every status. Terminal-native typography and simple ASCII file markers avoid icon-font dependencies and sensitive previews.

STORY: Find a file, inspect its recorded protection and providers, verify or recover exact bytes, then follow related jobs. Unknown and stale evidence stay visible.

FIRST VIEWPORT: Compact title and connection mode, five labeled tabs, filter row, library list and adjacent details, persistent action/status footer. Below 90 columns details replace the list on Enter; below 48×14 a clear resize fallback retains quit/help. Cross-navigation preserves the selected file's relationship to providers/jobs.

FORM: Brief-pinned keyboard-first split view; seed: none (brief-pinned). The signature interaction is relationship navigation from a file to its providers and durable jobs without exposing content.

FINISH: TestBackend captures and navigation/resize tests review the rendered terminal surface. No raster assets ship. Unix PTY smoke passed for standard fallback and simulated Kitty responses, navigation, resize and terminal cleanup. Real Kitty GUI review remains unperformed.

## Interaction and evidence

- Tab / Shift+Tab or 1–5: sections; Up/Down or j/k: rows; /: search; Esc: back/reset; Enter: details; ?: help; !: full status. Help/status scroll on narrow terminals.
- v verify, r recover to an explicitly entered NEW path, o schedule rotation to an explicitly entered provider (retain source), y retry selected job, g one bounded job pass, b catalog copy, R restore with explicit confirmation, n rename.
- p related providers, J related jobs, f related library. No deletion or hidden background executor.
- Status shows elapsed time during remote operations, with a 120-second deadline. Refresh failures retain old rows explicitly labeled stale. Ctrl+C exits; in-flight mutation completion is unknown and must be inspected before retrying.
- Safe capability-relative dev-store IO and exclusive private local outputs are shared with CLI actions. Config secrets and provider endpoints are never rendered.
