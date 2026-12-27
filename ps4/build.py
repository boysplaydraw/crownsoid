"""Build standalone Crownsoid PS4 homebrew (no PC required) with Rust 1.85, Zig 0.13,
mbedTLS 3.6.3, OpenH264 2.6.0, libopus 1.5.2, and OpenOrbis 0.5.4."""
import os, sys, subprocess, shutil, urllib.request, hashlib, tarfile, zipfile
from pathlib import Path
import concurrent.futures

src = Path(__file__).resolve().parent
root = src.parent
cache = root / '.tools/ps4'
cache.mkdir(parents=True, exist_ok=True)
target = root / 'target/ps4'
target.mkdir(parents=True, exist_ok=True)
windows = os.name == 'nt'
exe = '.exe' if windows else ''
oo = Path(os.getenv('OO_PS4_TOOLCHAIN', cache / 'OpenOrbis/PS4Toolchain'))
zig = Path(os.getenv('ZIG', cache / 'zig-windows-x86_64-0.13.0/zig.exe')) if windows else 'zig'
rust = root / '.tools/bin/rustc.exe' if (root / '.tools/bin/rustc.exe').is_file() else 'rustc'
os.environ['ZIG_GLOBAL_CACHE_DIR'] = str(cache / 'zigcache')
os.environ['DOTNET_ROLL_FORWARD'] = 'Major'
os.environ['OO_PS4_TOOLCHAIN'] = str(oo)

crates = {
    'itoa': ('1.0.14', 'd75a2a4b1b190afb6f5425f10f6a8f959d2ea0b9c2b1d79553551850539e4674'),
    'ryu': ('1.0.20', '28d3b2b1366ec60994f1fd18c3c594f05c5dd4bc44d8bb0c1c632c8d6829481f'),
    'memchr': ('2.7.4', '78ca9ab1a0babb1e7d5695e3530886289c18cf2f87ec19a575a0abdce112e3a3'),
    'serde': ('1.0.219', '5f0e2c6ed6606019b4e29e69dbaba95b11854410e5347d525002456dbbb786b6'),
    'serde_json': ('1.0.140', '20068b6e96dc6c9bd23e01df8827e6c7e1f2fddd43c21810382803c136b99373'),
}

MBEDTLS_VER = '3.6.3'
MBEDTLS_URL = f'https://github.com/Mbed-TLS/mbedtls/releases/download/mbedtls-{MBEDTLS_VER}/mbedtls-{MBEDTLS_VER}.tar.bz2'
MBEDTLS_SHA = '64cd73842cdc05e101172f7b437c65e7312e476206e1dbfd644433d11bc56327'

OPUS_VER = '1.5.2'
OPUS_URL = f'https://github.com/xiph/opus/releases/download/v{OPUS_VER}/opus-{OPUS_VER}.tar.gz'
OPUS_SHA = '65c1d2f78b9f2fb20082c38cbe47c951ad5839345876e46941612ee87f9a7ce1'

OPENH264_VER = '2.6.0'
OPENH264_URL = f'https://github.com/cisco/openh264/archive/refs/tags/v{OPENH264_VER}.tar.gz'
OPENH264_SHA = '558544ad358283a7ab2930d69a9ceddf913f4a51ee9bf1bfb9e377322af81a69'

CACERT_URL = 'https://curl.se/ca/cacert-2025-12-02.pem'
CACERT_SHA = 'f1407d974c5ed87d544bd931a278232e13925177e239fca370619aba63c757b4'


def run(*args, cwd=root):
    subprocess.run([str(a) for a in args], cwd=cwd, check=True)


def fetch(url, name, digest):
    f = cache / name
    if not f.exists() or hashlib.sha256(f.read_bytes()).hexdigest() != digest:
        print('Downloading', name, flush=True)
        req = urllib.request.Request(url, headers={'User-Agent': 'Crownsoid-Build/0.2'})
        with urllib.request.urlopen(req, timeout=180) as data, f.open('wb') as out:
            shutil.copyfileobj(data, out)
    got = hashlib.sha256(f.read_bytes()).hexdigest()
    if got != digest:
        raise ValueError(f'{name} checksum failed: expected {digest}, got {got}')
    return f


