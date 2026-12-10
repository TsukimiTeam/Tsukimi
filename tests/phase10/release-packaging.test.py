"""Distribution layout tests; generated PE headers are test fixtures, never release inputs."""
import importlib.util
import hashlib
import io
import json
from pathlib import Path
import struct
import tempfile
import tarfile
import unittest
from unittest.mock import patch
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("package_windows", ROOT / "apps/desktop/scripts/package_windows.py")
package = importlib.util.module_from_spec(spec)
spec.loader.exec_module(package)
sys.path.insert(0, str(ROOT / "apps/desktop/scripts"))
import stage_windows_nsis as nsis


class DistributionPackage(unittest.TestCase):
    def test_nsis_test_and_release_overlays_remain_distinct(self):
        with tempfile.TemporaryDirectory(prefix="tsukimi-nsis-test-") as temp:
            root = Path(temp).resolve()
            desktop = root / "desktop"
            (desktop / "target").mkdir(parents=True)
            (desktop / "tauri.nsis.conf.json").write_bytes((ROOT / "apps/desktop/tauri.nsis.conf.json").read_bytes())
            downloads = root / "downloads"
            downloads.mkdir()
            pins = {}
            # Explicit synthetic tool archives test staging, not the NSIS compiler or installation.
            for name in nsis.TOOL_PINS:
                data = io.BytesIO()
                if name.endswith(".zip"):
                    with zipfile.ZipFile(data, "w") as archive:
                        archive.writestr("fixture.txt", "tool fixture")
                else:
                    with tarfile.open(fileobj=data, mode="w:gz") as archive:
                        member = tarfile.TarInfo("package/fixture.txt")
                        member.size = 12
                        archive.addfile(member, io.BytesIO(b"tool fixture"))
                (downloads / name).write_bytes(data.getvalue())
                pins[name] = hashlib.sha256(data.getvalue()).hexdigest()
            notices = root / "notices"
            notices.mkdir()
            for name in package.NOTICE_FILES:
                (notices / name).write_text("Test-only notice", encoding="utf8")
            with patch.object(nsis, "DESKTOP_ROOT", desktop), patch.object(nsis, "TOOL_PINS", pins), patch.object(nsis, "read_image", return_value=b"MZ test fixture"):
                for release in (False, True):
                    result = nsis.stage(downloads, root / package.DESKTOP, root / package.DAEMON, desktop / "target" / str(release), notices, release=release)
                    self.assertEqual(result["testOnly"], not release)
                    config = json.loads(Path(result["overlay"]).read_text("utf8"))["bundle"]
                    self.assertEqual(config["windows"]["webviewInstallMode"]["type"], "downloadBootstrapper" if release else "skip")
                    self.assertEqual("LICENSE" in config["resources"].values(), release)

    def test_release_requires_notices_and_round_trips_license(self):
        with tempfile.TemporaryDirectory(prefix="tsukimi-release-package-") as temp:
            root = Path(temp).resolve()
            image = bytearray(256)
            image[:2] = b"MZ"
            struct.pack_into("<I", image, 60, 64)
            image[64:68] = b"PE\0\0"
            struct.pack_into("<HHIIIHH", image, 68, 0x8664, 0, 0, 0, 0, 2, 2)
            struct.pack_into("<H", image, 88, 0x20B)
            desktop, daemon = root / package.DESKTOP, root / package.DAEMON
            desktop.write_bytes(image)
            daemon.write_bytes(image)
            release = root / f"tsukimi-{package.VERSION}-windows-x64-portable.zip"
            with self.assertRaisesRegex(ValueError, "notices"):
                package.package(desktop, daemon, release, release=True)
            notices = root / "notices"
            notices.mkdir()
            for name in package.NOTICE_FILES:
                (notices / name).write_text("Test-only notice", encoding="utf8")
            result = package.package(desktop, daemon, release, notices, release=True)
            self.assertFalse(result["testOnly"])
            self.assertEqual(result["format"], package.RELEASE_FORMAT)
            contents = package.checked_payloads(release)
            self.assertEqual(contents["LICENSE"], (ROOT / "LICENSE").read_bytes())
            with self.assertRaises(FileExistsError):
                package.package(desktop, daemon, release, notices, release=True)
            old = root / f"tsukimi-{package.VERSION}-windows-x64-portable-test.zip"
            result = package.package(desktop, daemon, old)
            self.assertTrue(result["testOnly"])
            self.assertNotIn("LICENSE", package.checked_payloads(old))
            with zipfile.ZipFile(release, "a") as archive:
                archive.writestr("../unexpected", "payload")
            with self.assertRaisesRegex(ValueError, "members"):
                package.checked_payloads(release)


if __name__ == "__main__":
    unittest.main()
