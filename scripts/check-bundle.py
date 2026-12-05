#!/usr/bin/env python3
"""Reject unexpected/private files, credentials, and missing static entrypoints."""
from pathlib import Path
import re

root = Path(__file__).resolve().parents[1] / 'dist'
allowed = {'index.html', 'app.js', 'styles.css', 'manifest.webmanifest', 'sw.js', 'icon.svg', '_headers', 'pkg/kplr_wasm.js', 'pkg/kplr_wasm_bg.wasm'}
files = {str(p.relative_to(root)) for p in root.rglob('*') if p.is_file()}
assert files <= allowed, f'Unexpected bundle files: {files - allowed}'
assert {'index.html', 'app.js', 'styles.css', 'pkg/kplr_wasm_bg.wasm'} <= files, 'Incomplete build'
patterns = [r'AKIA[A-Z0-9]{16}', r'-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----', r'/home/kepler/', r'(?i)(?:secret_key|access_key|session_token)\s*[:=]\s*[\"\'][A-Za-z0-9/+]{20,}[\"\']']
for path in root.rglob('*'):
    if not path.is_file() or path.suffix == '.wasm':
        continue
    text = path.read_text()
    for pattern in patterns:
        assert not re.search(pattern, text), f'Potential private data in {path.name}'
size = sum(p.stat().st_size for p in root.rglob('*') if p.is_file())
print(f'Bundle allowlist/credential-pattern check passed: {len(files)} assets, {size:,} bytes. This is not a proof against all secret formats.')