def setup():
    if not (oo / 'lib/crt1.o').is_file():
        sdk = fetch(
            'https://github.com/OpenOrbis/OpenOrbis-PS4-Toolchain/releases/download/v0.5.4/toolchain-llvm-18.tar.gz',
            'oo.tar.gz', '3c7cd5bb593ca74fa1c13fd59f3938dc0fc07985167f7275063019e63abe4526')
        with tarfile.open(sdk) as tar:
            for member in tar:
                if member.isfile():
                    tar.extract(member, cache, filter='data')
    if windows and not (zig.parent / 'lib/compiler_rt/cmpsf2.zig').is_file():
        if (cache / 'zig.zip').is_file():
            print('Extracting full Zig runtime...', flush=True)
            with zipfile.ZipFile(cache / 'zig.zip') as data:
                data.extractall(cache)
    if not (cache / 'lib/rustlib/x86_64-unknown-freebsd/lib').exists():
        std = fetch('https://static.rust-lang.org/dist/2025-02-20/rust-std-1.85.0-x86_64-unknown-freebsd.tar.xz',
                    'std.tar.xz', 'f2718b6b864189dc6288a6dc1ada37c7dd08db43635971c5a8051cd05108f659')
        with tarfile.open(std) as tar:
            for m in tar:
                if m.isfile() and '/lib/rustlib/' in m.name:
                    m.name = 'lib/rustlib/' + m.name.split('/lib/rustlib/')[1]
                    tar.extract(m, cache, filter='data')

    mbed_dir = cache / f'mbedtls-{MBEDTLS_VER}'
    if not (mbed_dir / 'include/mbedtls/ssl.h').is_file():
        arc = fetch(MBEDTLS_URL, f'mbedtls-{MBEDTLS_VER}.tar.bz2', MBEDTLS_SHA)
        print('Extracting', arc.name, flush=True)
        with tarfile.open(arc) as tar:
            tar.extractall(cache, filter='data')

    opus_dir = cache / f'opus-{OPUS_VER}'
    if not (opus_dir / 'include/opus.h').is_file():
        arc = fetch(OPUS_URL, f'opus-{OPUS_VER}.tar.gz', OPUS_SHA)
        print('Extracting', arc.name, flush=True)
        with tarfile.open(arc) as tar:
            tar.extractall(cache, filter='data')

    h264_dir = cache / f'openh264-{OPENH264_VER}'
    if not (h264_dir / 'codec/api/wels/codec_api.h').is_file():
        arc = fetch(OPENH264_URL, f'openh264-{OPENH264_VER}.tar.gz', OPENH264_SHA)
        print('Extracting', arc.name, flush=True)
        with tarfile.open(arc) as tar:
            tar.extractall(cache, filter='data')

    ca_pem = fetch(CACERT_URL, 'cacert-2025-12-02.pem', CACERT_SHA)
    dst_ca = target / 'cacert.pem'
    if not dst_ca.exists() or dst_ca.read_bytes() != ca_pem.read_bytes():
        shutil.copyfile(ca_pem, dst_ca)

    return mbed_dir, opus_dir, h264_dir


def compile_many(jobs):
    def worker(item):
        cmd, obj = item
        if not obj.is_file():
            run(*cmd)
        return obj

    with concurrent.futures.ThreadPoolExecutor(max_workers=min(8, os.cpu_count() or 4)) as pool:
        return list(pool.map(worker, jobs))


def archive_lib(objs, out_lib):
    if out_lib.is_file():
        out_lib.unlink()
    # Chunk to stay well under Windows command line length limits.
    chunk_size = 64
    for i in range(0, len(objs), chunk_size):
        chunk = objs[i:i + chunk_size]
        run(zig, 'ar', 'rcs', out_lib, *chunk)


