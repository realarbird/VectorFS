"""scripts/cloud/smoke-window.sh against a fake xvfb-run and a fake app (m8-windowed-smoke.md)."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).parents[1] / "smoke-window.sh"

# Drops xvfb-run's own options (-a, -s ARG) and runs the rest, without a display.
FAKE_XVFB_RUN = """#!/usr/bin/env bash
while [[ $# -gt 0 ]]; do
    case "$1" in
        -a) shift ;;
        -s) shift 2 ;;
        *) break ;;
    esac
done
exec "$@"
"""

# Prints the smoke-window line FAKE_LINES times, writes a crash report where the app does if
# FAKE_CRASH is set, and exits FAKE_EXIT.
FAKE_APP = """#!/usr/bin/env bash
for ((i = 0; i < ${FAKE_LINES:-1}; i++)); do
    echo "smoke-window: FirstRun drawn in 3 frames, 0.1 s after launch; quitting"
done
if [[ -n "${FAKE_CRASH:-}" ]]; then
    mkdir -p "$HOME/.local/state/vectorfs"
    echo "boom" > "$HOME/.local/state/vectorfs/crash-fake.txt"
fi
exit "${FAKE_EXIT:-0}"
"""


@unittest.skipUnless(sys.platform.startswith("linux"), "smoke-window.sh uses GNU date")
class SmokeWindowScriptTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        root = Path(self.temp.name)
        self.home = root / "home"
        self.home.mkdir()
        self.stubs = root / "stubs"
        self.stubs.mkdir()
        self.app = root / "vectorfs"
        for path, text in ((self.stubs / "xvfb-run", FAKE_XVFB_RUN), (self.app, FAKE_APP)):
            path.write_text(text)
            path.chmod(0o755)

    def tearDown(self):
        self.temp.cleanup()

    def state(self):
        return self.home / ".local/state/vectorfs"

    def run_script(self, **fake):
        env = dict(os.environ)
        for key in ("FAKE_LINES", "FAKE_EXIT", "FAKE_CRASH"):
            env.pop(key, None)
        env.update({"HOME": str(self.home), "PATH": f"{self.stubs}{os.pathsep}{env.get('PATH', '')}"})
        env.update({key: str(value) for key, value in fake.items()})
        done = subprocess.run(
            ["bash", str(SCRIPT), str(self.app)], env=env, capture_output=True, text=True, timeout=60
        )
        return done.returncode, done.stdout + done.stderr

    def test_a_no_state_folder_passes(self):
        code, out = self.run_script()
        self.assertEqual(code, 0, out)
        self.assertIn("1 smoke-window line(s), crash reports 0 before and 0 after", out)

    def test_b_state_folder_there_passes(self):
        self.state().mkdir(parents=True)
        code, out = self.run_script()
        self.assertEqual(code, 0, out)

    def test_c_line_twice_fails(self):
        code, out = self.run_script(FAKE_LINES=2)
        self.assertEqual(code, 1, out)

    def test_d_new_crash_report_fails(self):
        self.state().mkdir(parents=True)
        code, out = self.run_script(FAKE_CRASH=1)
        self.assertEqual(code, 1, out)

    def test_e_new_crash_report_in_a_new_folder_fails(self):
        code, out = self.run_script(FAKE_CRASH=1)
        self.assertEqual(code, 1, out)
        self.assertIn("crash reports 0 before and 1 after", out)

    def test_f_app_exit_code_passes_through(self):
        code, out = self.run_script(FAKE_EXIT=7)
        self.assertEqual(code, 7, out)

    def test_g_no_line_fails(self):
        code, out = self.run_script(FAKE_LINES=0)
        self.assertEqual(code, 1, out)


if __name__ == "__main__":
    unittest.main()
