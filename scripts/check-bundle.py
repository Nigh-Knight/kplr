#!/usr/bin/env python3
"""Reject unexpected/private files, credentials, and missing static entrypoints."""
from pathlib import Path
import re
import runpy

root = Path(__file__).resolve().parents[1] / 'dist'
allowed = set(runpy.run_path(str(root.parent / 'scripts/public-assets.py'))['assets']())
assert not any(p.is_symlink() for p in root.rglob('*')), 'Symlink in public bundle'
files = {str(p.relative_to(root)) for p in root.rglob('*') if p.is_file()}
assert files <= allowed, f'Unexpected bundle files: {files - allowed}'
assert files == allowed, f'Incomplete build: {allowed - files}'
patterns = [r'AKIA[A-Z0-9]{16}', r'-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----', r'/home/kepler/', r'(?i)(?:secret_key|access_key|session_token)\s*[:=]\s*[\"\'][A-Za-z0-9/+]{20,}[\"\']']
for path in root.rglob('*'):
    if not path.is_file() or path.suffix in {'.wasm', '.png', '.webp', '.woff2'}:
        continue
    text = path.read_text()
    for pattern in patterns:
        assert not re.search(pattern, text), f'Potential private data in {path.name}'
size = sum(p.stat().st_size for p in root.rglob('*') if p.is_file())
print(f'Bundle allowlist/credential-pattern check passed: {len(files)} assets, {size:,} bytes. This is not a proof against all secret formats.')
