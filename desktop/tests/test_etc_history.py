import hashlib
import os
import unittest

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))


class EtcHistoryTest(unittest.TestCase):
    def setUp(self):
        with open(os.path.join(ROOT, "config", "etc-managed"), encoding="utf-8") as f:
            self.managed = [line.strip() for line in f if line.strip()]
        self.history = set()
        with open(os.path.join(ROOT, "config", "etc-history.md5"), encoding="utf-8") as f:
            for line in f:
                parts = line.split()
                if len(parts) == 2:
                    self.history.add((parts[0], parts[1]))

    def test_every_managed_file_exists(self):
        for rel in self.managed:
            self.assertTrue(os.path.isfile(os.path.join(ROOT, "rootfs", rel)), rel)

    def test_current_versions_are_recorded(self):
        for rel in self.managed:
            with open(os.path.join(ROOT, "rootfs", rel), "rb") as f:
                digest = hashlib.md5(f.read().replace(b"\r", b"")).hexdigest()
            self.assertIn((digest, "/" + rel), self.history, "run scripts/etc-history.sh after changing rootfs/" + rel)

    def test_history_only_names_managed_files(self):
        names = {"/" + rel for rel in self.managed}
        for _, path in self.history:
            self.assertIn(path, names)


if __name__ == "__main__":
    unittest.main()