def common_c_flags(host):
    if host:
        return ['-target', 'x86_64-windows-gnu', '-O2', '-DNDEBUG', '-w']
    return [
        '-target', 'x86_64-freebsd', '-nostdlib', '-fshort-wchar', '-isystem', str(oo / 'include'),
        '-fPIC', '-mno-red-zone', '-O2', '-DNDEBUG', '-w',
    ]


def common_cpp_flags(host):
    if host:
        return ['-target', 'x86_64-windows-gnu', '-O2', '-DNDEBUG', '-std=c++11', '-fno-exceptions', '-fno-rtti', '-w']
    return [
        '-target', 'x86_64-freebsd', '-nostdlib', '-fshort-wchar', '-isystem', str(oo / 'include/c++/v1'),
        '-isystem', str(oo / 'include'), '-fPIC', '-mno-red-zone', '-O2', '-DNDEBUG',
        '-std=c++11', '-fno-exceptions', '-fno-rtti', '-w',
    ]


def build_mbedtls(mbed_dir, host):
    tag = 'host' if host else 'console'
    obj_dir = target / f'mbedtls-{tag}'
    obj_dir.mkdir(exist_ok=True)
    lib_out = target / f'libmbedtls-{tag}.a'
    incs = [
        '-I', str(mbed_dir / 'include'),
        '-I', str(mbed_dir / 'library'),
        '-I', str(src),
    ]
    cfg = [f'-DMBEDTLS_USER_CONFIG_FILE="mbedtls_ps4_config.h"']
    flags = common_c_flags(host) + incs + cfg
    c_files = sorted((mbed_dir / 'library').glob('*.c'))
    jobs = []
    objs = []
    for cf in c_files:
        obj = obj_dir / (cf.stem + '.o')
        objs.append(obj)
        jobs.append(([zig, 'cc', *flags, '-c', cf, '-o', obj], obj))
    if not lib_out.is_file():
        print(f'Building mbedTLS ({tag}, {len(c_files)} files)...', flush=True)
        compile_many(jobs)
        archive_lib(objs, lib_out)
    return lib_out


def build_opus(opus_dir, host):
    tag = 'host' if host else 'console'
    obj_dir = target / f'opus-{tag}'
    obj_dir.mkdir(exist_ok=True)
    lib_out = target / f'libopus-{tag}.a'
    incs = [
        '-I', str(opus_dir / 'include'),
        '-I', str(opus_dir / 'celt'),
        '-I', str(opus_dir / 'silk'),
        '-I', str(opus_dir / 'silk/float'),
        '-I', str(opus_dir / 'src'),
    ]
    defs = ['-DOPUS_BUILD', '-DUSE_ALLOCA', '-DFLOATING_POINT', '-DHAVE_LRINT', '-DHAVE_LRINTF']
    flags = common_c_flags(host) + incs + defs

    def keep(p):
        parts = set(p.relative_to(opus_dir).parts)
        bad_dirs = {'arm', 'x86', 'mips', 'tests', 'fixed', 'dnn', 'deep_plc', 'dred', 'osce'}
        if parts & bad_dirs:
            return False
        name = p.name
        if name.startswith(('test_', 'opus_demo', 'opus_compare', 'dump_', 'repacketizer_demo')):
            return False
        if name in ('analysis.c', 'mlp.c', 'mlp_data.c', 'opus_encoder.c', 'opus_multistream_encoder.c',
                    'opus_projection_encoder.c', 'opus_projection_decoder.c', 'mapping_matrix.c',
                    'cwrs.c' if False else ''):
            return False
        return True

    c_files = []
    for sub in ('src', 'celt', 'silk', 'silk/float'):
        for cf in sorted((opus_dir / sub).glob('*.c')):
            if keep(cf):
                c_files.append(cf)
    # Include src/opus.c, opus_decoder.c, repacketizer.c, opus_multistream.c, opus_multistream_decoder.c, extensions.c
    jobs = []
    objs = []
    for cf in c_files:
        rel = cf.relative_to(opus_dir)
        obj = obj_dir / (str(rel).replace(os.sep, '_').replace('/', '_') + '.o')
        objs.append(obj)
        jobs.append(([zig, 'cc', *flags, '-c', cf, '-o', obj], obj))
    if not lib_out.is_file():
        print(f'Building libopus ({tag}, {len(c_files)} files)...', flush=True)
        compile_many(jobs)
        archive_lib(objs, lib_out)
    return lib_out


