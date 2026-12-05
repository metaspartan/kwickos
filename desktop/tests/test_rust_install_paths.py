import os
import re
import unittest

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
RUST = os.path.join(ROOT, "src", "rust")


def binaries(manifest):
    with open(manifest, encoding="utf-8") as f:
        text = f.read()
    bins = re.findall(r'\[\[bin\]\][^\[]*?name\s*=\s*"([^"]+)"', text, re.S)
    if bins:
        return set(bins)
    pkg = re.search(r'\[package\][^\[]*?name\s*=\s*"([^"]+)"', text, re.S)
    return {pkg.group(1)} if pkg else set()


class RustInstallPaths(unittest.TestCase):
    def test_every_installed_binary_is_built_by_its_crate(self):
        for crate in sorted(os.listdir(RUST)):
            d = os.path.join(RUST, crate)
            manifest = os.path.join(d, "Cargo.toml")
            if not os.path.isfile(manifest):
                continue
            path = os.path.join(d, "install-path")
            self.assertTrue(os.path.isfile(path), crate + " has no install-path")
            built = binaries(manifest)
            with open(path, encoding="utf-8") as f:
                for line in f:
                    parts = line.split()
                    if not parts:
                        continue
                    name = parts[0] if len(parts) == 2 else crate
                    self.assertIn(name, built, crate + ": install-path names " + name + " but the crate builds " + ", ".join(sorted(built)))


if __name__ == "__main__":
    unittest.main()
