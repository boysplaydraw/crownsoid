"""Fetch the pinned Windows x64 GNU raylib archive for Cargo."""
import hashlib
import io
from pathlib import Path
from urllib.request import urlopen
from zipfile import ZipFile

url = "https://github.com/raysan5/raylib/releases/download/5.5/raylib-5.5_win64_mingw-w64.zip"
with urlopen(url, timeout=60) as response, ZipFile(io.BytesIO(response.read())) as archive:
    data = archive.read(next(p for p in archive.namelist() if p.endswith("/libraylib.a")))
if hashlib.sha256(data).hexdigest() != "434e2475f3b74ca625e49eada239b3a5dca79f5c468d2ff82820ffa0791ceff9":
    raise ValueError("Unexpected raylib archive")
Path(".tools").mkdir(exist_ok=True)
Path(".tools/libraylib.a").write_bytes(data)
