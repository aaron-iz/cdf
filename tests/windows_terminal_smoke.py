"""Windows ConPTY coverage for sustained input and installed native shell hooks."""

import json
import os
from pathlib import Path
import shutil
import subprocess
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
        self.first = self.root / "first [x]"
        self.second = self.root / "second [x]"
        self.first.mkdir()
        self.second.mkdir()
        for directory in (self.first, self.second):
            (directory / "native-marker").write_text("present", encoding="utf-8")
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

    def assert_native_hook_navigates_without_path(self, shell):
        installed = self.root / "installed ' [native]"
        installed.mkdir()
        binary = installed / "cdf.exe"
        shutil.copy2(BINARY, binary)
        initializer = subprocess.run(
            [str(binary), "init", "powershell"],
            check=True,
            capture_output=True,
            encoding="utf-8",
        ).stdout
        profile = self.root / "native.ps1"
        profile.write_text(
            "$env:Path = ''\n"
            + initializer
            + '\ncdf\nWrite-Output "CDF_PICKER_CWD=$((Get-Location).ProviderPath)"\n'
            + "if (-not (Get-ChildItem -LiteralPath . | Where-Object Name -eq 'native-marker')) { exit 1 }\n"
            + 'cdf 1\nWrite-Output "CDF_INDEX_CWD=$((Get-Location).ProviderPath)"\n'
            + "if (-not (Get-ChildItem -LiteralPath . | Where-Object Name -eq 'native-marker')) { exit 1 }\n",
            encoding="utf-8-sig",
        )
        original_data = self.config.read_bytes()
        powershell = shutil.which(shell)
        self.assertIsNotNone(powershell)
        session = Session(
            powershell,
            f'-NoLogo -NoProfile -File "{profile}"',
            cwd=self.root,
            env={"CDF_CONFIG": str(self.config)},
        )
        self.addCleanup(session.terminal.cancel_io)
        session.expect("Favorites")

        session.send("\x1b[B\r")
        output = session.finish()

        for marker, expected in (
            ("CDF_PICKER_CWD=", self.second),
            ("CDF_INDEX_CWD=", self.first),
        ):
            self.assertIn(marker, output)
            reported = output.split(marker, 1)[1].splitlines()[0]
            self.assertTrue(
                os.path.samefile(reported, expected),
                f"native hook selected {reported!r}, expected {expected!s}",
            )
        self.assertEqual(self.config.read_bytes(), original_data)
        self.assertEqual(Path.cwd(), ROOT, "the parent process must not change directory")

    def test_native_hook_navigates_in_windows_powershell_without_path(self):
        self.assert_native_hook_navigates_without_path("powershell.exe")

    def test_native_hook_navigates_in_powershell_7_without_path(self):
        self.assert_native_hook_navigates_without_path("pwsh.exe")


if __name__ == "__main__":
    if os.name != "nt":
        raise SystemExit("Windows terminal smoke tests require Windows")
    unittest.main()