def build_openh264(h264_dir, host):
    tag = 'host' if host else 'console'
    obj_dir = target / f'openh264-{tag}'
    obj_dir.mkdir(exist_ok=True)
    lib_out = target / f'libopenh264-{tag}.a'
    incs = [
        '-I', str(h264_dir / 'codec/api/wels'),
        '-I', str(h264_dir / 'codec/common/inc'),
        '-I', str(h264_dir / 'codec/decoder/core/inc'),
        '-I', str(h264_dir / 'codec/decoder/plus/inc'),
    ] + ([] if host else ['-I', str(src / 'ps4_compat')])
    defs = ['-DHAVE_STDINT_H'] if host else ['-DHAVE_STDINT_H', '-DUNIX64']
    flags = common_cpp_flags(host) + incs + defs

    cpp_files = []
    for sub in ('codec/common/src', 'codec/decoder/core/src', 'codec/decoder/plus/src'):
        for cf in sorted((h264_dir / sub).glob('*.cpp')):
            cpp_files.append(cf)
    jobs = []
    objs = []
    for cf in cpp_files:
        rel = cf.relative_to(h264_dir)
        obj = obj_dir / (str(rel).replace(os.sep, '_').replace('/', '_') + '.o')
        objs.append(obj)
        jobs.append(([zig, 'c++', *flags, '-c', cf, '-o', obj], obj))
    if not lib_out.is_file():
        print(f'Building OpenH264 decoder ({tag}, {len(cpp_files)} files)...', flush=True)
        compile_many(jobs)
        archive_lib(objs, lib_out)
    return lib_out


def build_wrappers(mbed_dir, opus_dir, h264_dir, host):
    tag = 'host' if host else 'console'
    tls_o = target / f'tls-{tag}.o'
    codecs_o = target / f'codecs-{tag}.o'
    tls_flags = common_c_flags(host) + [
        '-I', str(mbed_dir / 'include'),
        '-I', str(src),
        '-DMBEDTLS_USER_CONFIG_FILE="mbedtls_ps4_config.h"',
    ]
    codecs_flags = common_cpp_flags(host) + [
        '-msse2',
        '-I', str(h264_dir / 'codec/api'),
        '-I', str(opus_dir / 'include'),
    ]
    run(zig, 'cc', *tls_flags, '-c', src / 'tls.c', '-o', tls_o)
    run(zig, 'c++', *codecs_flags, '-c', src / 'codecs.cpp', '-o', codecs_o)
    return tls_o, codecs_o


def getcrate(name):
    version, sha = crates[name]
    path = cache / (name + '-' + version)
    if not (path / 'src/lib.rs').is_file():
        archive = fetch(f'https://static.crates.io/crates/{name}/{name}-{version}.crate', name + '.crate', sha)
        with tarfile.open(archive) as tar:
            tar.extractall(cache, filter='data')
    return path


