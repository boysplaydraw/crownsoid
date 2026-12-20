"""Native x86_64 and AArch64 Linux packages. Run on the target architecture."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import struct
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
OUT = ROOT / "target/linux"
APP = "dev.crownsoid.Crownsoid"
RAYLIB = "c1ab645ca298a2801097931d1079b10ff7eb9df8"  # upstream 5.5
VERSION = re.search(r'^version = "([0-9.]+)"', (ROOT/"Cargo.toml").read_text(), re.M)[1]
# User-facing suffix, Debian architecture, ELF machine.
ARCHES = {"x86_64": ("x64", "amd64", 62), "aarch64": ("arm64", "arm64", 183)}
RUNTIME = "25.08"


def run(*args, cwd=ROOT, env=None, capture=False):
    return subprocess.run([str(a) for a in args], cwd=cwd, check=True, env=env,
                          text=True, stdout=subprocess.PIPE if capture else None).stdout


def check_elf(file, arch):
    with file.open("rb") as f:
        header = f.read(20)
    if (header[:6] != b"\x7fELF\x02\x01" or len(header) != 20
            or struct.unpack_from("<H", header, 18)[0] != ARCHES[arch][2]):
        raise ValueError(f"{file} is not a Linux {arch} ELF64 file")


def check_glibc(version_info):
    versions = [(int(x), int(y)) for x, y in re.findall(r"GLIBC_(\d+)\.(\d+)", version_info)]
    if not versions or max(versions) > (2, 35):
        raise ValueError("Build native packages on Ubuntu 22.04 with glibc 2.35")


def copy(src, dst, executable=False):
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dst)
    dst.chmod(0o755 if executable else 0o644)


def install_files(prefix, binary, lib):
    copy(binary, prefix/"bin/crownsoid", True)
    copy(lib, prefix/"lib/crownsoid"/lib.name, True)
    for ext, folder in [("desktop", "applications"), ("svg", "icons/hicolor/scalable/apps"),
                        ("metainfo.xml", "metainfo")]:
        name = f"{APP}.{ext}"
        copy(HERE/name, prefix/"share"/folder/name)
    licenses = prefix/"share/licenses/crownsoid"
    for name in ["LICENSE", "OPENSTROID-LICENSE.txt", "assets/OFL.txt",
                 "assets/qrcodegen-LICENSE", "assets/raylib-LICENSE", "vendor/json-0.12.4/LICENSE-MIT"]:
        if name == "OPENSTROID-LICENSE.txt" and not (ROOT/name).is_file():
            continue
        copy(ROOT/name, licenses/Path(name).name)


def build(work, arch):
    source, build_dir, deps = work/"raylib", work/"cmake", work/"local"
    run("git", "clone", "-q", "--depth=1", "--branch=5.5",
        "https://github.com/raysan5/raylib.git", source)
    if run("git", "rev-parse", "HEAD", cwd=source, capture=True).strip() != RAYLIB:
        raise ValueError("Unexpected raylib revision")
    run("cmake", "-S", source, "-B", build_dir, "-DCMAKE_BUILD_TYPE=Release",
        "-DBUILD_SHARED_LIBS=ON", "-DBUILD_EXAMPLES=OFF", "-DGLFW_BUILD_X11=ON",
        "-DGLFW_BUILD_WAYLAND=ON", "-DCMAKE_POLICY_VERSION_MINIMUM=3.5",
        "-DCMAKE_INSTALL_LIBDIR=lib", f"-DCMAKE_INSTALL_PREFIX={deps}")
    run("cmake", "--build", build_dir, "--parallel", "3")
    run("cmake", "--install", build_dir)
    env = dict(os.environ, CARGO_TARGET_DIR=str(work/"cargo"),
               CARGO_ENCODED_RUSTFLAGS=f"-Lnative={deps}/lib", LD_LIBRARY_PATH=str(deps/"lib"))
    run("cargo", "test", "--frozen", env=env)
    run("cargo", "build", "--release", "--frozen", env=env)
    binary = work/"cargo/release/crownsoid"
    soname = run("patchelf", "--print-soname", deps/"lib/libraylib.so", capture=True).strip()
    if not re.fullmatch(r"libraylib\.so\.[0-9.]+", soname):
        raise ValueError(f"Unexpected soname {soname}")
    library = deps/"lib"/soname
    for artifact in (binary, library):
        check_elf(artifact, arch)
        check_glibc(run("readelf", "--version-info", artifact, capture=True))
    run("patchelf", "--set-rpath", "$ORIGIN/../lib/crownsoid", binary)
    prefix = work/"stage/usr"
    install_files(prefix, binary, library)
    run("desktop-file-validate", prefix/f"share/applications/{APP}.desktop")
    smoke(prefix/"bin/crownsoid", work/"window")
    return prefix


def smoke(executable, directory):
    directory.mkdir()
    env = dict(os.environ, LIBGL_ALWAYS_SOFTWARE="1", XDG_CONFIG_HOME=str(directory))
    for name in ("LD_LIBRARY_PATH", "WAYLAND_DISPLAY", "APPDIR"):
        env.pop(name, None)
    run("timeout", "90", "xvfb-run", "-a", executable, "--snapshot", "4", cwd=directory, env=env)
    if (directory/"preview.png").read_bytes()[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("No snapshot from the packaged application")


def github_asset(work, project, name):
    base = f"https://api.github.com/repos/AppImage/{project}/releases/tags/continuous"
    opts = ["curl", "-q", "--proto", "=https", "-fsSL", "--retry", "3", "--max-time", "180"]
    release = json.loads(run(*opts, base, capture=True))
    asset = next(a for a in release["assets"] if a["name"] == name)
    file = work/name
    run(*opts, "-o", file, asset["browser_download_url"])
    if asset.get("digest") != "sha256:" + hashlib.sha256(file.read_bytes()).hexdigest():
        raise ValueError(f"Release checksum mismatch for {name}")
    return file


def appimage(work, prefix, arch, dest):
    appdir = work/"Crownsoid.AppDir"
    shutil.copytree(prefix, appdir/"usr")
    copy(HERE/"AppRun", appdir/"AppRun", True)
    for ext in ("desktop", "svg"):
        copy(HERE/f"{APP}.{ext}", appdir/f"{APP}.{ext}")
    tool = github_asset(work, "appimagetool", f"appimagetool-{arch}.AppImage")
    runtime = github_asset(work, "type2-runtime", f"runtime-{arch}")
    check_elf(tool, arch)
    check_elf(runtime, arch)
    tool.chmod(0o755)
    run(tool, "--appimage-extract", cwd=work, capture=True)
    run(work/"squashfs-root/AppRun", "--runtime-file", runtime, appdir, dest,
        cwd=work, env=dict(os.environ, ARCH=arch))
    check_elf(dest, arch)
    dest.chmod(0o755)
    extract = work/"test-image"
    extract.mkdir()
    run(dest, "--appimage-extract", cwd=extract, capture=True)
    smoke(extract/"squashfs-root/AppRun", work/"image-window")


def deb(work, prefix, arch, dest):
    root = work/"deb"
    shutil.copytree(prefix, root/"usr")
    (root/"DEBIAN").mkdir()
    (root/"DEBIAN/control").write_text(
        f"Package: crownsoid\nVersion: {VERSION}\nArchitecture: {ARCHES[arch][1]}\n"
        "Maintainer: Crownsoid contributors\nSection: games\nPriority: optional\n"
        "Depends: libc6 (>= 2.35), curl, libgl1, libx11-6, libxrandr2, libxi6, libxcursor1, libxinerama1, libxkbcommon0, libwayland-client0\n"
        "Recommends: libsecret-tools\nDescription: Native Boosteroid library client\n")
    run("dpkg-deb", "--root-owner-group", "--build", root, dest)
    if run("dpkg-deb", "-f", dest, "Architecture", capture=True).strip() != ARCHES[arch][1]:
        raise ValueError("Debian architecture mismatch")


def rpm(work, prefix, arch, dest):
    top = work/"rpm"
    for folder in ("SOURCES", "SPECS", "RPMS", "SRPMS", "BUILD", "BUILDROOT"):
        (top/folder).mkdir(parents=True)
    shutil.copytree(prefix, top/"SOURCES/usr")
    spec = top/"SPECS/crownsoid.spec"
    spec.write_text("""%global debug_package %{nil}
