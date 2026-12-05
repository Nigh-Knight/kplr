#!/usr/bin/env python3
"""Synthetic Unix PTY smoke: launch actual TUI, exercise fallback/Kitty and cleanup.
Usage: python3 crates/kplr-cli/tests/terminal_smoke.py target/debug/kplr
Only temporary local stores/configs are used. No third-party Python dependencies.
"""
import fcntl
import os
from pathlib import Path
import pty
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time


def terminal(binary, config, kitty):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 120, 0, 0))
    original = termios.tcgetattr(slave)

    def session():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    process = subprocess.Popen(
        [binary, "--config", str(config), "tui"],
        stdin=slave, stdout=slave, stderr=slave, preexec_fn=session,
        env={**os.environ, "TERM": "xterm-256color"},
    )
    captured = bytearray()
    sent = False
    answered = False
    deadline = time.monotonic() + 12
    try:
        while time.monotonic() < deadline and process.poll() is None:
            if select.select([master], [], [], 0.1)[0]:
                chunk = os.read(master, 65536)
                captured.extend(chunk)
            if kitty and not answered and b"\x1b[?u" in captured:
                os.write(master, b"\x1b[?1u\x1b[?1;2c")
                answered = True
            if not sent and b"Catalog refreshed" in captured:
                os.write(master, b"2?\x1b1\r")
                time.sleep(0.2)
                fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 20, 60, 0, 0))
                os.kill(process.pid, signal.SIGWINCH)
                time.sleep(0.2)
                os.write(master, b"q")
                sent = True
        assert process.wait(timeout=2) == 0, "TUI did not exit cleanly"
        while select.select([master], [], [], 0.05)[0]:
            captured.extend(os.read(master, 65536))
        assert b"Library" in captured and b"Providers" in captured
        assert b"\x1b[?1049l" in captured, "alternate screen was not restored"
        assert termios.tcgetattr(slave) == original, "terminal attributes were not restored"
        if kitty:
            assert answered and b"Kitty enhanced keys" in captured
        else:
            assert b"standard keys" in captured
        print(f"PASS PTY {'Kitty detection' if kitty else 'standard fallback'} + navigation/resize/RAII cleanup")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        os.close(master)
        os.close(slave)


def main():
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix="kplr-cli-synthetic-") as temporary:
        root = Path(temporary)
        server = subprocess.Popen(
            [binary, "dev-server", "--data", str(root / "store"), "--port", "0"],
            stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
        )
        try:
            assert select.select([server.stderr], [], [], 5)[0], "server startup timed out"
            url = next(part for part in server.stderr.readline().split() if part.startswith("http://"))
            config = root / "client.json"
            subprocess.run([binary, "--config", str(config), "init", "--dev-url", url],
                           check=True, capture_output=True, timeout=10)
            terminal(binary, config, kitty=False)
            terminal(binary, config, kitty=True)
        finally:
            server.terminate()
            server.wait(timeout=5)


if __name__ == "__main__":
    main()