def rustlibs(host):
    out = target / ('host' if host else 'console')
    out.mkdir(exist_ok=True)
    base = [rust, '-Copt-level=2', '-Awarnings', '-L', f'dependency={out}']
    if not host:
        base += ['--sysroot', cache, '--target', 'x86_64-unknown-freebsd',
                 '-Cpanic=abort', '-Crelocation-model=pic', '-Cno-redzone=yes']
    elif rust != 'rustc':
        base += ['--sysroot', root / '.tools']
    with concurrent.futures.ThreadPoolExecutor(5) as pool:
        paths = dict(zip(crates, pool.map(getcrate, crates)))
    extern = []
    for name, path in paths.items():
        opts = ['--cfg', 'feature="alloc"'] if name in ('serde', 'serde_json', 'memchr') else []
        if name == 'serde_json':
            opts += ['--cfg', 'fast_arithmetic="64"'] + extern
        lib = out / f'lib{name}.rlib'
        if not lib.is_file():
            edition = '2021' if name in ('memchr', 'serde_json') else '2018'
            run(*base, '--crate-type=rlib', '--crate-name', name, '--edition', edition, *opts, path / 'src/lib.rs', '-o', lib)
        extern += ['--extern', f'{name}={lib}']
    qr = out / 'qr.rs'
    qrsrc = (root / 'vendor/qrcodegen-1.8.0/src/lib.rs').read_text(encoding='utf-8')
    qrsrc = qrsrc.replace(
        'use std::convert::TryFrom;',
        '#![no_std]\n#[macro_use] extern crate alloc;\nuse alloc::vec::Vec;\nuse core::convert::TryFrom;')
    qr.write_text(qrsrc.replace('std::', 'core::'), encoding='utf-8')
    run(*base, '--crate-type=rlib', '--crate-name', 'qrcodegen', '--edition', '2018', qr, '-o', out / 'libqrcodegen.rlib')
    return base + [
        '--edition', '2021',
        '--extern', f"serde_json={out / 'libserde_json.rlib'}",
        '--extern', f"qrcodegen={out / 'libqrcodegen.rlib'}",
    ]


