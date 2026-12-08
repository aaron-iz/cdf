"""Windows ConPTY coverage for sustained input and the legacy Node launcher."""

import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import time
import unittest

from winpty import PTY


ROOT = Path(__file__).resolve().parents[1]
BINARY = Path(sys.argv.pop(1)).resolve() if len(sys.argv) > 1 else (
    ROOT / "target" / "release" / "cdf.exe"
)


def windows_environment(values):
    env = os.environ.copy()
    env.pop("CDF_SHELL_FILE", None)
    env.update(values)
    return "".join(f"{key}={value}\0" for key, value in env.items())


class Session:
    def __init__(self, executable, arguments="", *, cwd=ROOT, env=None):
        self.terminal = PTY(100, 30)
        self.output = ""
        self.terminal.spawn(
            str(executable),
            arguments,
            cwd=str(cwd),
            env=windows_environment(env or {}),
        )

    def read_available(self):
        while True:
            text = self.terminal.read(blocking=False)
            if not text:
                break
            self.output += text

    def expect(self, text):
        deadline = time.monotonic() + 15
        while text not in self.output.replace("\x1b", ""):
            if not self.terminal.isalive() or time.monotonic() >= deadline:
                self.read_available()
                raise AssertionError(
                    f"Missing {text!r}; alive={self.terminal.isalive()}; "
                    f"tail={self.output[-2000:]!r}"
                )
            self.read_available()
            time.sleep(0.01)
        self.read_available()

    def send(self, text):
        self.terminal.write(text)

    def finish(self, expected=0):
        deadline = time.monotonic() + 15
        while self.terminal.isalive():
            if time.monotonic() >= deadline:
                raise AssertionError(f"Exit timed out; tail={self.output[-2000:]!r}")
            self.read_available()
            time.sleep(0.01)
        self.read_available()
        status = self.terminal.get_exitstatus()
        if status != expected:
            raise AssertionError(f"Unexpected exit {status}; tail={self.output[-2000:]!r}")
        return self.output


class WindowsTerminalSmoke(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="cdf-windows-terminal-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.config = self.root / "favorites.json"
        self.first = self.root / "first"
        self.second = self.root / "second"
        self.first.mkdir()
        self.second.mkdir()
        self.favorites = [
            {"name": "First", "path": str(self.first)},
            {"name": "Second", "path": str(self.second)},
        ]
        self.config.write_text(json.dumps(self.favorites), encoding="utf-8")

    def test_sustained_navigation_move_and_save_preserves_order(self):
        session = Session(
            BINARY,
            f'--config "{self.config}" --manage',
            cwd=self.root,
        )
        self.addCleanup(session.terminal.cancel_io)
        session.expect("Manage")

        session.send("\x1b[B\x1b[A" * 200 + "\x1b[Bm1\rs")
        session.finish()

        saved = json.loads(self.config.read_text(encoding="utf-8"))
        self.assertEqual([item["name"] for item in saved], ["Second", "First"])

    def test_old_powershell_function_changes_directory_through_node_launcher(self):
        powershell = shutil.which("powershell.exe") or shutil.which("pwsh.exe")
        node = shutil.which("node.exe") or shutil.which("node")
        self.assertIsNotNone(powershell)
        self.assertIsNotNone(node)
        launcher = ROOT / "index.js"
        profile = self.root / "legacy.ps1"
        profile.write_text(
            "\n".join(
                [
                    f"$cdfScript = '{launcher}'",
                    "$path = node $cdfScript",
                    "if ($LASTEXITCODE -eq 0 -and $path) { Set-Location $path.Trim() }",
                    'Write-Output "CDF_LEGACY_CWD=$((Get-Location).Path)"',
                ]
            ),
            encoding="utf-8",
        )
        session = Session(
            powershell,
            f'-NoLogo -NoProfile -File "{profile}"',
            cwd=self.root,
            env={"CDF_BINARY": str(BINARY), "CDF_CONFIG": str(self.config)},
        )
        self.addCleanup(session.terminal.cancel_io)
        session.expect("Favorites")

        session.send("\x1b[B\r")
        output = session.finish()

        self.assertIn("CDF_LEGACY_CWD=", output)
        reported = output.split("CDF_LEGACY_CWD=", 1)[1].splitlines()[0]
        self.assertTrue(
            os.path.samefile(reported, self.second),
            f"legacy function selected {reported!r}, expected {self.second!s}",
        )
        self.assertEqual(Path.cwd(), ROOT, "the parent process must not change directory")


if __name__ == "__main__":
    if os.name != "nt":
        raise SystemExit("Windows terminal smoke tests require Windows")
    unittest.main()
