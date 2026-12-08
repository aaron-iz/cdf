"""Exercise the actual Unix terminal lifecycle without touching user data."""

import errno
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
import unittest


BINARY = str(Path(sys.argv.pop(1)).resolve())


class Session:
    def __init__(self, config, *args):
        self.master, self.slave = pty.openpty()
        os.set_blocking(self.master, False)
        self.original = termios.tcgetattr(self.slave)
        self.resize(100, 30)
        env = os.environ.copy()
        env.pop("CDF_SHELL_FILE", None)
        env["TERM"] = "xterm-256color"
        self.process = subprocess.Popen(
            [BINARY, "--config", str(config), *args],
            stdin=self.slave,
            stderr=self.slave,
            stdout=subprocess.PIPE,
            env=env,
        )
        self.output = b""

    def resize(self, width, height):
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))

    def send(self, text):
        pending = memoryview(text.encode())
        deadline = time.monotonic() + 10
        while pending:
            if time.monotonic() >= deadline:
                raise AssertionError(f"Input blocked with {len(pending)} bytes remaining")
            readable, writable, _ = select.select([self.master], [self.master], [], 0.1)
            if readable:
                try:
                    self.output += os.read(self.master, 65536)
                except BlockingIOError:
                    pass
            if writable:
                try:
                    written = os.write(self.master, pending[:255])
                except BlockingIOError:
                    continue
                if written:
                    pending = pending[written:]
                    time.sleep(0.02)

    def expect(self, text):
        wanted = text.encode().replace(b" ", b"")
        def contains_text():
            plain = re.sub(rb"\x1b\[[0-?]*[ -/]*[@-~]", b"", self.output)
            return wanted in plain.replace(b" ", b"")
        deadline = time.monotonic() + 10
        while not contains_text():
            if time.monotonic() >= deadline:
                raise AssertionError(f"Missing {text!r}; terminal tail: {self.output[-2000:]!r}")
            ready, _, _ = select.select([self.master], [], [], 0.1)
            if ready:
                try:
                    self.output += os.read(self.master, 65536)
                except OSError as error:
                    if error.errno not in (errno.EAGAIN, errno.EIO, errno.EWOULDBLOCK):
                        raise
                    if error.errno == errno.EIO:
                        break
        if not contains_text():
            raise AssertionError(f"Process exited before {text!r}: {self.output[-2000:]!r}")
        self.output = b""

    def finish(self, expected=0):
        try:
            # macOS PTYs have small buffers; drain rendering while waiting for exit.
            deadline = time.monotonic() + 10
            while self.process.poll() is None:
                if time.monotonic() >= deadline:
                    raise AssertionError(f"Exit timed out; terminal tail: {self.output[-2000:]!r}")
                ready, _, _ = select.select([self.master], [], [], 0.05)
                if ready:
                    try:
                        self.output += os.read(self.master, 65536)
                    except BlockingIOError:
                        pass
            output, _ = self.process.communicate(timeout=10)
            assert self.process.returncode == expected, self.process.returncode
            assert termios.tcgetattr(self.slave) == self.original, "terminal attributes not restored"
            return output.decode()
        finally:
            if self.process.poll() is None:
                self.process.kill()
                self.process.wait()
            os.close(self.master)
            os.close(self.slave)


class TerminalSmoke(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.config = self.root / "favorites.json"
        self.first = self.root / "one"
        self.second = self.root / "two with spaces"
        self.first.mkdir()
        self.second.mkdir()

    def seed(self):
        self.config.write_text(json.dumps([
            {"name": "First", "path": str(self.first)},
            {"name": "Second", "path": str(self.second)},
        ]))

    def session(self, *args):
        session = Session(self.config, *args)
        self.addCleanup(self.cleanup_session, session)
        return session

    @staticmethod
    def cleanup_session(session):
        if session.process.poll() is None:
            session.process.kill()
            session.process.wait()
            os.close(session.master)
            os.close(session.slave)

    def test_manager_add_save_then_picker_navigation(self):
        session = self.session("--manage")
        session.expect("Manage")
        session.send("a")
        session.expect("Add favorite")
        session.send(f"Work\t{self.first}\r")
        session.expect("Updated draft")
        session.send("s")
        self.assertEqual(session.finish(), "")
        self.assertEqual(json.loads(self.config.read_text())[0]["name"], "Work")
        picker = self.session()
        picker.expect("Favorites")
        picker.send("\r")
        self.assertEqual(picker.finish(), str(self.first.resolve()))

    def test_picker_down_and_cancel_restore_terminal(self):
        self.seed()
        picker = self.session()
        picker.expect("Favorites")
        picker.send("\x1b[B\r")
        self.assertEqual(picker.finish(), str(self.second))
        picker = self.session()
        picker.expect("Favorites")
        picker.send("\x03")
        self.assertEqual(picker.finish(130), "")

    def test_manager_discard_preserves_exact_saved_bytes(self):
        self.seed()
        before = self.config.read_bytes()
        session = self.session("manage")
        session.expect("Favorites")
        session.send("d")
        session.expect("Remove favorite?")
        session.send("y")
        session.expect("Removed from draft")
        session.send("q")
        session.expect("Unsaved changes")
        session.send("y")
        self.assertEqual(session.finish(), "")
        self.assertEqual(self.config.read_bytes(), before)

    def test_resize_and_filter_keep_correct_original_index(self):
        self.seed()
        session = self.session()
        session.expect("Favorites")
        session.resize(40, 12)
        session.process.send_signal(signal.SIGWINCH)
        session.send("/Second\r\r")
        self.assertEqual(session.finish(), str(self.second))

    def test_sustained_navigation_preserves_later_edit_and_save(self):
        self.seed()
        session = self.session("--manage")
        session.expect("Manage")
        session.send("\x1b[B\x1b[A" * 200 + "\x1b[Bm1\rs")
        self.assertEqual(session.finish(), "")
        self.assertEqual(
            [item["name"] for item in json.loads(self.config.read_text())],
            ["Second", "First"],
        )


if __name__ == "__main__":
    unittest.main()
