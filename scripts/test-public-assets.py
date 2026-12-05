#!/usr/bin/env python3
"""Check a built bundle's asset identity/cache contract, without network or mutation."""
from pathlib import Path
import hashlib
import json
import re
import runpy
import unittest

ROOT = Path(__file__).resolve().parents[1]
PUBLIC = runpy.run_path(str(ROOT / 'scripts/public-assets.py'))['assets']()
DIST = ROOT / 'dist'

class PublicAssets(unittest.TestCase):
    def test_exact_allowlist_and_source_bytes(self):
        files = {str(p.relative_to(DIST)) for p in DIST.rglob('*') if p.is_file()}
        self.assertEqual(files, set(PUBLIC))
        for name, source in PUBLIC.items():
            with self.subTest(name=name):
                self.assertFalse((DIST / name).is_symlink())
                if name != 'sw.js':
                    self.assertEqual((DIST / name).read_bytes(), source.read_bytes())

    def test_version_changes_with_any_public_source(self):
        version = hashlib.sha256(b''.join(PUBLIC[n].read_bytes() for n in sorted(PUBLIC))).hexdigest()[:16]
        worker = (DIST / 'sw.js').read_text()
        self.assertIn(f"const CACHE = 'kplr-shell-{version}';", worker)
        urls = json.loads(re.search(r'const ASSETS = (\[.*?\]);', worker, re.S).group(1))
        self.assertEqual(set(urls), {'./' + n for n in PUBLIC if n not in ['sw.js', '_headers']})
        self.assertEqual(len(urls), len(set(urls)))
        self.assertFalse(any('Neuropol' in name or name.endswith('.otf') for name in PUBLIC))

    def test_material_provenance(self):
        for item in json.loads((DIST / 'materials/provenance.json').read_text()):
            with self.subTest(name=item['path']):
                self.assertEqual(hashlib.sha256((DIST / 'materials' / item['path']).read_bytes()).hexdigest(), item['sha256'])
        self.assertTrue((DIST / 'icons/elementary/COPYING').is_file())
        self.assertTrue((DIST / 'fonts/OFL.txt').is_file())

if __name__ == '__main__':
    unittest.main()