Name: crownsoid
Version: """ + VERSION + """
Release: 1
Summary: Native Boosteroid library client
License: MIT AND Zlib AND OFL-1.1
Requires: curl
Requires: libGL.so.1()(64bit)
Requires: libX11.so.6()(64bit)
Requires: libxkbcommon.so.0()(64bit)
Requires: libwayland-client.so.0()(64bit)
%description
Browse the Boosteroid catalogue and manage your account.
%install
mkdir -p "%{buildroot}"
cp -a "%{_sourcedir}/usr" "%{buildroot}/"
%files
/usr/bin/crownsoid
/usr/lib/crownsoid
/usr/share/applications/*.desktop
/usr/share/icons/hicolor/scalable/apps/*.svg
/usr/share/metainfo/*.xml
/usr/share/licenses/crownsoid
""")
    run("rpmbuild", "--define", f"_topdir {top}", "--target", arch, "-bb", spec)
    artifact, = (top/"RPMS"/arch).glob("crownsoid-*.rpm")
    if run("rpm", "-qp", "--qf", "%{ARCH}", artifact, capture=True).strip() != arch:
        raise ValueError("RPM architecture mismatch")
    copy(artifact, dest)


def save_flatpak_inputs(prefix, folder):
    # The later Flatpak job reuses the binaries compiled against glibc 2.35.
    copy(prefix/"bin/crownsoid", folder/"crownsoid", True)
    library, = (prefix/"lib/crownsoid").glob("libraylib.so.*")
    copy(library, folder/library.name, True)
    for tool, package in (("curl", "curl"), ("secret-tool", "libsecret-tools")):
        copy(Path("/usr/bin")/tool, folder/tool, True)
        copy(Path("/usr/share/doc")/package/"copyright", folder/(tool+".copyright"))


def flatpak(work, folder, arch, dest):
    binary = folder/"crownsoid"
    library, = folder.glob("libraylib.so.*")
    for file in binary, library:
        check_elf(file, arch)
        check_glibc(run("readelf", "--version-info", file, capture=True))
    if run("flatpak", "--default-arch", capture=True).strip() != arch:
        raise ValueError("Flatpak host architecture mismatch")
    target, repo = work/"flatpak", work/"repo"
    run("flatpak", "build-init", f"--arch={arch}", target, APP,
        "org.freedesktop.Sdk", "org.freedesktop.Platform", RUNTIME)
    prefix = target/"files"
    install_files(prefix, binary, library)
    for tool in ("curl", "secret-tool"):
        available = run("flatpak", "build", "--runtime", target, "sh", "-c",
                        f"if test -x /usr/bin/{tool}; then echo yes; fi", capture=True)
        if available.strip() != "yes":
            check_elf(folder/tool, arch)
            copy(folder/tool, prefix/"bin"/tool, True)
            copy(folder/(tool+".copyright"), prefix/"share/licenses/crownsoid"/(tool+".copyright"))
    run("flatpak", "build", "--runtime", target, "sh", "-ec",
        "curl -q --version && command -v secret-tool && "
        "libs=$(LD_TRACE_LOADED_OBJECTS=1 secret-tool) && "
        "case \"$libs\" in *'not found'*|'') exit 1;; esac")
    run("flatpak", "build-finish", "--command=crownsoid", "--share=network", "--share=ipc",
        "--socket=x11", "--socket=wayland", "--socket=pulseaudio", "--device=dri",
        "--device=input", target)
    run("flatpak", "build-export", f"--arch={arch}", repo, target, "stable")
    run("flatpak", "build-bundle", f"--arch={arch}",
        "--runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo",
        repo, dest, APP, "stable")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["native", "flatpak", "all"], default="all", nargs="?")
    parser.add_argument("--arch", choices=ARCHES, default=platform.machine())
    args = parser.parse_args()
    arch = args.arch
    if platform.system() != "Linux" or arch not in ARCHES or arch != platform.machine():
        parser.error("Native Linux x86_64 or aarch64 required. Run on the target architecture.")
    label = ARCHES[arch][0]
    folder = OUT/f"input-{label}"
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="crownsoid-") as temp:
        work = Path(temp)
        if args.mode != "flatpak":
            prefix = build(work, arch)
            save_flatpak_inputs(prefix, folder)
            for pack, ext in [(appimage, "AppImage"), (deb, "deb"), (rpm, "rpm")]:
                pack(work, prefix, arch, OUT/f"Crownsoid-{label}.{ext}")
        if args.mode != "native":
            flatpak(work, folder, arch, OUT/f"Crownsoid-{label}.flatpak")


if __name__ == "__main__":
    main()
