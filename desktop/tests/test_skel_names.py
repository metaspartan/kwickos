import os
import re
import unittest

SKEL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs", "etc", "skel")
SAFE = re.compile(r"^[A-Za-z0-9 ._+@,=-]+$")


class SkelNames(unittest.TestCase):
    def test_adduser_accepts_every_skel_name(self):
        bad = []
        for root, dirs, files in os.walk(SKEL):
            for name in dirs + files:
                if not SAFE.match(name):
                    bad.append(os.path.relpath(os.path.join(root, name), SKEL))
        self.assertEqual(bad, [], "Debian adduser refuses to copy these from /etc/skel")


if __name__ == "__main__":
    unittest.main()