def build():
    mbed_dir, opus_dir, h264_dir = setup()

    # Build host native libraries + wrappers and run all unit/E2E tests.
    host_mbed = build_mbedtls(mbed_dir, True)
    host_opus = build_opus(opus_dir, True)
    host_h264 = build_openh264(h264_dir, True)
    host_tls, host_codecs = build_wrappers(mbed_dir, opus_dir, h264_dir, True)
    shim_o = target / 'host_test_shim.o'
    run(zig, 'cc', '-target', 'x86_64-windows-gnu', '-O2', '-c', src / 'host_test_shim.c', '-o', shim_o)

    test_bin = target / ('tests' + exe)
    if windows:
        # Use zig c++ via a tiny filter wrapper so UTF-8 paths (Masaüstü) and OpenH264's libc++ link cleanly.
        filter_py = target / 'ziglink.py'
        filter_py.write_text(
            "import shlex, subprocess, sys\n"
            "raw = []\n"
            "for a in sys.argv[1:]:\n"
            "    if a.startswith('@'):\n"
            "        txt = open(a[1:], 'r', encoding='utf-8', errors='replace').read()\n"
            "        raw.extend(t.strip('\"') for t in txt.splitlines() if t.strip())\n"
            "    else:\n"
            "        raw.append(a)\n"
            "args = []\n"
            "skip_wl = ('--disable-auto-image-base', '--high-entropy-va', '--nxcompat', '--dynamicbase', '-O1', '--gc-sections', '--exclude-all-symbols', '-Bstatic', '-Bdynamic')\n"
            "skip_exact = {'-fno-use-linker-plugin', '-nodefaultlibs', '-nostartfiles', '-no-pie', '-Wl,-Bstatic', '-Wl,-Bdynamic', '-lgcc_eh', '-lgcc', '-l:libpthread.a', '-lmingwex', '-lmingw32', '-lmsvcrt'}\n"
            "for a in raw:\n"
            "    if a in skip_exact:\n"
            "        continue\n"
            "    if 'libcompiler_builtins' in a:\n"
            "        continue\n"
            "    if a.startswith('-Wl,'):\n"
            "        if any(s in a for s in skip_wl):\n"
            "            continue\n"
            "    if a.endswith(('rsbegin.o', 'rsend.o', 'crt2.o')):\n"
            "        continue\n"
            "    args.append(a)\n"
            f"cmd = [{str(zig)!r}, 'c++', '-target', 'x86_64-windows-gnu'] + args\n"
            "sys.exit(subprocess.run(cmd).returncode)\n",
            encoding='utf-8',
        )
        shim_cmd = target / 'zigcxx.cmd'
        shim_cmd.write_text(f'@echo off\r\nchcp 65001 >nul\r\n"{sys.executable}" "{filter_py}" %*\r\n', encoding='utf-8')
        run(*rustlibs(True), '--test', src / 'client.rs',
            '-Clinker=' + str(shim_cmd),
            '-Clink-arg=' + str(host_tls),
            '-Clink-arg=' + str(host_codecs),
            '-Clink-arg=' + str(shim_o),
            '-Clink-arg=' + str(host_mbed),
            '-Clink-arg=' + str(host_opus),
            '-Clink-arg=' + str(host_h264),
            '-Clink-arg=-lbcrypt',
            '-Clink-arg=-lws2_32',
            '-o', test_bin)
    else:
        run(*rustlibs(True), '--test', src / 'client.rs',
            '-Clink-arg=' + str(host_tls),
            '-Clink-arg=' + str(host_codecs),
            '-Clink-arg=' + str(shim_o),
            '-Clink-arg=' + str(host_mbed),
            '-Clink-arg=' + str(host_opus),
            '-Clink-arg=' + str(host_h264),
            '-Clink-arg=-lstdc++', '-Clink-arg=-lm', '-Clink-arg=-lpthread',
            '-o', test_bin)
    run(test_bin)

    # Build PS4 console native libraries + wrappers + Rust staticlib.
    ps4_mbed = build_mbedtls(mbed_dir, False)
    ps4_opus = build_opus(opus_dir, False)
    ps4_h264 = build_openh264(h264_dir, False)
    ps4_tls, ps4_codecs = build_wrappers(mbed_dir, opus_dir, h264_dir, False)

    run(*rustlibs(False), '--crate-type=staticlib', '-Ccodegen-units=1', '-Clto=fat',
        src / 'client.rs', '-o', target / 'client.a')
    run(zig, 'cc', '-target', 'x86_64-freebsd', '-nostdlib', '-fshort-wchar',
        '-isystem', oo / 'include', '-fPIC', '-mno-red-zone', '-O2', '-funwind-tables',
        '-c', src / 'platform.c', '-o', target / 'platform.o')
    run(zig, 'cc', '-target', 'x86_64-freebsd', '-nostdlib', '-fshort-wchar',
        '-isystem', oo / 'include', '-fPIC', '-mno-red-zone', '-O2',
        '-c', src / 'videodec_ps4.c', '-o', target / 'videodec_ps4.o')

    libs = (
        'c++ c++abi c kernel SceUserService SceVideoOut SceAudioOut ScePad '
        'SceKeyboard SceMouse SceVideodec2 SceGnmDriver '
        'SceSysmodule SceSystemService SceFreeType SDL2 SceNet SceHttp SceSsl SceRandom SceSaveData unwind'
    )
    run(zig, 'ld.lld', '-m', 'elf_x86_64', '-pie', '--script', oo / 'link.x',
        '--eh-frame-hdr', '--gc-sections',
        '-L', oo / 'lib',
        target / 'platform.o',
        target / 'videodec_ps4.o',
        target / 'client.a',
        ps4_tls,
        ps4_codecs,
        ps4_mbed,
        ps4_opus,
        ps4_h264,
        oo / 'lib/crt1.o',
        *['-l' + name for name in libs.split()],
        '-o', target / 'crownsoid.elf')


