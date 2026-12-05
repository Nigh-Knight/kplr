# Selected elementary dark icons for kplr

Source: user-supplied `ElementaryGTKPack2`, variant **Elementary GTK Dark X NG**. The pack's `index.theme` describes it as an elementary dark theme with NuoveXT-like icons. Selected after comparing the six supplied variants at their real source sizes. This is the supplied artwork, not newly drawn approximations.

The warm folded folders work with the proposed silver/charcoal material palette; the shared shaded magnifier, gears, locks, paper files and warning icons provide a coherent physical vocabulary. No pixel recoloring, tracing, enlargement, or other modification has been made. `manifest.json` records each file's source-relative path, role, dimensions, byte count and SHA-256. Missing source sizes are listed, not synthesized.

56 PNGs cover 22 roles, in available 32/48/64-pixel sizes, totaling 115,178 bytes. Use native sizes or downsample; never upscale a 16px symbolic icon to navigation size. No whole desktop theme, cache, cursor set, application logos or private content has been imported. The heraldic `security-high` icon was deliberately not selected; the neutral lock communicates encryption more accurately.

## Licensing and attribution

The supplied `AUTHORS` says the package is licensed under **GNU GPL version 2**, with upstream GNOME/Humanity/elementary origins and some Tango public-domain origins. Preserve the conservative GPL-2.0 notice for this subset rather than guessing that specific files are public domain. `AUTHORS`, `CONTRIBUTORS`, and original `index.theme` are unchanged. `COPYING` is the GPL v2 text obtained from https://www.gnu.org/licenses/old-licenses/gpl-2.0.txt.

Credits include Daniel Foré, the elementary contributors, Simon Steinbeiß and the Xfce contributors, and Kiril Kirilov (Cybercop), who produced the Elementary GTK Dark X variant. Full supplied credits accompany the assets.

These assets are **not MIT-licensed merely because application source is MIT**. Retain their separate notices and original source files in distributed assets/source, and confirm distribution obligations before public release. This import does not change the application's license or claim legal clearance for all upstream derivative provenance.

## Integration status

Integrated in the material PWA through `web/icon-map.js`. `scripts/public-assets.py` validates every source hash and explicitly copies the selected PNGs and notices into `dist/icons/elementary/`. The build generates a content-versioned shell-only service-worker list; actual browser tests exercise icons, caching, offline behavior and real Core operations. Downloaded third-party reference-site imagery is not part of this asset set.
