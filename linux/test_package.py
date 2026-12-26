import configparser
from pathlib import Path
import struct
import tempfile
import unittest
from xml.etree import ElementTree as ET

import package as pkg


class PackageTests(unittest.TestCase):
    def test_arch(self):
        with tempfile.TemporaryDirectory() as tmp:
            f = Path(tmp)/"app"
            for name, e_machine, other in (("aarch64", 183, "x86_64"), ("x86_64", 62, "aarch64")):
                f.write_bytes(struct.pack("<16sHH", b"\x7fELF\x02\x01", 3, e_machine))
                pkg.check_elf(f, name)
                with self.assertRaises(ValueError):
                    pkg.check_elf(f, other)
            f.write_bytes(b"MZ")
            with self.assertRaises(ValueError):
                pkg.check_elf(f, "aarch64")

    def test_labels(self):
        self.assertEqual(pkg.ARCHES["aarch64"][:2], ("arm64", "arm64"))
        self.assertEqual(pkg.ARCHES["x86_64"][:2], ("x64", "amd64"))

    def test_host_baseline(self):
        pkg.check_glibc("GLIBC_2.17 GLIBC_2.35 GLIBC_2.9")
        for bad in ("GLIBC_2.35 GLIBC_2.36", "GLIBC_2.40", "unknown"):
            with self.assertRaises(ValueError):
                pkg.check_glibc(bad)

    def test_staging(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            library = root/"libraylib.so.550"
            library.write_bytes(b"fixture")
            extra_so = root/"libdatachannel.so.0.25"
            extra_so.write_bytes(b"rtc")
            extra_lic = root/"rtc-LICENSE"
            extra_lic.write_text("MPL-2.0", encoding="utf-8")
            prefix = root/"usr"
            pkg.install_files(
                prefix,
                pkg.HERE/"AppRun",
                library,
                extra_libs=[extra_so],
                extra_licenses=[(extra_lic, "libdatachannel-LICENSE")],
            )
            config = configparser.ConfigParser()
            config.read(prefix/f"share/applications/{pkg.APP}.desktop", encoding="utf-8")
            entry = config["Desktop Entry"]
            self.assertTrue((prefix/"bin"/entry["Exec"]).is_file())
            self.assertTrue((prefix/"lib/crownsoid"/library.name).is_file())
            self.assertTrue((prefix/"lib/crownsoid"/extra_so.name).is_file())
            self.assertTrue((prefix/"share/licenses/crownsoid/libdatachannel-LICENSE").is_file())
            self.assertEqual(entry["Icon"], pkg.APP)
            ET.parse(prefix/f"share/icons/hicolor/scalable/apps/{pkg.APP}.svg")
            metadata = ET.parse(prefix/f"share/metainfo/{pkg.APP}.metainfo.xml")
            self.assertEqual(metadata.findtext("id"), pkg.APP)
            self.assertEqual(metadata.findtext("launchable"), pkg.APP+".desktop")
            self.assertTrue((prefix/"share/licenses/crownsoid/raylib-LICENSE").is_file())

    def test_build_jobs(self):
        workflow = (pkg.ROOT/".github/workflows/linux.yml").read_text(encoding="utf-8")
        for arch, (suffix, _, _) in pkg.ARCHES.items():
            runner_suffix = "-arm" if arch == "aarch64" else ""
            for host in ("22.04", "26.04"):
                self.assertIn(f"runner: ubuntu-{host}{runner_suffix}, arch: {arch}, label: {suffix}", workflow)
        self.assertIn(f"org.freedesktop.Platform//{pkg.RUNTIME}", workflow)
        checks = (pkg.ROOT/".github/workflows/desktop.yml").read_text(encoding="utf-8")
        for host in ("22.04", "24.04", "26.04"):
            self.assertIn(f"ubuntu-{host}-arm", checks)
        self.assertIn(pkg.RAYLIB, checks)

    def test_ldd_audit(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            lib_dir = work/"stage/usr/lib/crownsoid"
            lib_dir.mkdir(parents=True)
            sibling = lib_dir.resolve()/"libswresample.so.5"
            good = f"\tlibswresample.so.5 => {sibling} (0x0)\n\tlibc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x0)\n"
            pkg.check_ldd(good, lib_dir, work)
            bad_local = f"\tlibfoo.so.1 => {work.resolve()}/local/lib/libfoo.so.1 (0x0)\n"
            with self.assertRaises(ValueError):
                pkg.check_ldd(bad_local, lib_dir, work)
            bad_missing = "\tlibbar.so.1 => not found\n"
            with self.assertRaises(ValueError):
                pkg.check_ldd(bad_missing, lib_dir, work)
