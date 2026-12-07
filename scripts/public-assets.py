#!/usr/bin/env python3
"""Single explicit build allowlist. No directory-wide copies of private files."""
from pathlib import Path
import hashlib
import json
import shutil

ROOT = Path(__file__).resolve().parents[1]
SHELL = ['index.html', 'privacy.html', 'terms.html', 'google-drive-setup.html', 'app.js', 'safety.js', 'google-auth.js', 'drive-session.js', 'device-state.js', 'operation-ui.js', 'diagnostics.js', 'updates.js', 'public-config.json', 'icon-map.js', 'styles.css', 'manifest.webmanifest', 'sw.js', '_headers', 'pkg/kplr_wasm.js', 'pkg/kplr_wasm_bg.wasm']
FONTS = ['Rajdhani-Medium.woff2', 'Rajdhani-SemiBold.woff2', 'Rajdhani-Bold.woff2', 'Michroma-Regular.woff2', 'OFL.txt', 'Michroma-OFL.txt', 'README.txt']
MATERIALS = ['brushed.webp', 'anodized.webp', 'graphite.webp', 'paper.webp', 'wordmark.png', 'library-title.png', 'connections-title.png', 'jobs-title.png', 'recovery-title.png', 'connect-title.png', 'app-192.png', 'app-512.png', 'provenance.json', 'README.txt']
ICON_NOTICES = ['AUTHORS', 'CONTRIBUTORS', 'COPYING', 'README.md', 'index.theme', 'manifest.json']

def assets():
    result = {name: ROOT / 'web' / name for name in SHELL}
    result.update({f'fonts/{name}': ROOT / 'web/fonts' / name for name in FONTS})
    result.update({f'materials/{name}': ROOT / 'web/materials' / name for name in MATERIALS})
    icons = ROOT / 'assets/icons/elementary-dark-x'
    for item in json.loads((icons / 'manifest.json').read_text())['entries']:
        name = item['path']
        source = icons / name
        assert not Path(name).is_absolute() and '..' not in Path(name).parts
        assert not source.is_symlink() and source.is_file()
        assert hashlib.sha256(source.read_bytes()).hexdigest() == item['sha256'], f'Changed icon: {name}'
        result[f'icons/elementary/{name}'] = source
    result.update({f'icons/elementary/{name}': icons / name for name in ICON_NOTICES})
    return result

if __name__ == '__main__':
    public = assets()
    for name, source in public.items():
        assert source.is_file() and not source.is_symlink(), f'Missing/unsafe public asset: {name}'
        target = ROOT / 'dist' / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    # Content-address the shell cache, so stale material/font/JS assets cannot survive a release.
    version = hashlib.sha256(b''.join(public[n].read_bytes() for n in sorted(public))).hexdigest()[:16]
    worker = ROOT / 'dist/sw.js'
    body = worker.read_text().replace("const CACHE = 'kplr-shell-v2';", f"const CACHE = 'kplr-shell-{version}';")
    start = body.index('const ASSETS = [')
    end = body.index('];', start) + 2
    cacheable = ['./' + n for n in public if n not in ['_headers', 'sw.js']]
    body = body[:start] + 'const ASSETS = ' + json.dumps(cacheable, indent=2) + ';' + body[end:]
    worker.write_text(body)
    print(f'Copied {len(public)} explicitly allowed public assets; versioned shell {version}.')
