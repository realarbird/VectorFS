"""scripts/cloud/package-check.py's gate 2 sort on a small strace file (m8-package.md, gate 2;
m8-offline-seed.md, ruling 3's follow-up)."""

import importlib.util
from pathlib import Path
import tempfile
import unittest

SCRIPT = Path(__file__).parents[1] / "package-check.py"
_spec = importlib.util.spec_from_file_location("package_check", SCRIPT)
package_check = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(package_check)


class Gate2SortTests(unittest.TestCase):
    def test_the_logs_folder_is_allowed_and_only_a_stray_write_is_elsewhere(self):
        with tempfile.TemporaryDirectory() as d:
            work = Path(d)
            home, out, tree = work / "home", work / "out", work / "pkg" / "VectorFS"
            log = home / ".local" / "state" / "vectorfs" / "vectorfs-20261220-120000-1.log"
            stray = home / ".config" / "elsewhere.txt"
            lines = [
                # The log's folder, made with its two ancestors, then this launch's file.
                f'mkdir("{home}/.local/state/vectorfs", 0777) = -1 ENOENT (No such file or directory)',
                f'mkdir("{home}/.local", 0777) = 0',
                f'mkdir("{home}/.local/state", 0777) = 0',
                f'mkdir("{home}/.local/state/vectorfs", 0777) = 0',
                f'openat(AT_FDCWD<{work}>, "{log}", O_WRONLY|O_CREAT|O_EXCL|O_CLOEXEC, 0666) = 3<{log}>',
                # The cache, made under HOME/.cache.
                f'mkdir("{home}/.cache", 0700) = 0',
                f'mkdir("{home}/.cache/vectorfs", 0700) = 0',
                # A file read inside the tree, and one written outside every allowed folder.
                f'openat(AT_FDCWD<{work}>, "{tree}/data/a.bin", O_RDONLY|O_CLOEXEC) = 4<{tree}/data/a.bin>',
                f'openat(AT_FDCWD<{work}>, "{stray}", O_WRONLY|O_CREAT|O_TRUNC|O_CLOEXEC, 0644) = 5<{stray}>',
            ]
            trace = work / "t.1"
            trace.write_text("\n".join(lines) + "\n")
            found = package_check.writes([trace], work, tree, work / "checkout", work / "storage",
                                         package_check.allowed_roots(home, out))
        self.assertEqual(found["count"], len(lines))
        self.assertEqual(found["elsewhere"], {f"openat {stray}"})
        self.assertEqual(found["ancestors"], {str(home / ".cache"), str(home / ".local"),
                                              str(home / ".local" / "state")})
        self.assertEqual(found["opened"], {str(tree / "data" / "a.bin")})
        self.assertEqual(found["inside"], set())
        self.assertEqual(found["looked"], set())


if __name__ == "__main__":
    unittest.main()
