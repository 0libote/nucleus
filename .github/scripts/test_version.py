import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path


class VersionTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        for file in ("Cargo.toml", "Cargo.lock"):
            shutil.copy(file, self.root)

    def stamp(self, *args):
        result = subprocess.check_output(
            [sys.executable, Path(__file__).with_name("version.py").resolve(), *args],
            cwd=self.root,
            text=True,
        ).strip()
        manifest = tomllib.loads((self.root / "Cargo.toml").read_text())
        lock = tomllib.loads((self.root / "Cargo.lock").read_text())
        self.assertEqual(manifest["package"]["version"], result)
        self.assertEqual([p["version"] for p in lock["package"] if p["name"] == "nucleus"], [result])
        return result

    def test_tag_and_backfill(self):
        self.assertEqual(self.stamp("v1.9.0"), "1.9.0")
        self.assertEqual(self.stamp("1.10.0", "--sync"), "1.10.0")
        self.assertEqual(self.stamp("v1.9.0", "--sync"), "1.10.0")
        self.assertEqual(self.stamp("1.9.0"), "1.9.0")

    def test_forgotten_lockfile(self):
        self.stamp("1.2.3")
        lock = self.root / "Cargo.lock"
        lock.write_text(lock.read_text().replace('name = "nucleus"\nversion = "1.2.3"',
                                                'name = "nucleus"\nversion = "1.2.2"'))
        self.assertEqual(self.stamp("v1.2.3", "--sync"), "1.2.3")

    def test_nightly(self):
        self.stamp("v1.2.3")
        self.assertEqual(self.stamp("0" * 40, "--nightly"), "1.2.3-nightly.g000000000000")


if __name__ == "__main__":
    unittest.main()