def package(output=root / 'PS4.pkg'):
    import tempfile
    title = 'CRWN00001'
    cid = f'IV0000-{title}_00-CROWNSOID0000001'
    tools = oo / 'bin' / ('windows' if windows else 'linux')
    pkg = tools / ('PkgTool.Core' + exe)
    template = oo / 'samples/SDL2'
    with tempfile.TemporaryDirectory(dir=target, prefix='image-') as tmp:
        work = Path(tmp)
        def call(program, *args): run(program, *args, cwd=work)
        def tool(*args): call(pkg, *args)
        files = [
            'eboot.bin', 'sce_sys/about/right.sprx', 'sce_sys/param.sfo', 'sce_sys/icon0.png',
            'sce_module/libc.prx', 'sce_module/libSceFios2.prx', 'assets/licenses.txt',
        ]
        for filename in files:
            path = work / filename
            path.parent.mkdir(parents=True, exist_ok=True)
            if filename.endswith(('.prx', '.sprx')):
                shutil.copyfile(template / filename, path)
        shutil.copyfile(src / 'icon0.png', work / 'sce_sys/icon0.png')
        notices = [
            root / 'LICENSE', root / 'assets/OFL.txt', root / 'assets/qrcodegen-LICENSE',
            oo / 'include/stb/LICENSE', oo / 'LICENSE',
            cache / f'mbedtls-{MBEDTLS_VER}/LICENSE',
            cache / f'opus-{OPUS_VER}/COPYING',
            cache / f'openh264-{OPENH264_VER}/LICENSE',
        ]
        for name, (version, _) in crates.items():
            notices.append(cache / (name + '-' + version) / ('LICENSE-BOOST' if name == 'ryu' else 'LICENSE-MIT'))
        with (work / 'assets/licenses.txt').open('w', encoding='utf-8') as out:
            out.write((oo / 'include/SDL2/SDL.h').read_text().split('*/')[0] + '*/\n')
            out.write('\nMozilla CA Certificate Bundle (curl.se/ca/cacert-2025-12-02.pem) - MPL-2.0\n')
            for f in notices:
                if f.is_file():
                    out.write('\n' + f.parent.name + ' ' + f.name + '\n' + f.read_text(encoding='utf-8', errors='replace') + '\n')
        call(tools / ('create-fself' + exe), '-in', target / 'crownsoid.elf', '-out', target / 'crownsoid.oelf',
             '--eboot', 'eboot.bin', '--paid', '0x3800000000000011')
        sfo = 'sce_sys/param.sfo'
        tool('sfo_new', sfo)
        for key, size, value in [
            ('APP_TYPE', 4, 1), ('APP_VER', 8, '01.28'), ('ATTRIBUTE', 4, 0),
            ('CATEGORY', 4, 'gd'), ('CONTENT_ID', 48, cid), ('DOWNLOAD_DATA_SIZE', 4, 0),
            ('SYSTEM_VER', 4, 0), ('TITLE', 128, 'Crownsoid'), ('TITLE_ID', 12, title), ('VERSION', 8, '01.28'),
        ]:
            tool('sfo_setentry', sfo, key, '--type', 'Integer' if isinstance(value, int) else 'Utf8',
                 '--maxsize', str(size), '--value', str(value))
        call(tools / ('create-gp4' + exe), '-out', 'pkg.gp4', '--content-id=' + cid, '--files', ' '.join(files))
        tool('pkg_build', 'pkg.gp4', '.')
        result = work / (cid + '.pkg')
        if not result.is_file():
            raise RuntimeError('PKG not produced')
        tool('pkg_validate', result.name)
        if result.read_bytes()[:4] != b'\x7fCNT':
            raise ValueError('Bad PKG header')
        shutil.copyfile(result, output)
        print(output.name, result.stat().st_size, 'SHA256', hashlib.sha256(result.read_bytes()).hexdigest())


if __name__ == '__main__':
    build()
    package()
