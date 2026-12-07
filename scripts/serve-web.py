#!/usr/bin/env python3
"""Serve only the built public bundle on loopback, including Pages security headers."""
import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1] / 'dist'

class PublicHandler(SimpleHTTPRequestHandler):
    def do_GET(self):
        # Mirror Pages' canonical index redirect so offline/reload tests exercise
        # the same response provenance as the real deployment.
        url = urlsplit(self.path)
        if url.path == '/index.html':
            self.send_response(308)
            self.send_header('Location', '/' + ('?' + url.query if url.query else ''))
            self.send_header('Content-Length', '0')
            self.end_headers()
            return
        super().do_GET()

    def end_headers(self):
        # _headers is an application-owned build asset, not a user-supplied config.
        for line in (ROOT / '_headers').read_text().splitlines():
            if line.startswith('  ') and ':' in line:
                key, value = line.strip().split(':', 1)
                self.send_header(key, value.strip())
        super().end_headers()

    def list_directory(self, path):
        self.send_error(404)
        return None

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--port', type=int, default=4173)
    args = parser.parse_args()
    if not (ROOT / 'index.html').is_file():
        parser.error('Build dist first: nix develop --command bash scripts/build-web.sh')
    if any(p.is_symlink() for p in ROOT.rglob('*')) or ROOT.is_symlink():
        parser.error('Refusing symlinks in the public bundle')
    server = ThreadingHTTPServer(('127.0.0.1', args.port), partial(PublicHandler, directory=str(ROOT)))
    print(f'kplr public assets: http://127.0.0.1:{server.server_port} (loopback only)', flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        server.server_close()
