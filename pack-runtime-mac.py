#!/usr/bin/env python3
"""Stage Apple Silicon libraries for Omni Book without using a host Python install.

Builder: macOS on Apple Silicon, Python 3.9+, uv, Apple command-line tools.
Reader: macOS 13+ arm64. Ships a private executable, not a development SDK.

python3 pack-runtime-mac.py --cache /tmp/omni-mac/cache /tmp/omni-mac/runtime
Add --offline when rebuilding from the same cache, with a new output directory.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
import tempfile
import zipfile


# Checksums from astral-sh/uv's download-metadata.json (darwin-aarch64),
# python-build-standalone tag 20261215 and the corresponding PyPI releases.
PYTHON = "cpython-3.14.11+20261215-aarch64-apple-darwin-install_only_stripped.tar.gz"
SOURCE = "python-build-standalone-20261215.tar.gz"
PYPI = "https://files.pythonhosted.org/packages/"
ARTIFACTS = {
    PYTHON: (
        "https://github.com/astral-sh/python-build-standalone/releases/download/20261215/"
        + PYTHON.replace("+", "%2B"),
        "31560ea435133f1f81691492e56a84471e618ce242a835eb87e24c79c57c993c",
    ),
    SOURCE: (
        "https://codeload.github.com/astral-sh/python-build-standalone/tar.gz/e71e6429170678ded6b7c5033cb9a71254df6260",
        "aac4c770bdc0cb225ef78ad2766f6b56e0a727288c90be93c483dd646bce6fd3",
    ),
    "pillow-13.0.0-cp314-cp314-macosx_11_0_arm64.whl": (
        PYPI + "b5/f4/0bf6f1ac9ba7ee2ffe9914aeb410a1035a0c1a3c42f122388d7fc950bc4b/",
        "d9b0a2bee3f3e03e9f29057aedb807dbf1e1d96ee1b9d0f422d9db6c8583271d",
    ),
    "pypdfium2-5.16.1-py3-none-macosx_13_0_arm64.whl": (
        PYPI + "e1/5c/ae116b98fd9368374dd43ee57257ac6c27f722ecea6ca10287642b60bec0/",
        "246cf71341f33834457aa06832d7814764848cbc8ebd3ca846931cb7c00215e9",
    ),
    "rarfile-4.5-py3-none-any.whl": (
        PYPI + "f5/36/ffd87452bf72310dfd1185ade33e5b8be374ab370d19573a8197ca25c95b/",
        "c74341f4b9a3a3ebb35ef396d59daf059eb028f34995a7162950a41d97b84de9",
    ),
}


def fetch(cache, offline):
    for name, (url, digest) in ARTIFACTS.items():
        path = cache / name
        if not path.is_file():
            if offline:
                raise FileNotFoundError(f"В кэше нет {name}")
            if url.endswith("/"):
                url += name
            with tempfile.TemporaryDirectory(dir=cache) as tmp:
                part = Path(tmp) / name
                subprocess.run([
                    "/usr/bin/curl", "-q", "--proto", "=https", "--proto-redir", "=https",
                    "-fsSL", "--max-time", "120", "--retry", "2", "-o", part, url,
                ], check=True)
                if hashlib.sha256(part.read_bytes()).hexdigest() != digest:
                    raise ValueError(f"Не совпала сумма SHA-256 {name}")
                part.rename(path)
        if path.is_symlink() or hashlib.sha256(path.read_bytes()).hexdigest() != digest:
            raise ValueError(f"Не совпала сумма SHA-256 {name}")


def interpreter(uv, work, cache, env):
    entry = {
        "name": "cpython", "arch": {"family": "aarch64", "variant": None},
        "os": "darwin", "libc": "none", "major": 3, "minor": 14, "patch": 11,
        "prerelease": "", "variant": None, "build": "20261215",
        "url": (cache / PYTHON).as_uri(), "sha256": ARTIFACTS[PYTHON][1],
    }
    meta = work / "python.json"
    meta.write_text(json.dumps({"cpython-3.14.11-darwin-aarch64-none": entry}))
    dest = work / "managed"
    subprocess.run([
        uv, "python", "install", "--no-bin", "--offline", "--no-config",
        "--install-dir", dest, "--python-downloads-json-url", meta.as_uri(), "3.14.11",
    ], check=True, env=env, cwd=work)
    fresh, = [p for p in dest.glob("cpython-3.14.11-*") if not p.is_symlink()]
    return fresh


def assemble(fresh, root, cache):
    # This build has a self-contained statically linked python executable.
    # Do not ship host-specific pip scripts, C headers, Tcl, Tk or absolute links.
    (root / "bin").mkdir(parents=True)
    shutil.copy(fresh / "bin/python3.14", root / "bin/python3")
    stdlib = root / "lib/python3.14"
    shutil.copytree(
        fresh / "lib/python3.14", stdlib, copy_function=shutil.copy,
        ignore=shutil.ignore_patterns(
            "site-packages", "__pycache__", "*.pyc", "ensurepip", "idlelib", "tkinter",
            "_tkinter.*", "turtle.py", "turtledemo", "config-3.14-darwin",
            "build-details.json", "_sysconfig_vars_*.json",
        ),
    )
    # uv adjusts these paths to its private temporary installation. Translate
    # them to the interpreter's actual location after the app has been moved.
    config = stdlib / "_sysconfigdata__darwin_darwin.py"
    source = config.read_text().replace(str(fresh), "@OMNI_RUNTIME@")
    config.write_text(source + """
import sys as _sys
build_time_vars = {
    k: v.replace('@OMNI_RUNTIME@', _sys.base_prefix) if isinstance(v, str) else v
    for k, v in build_time_vars.items()
}
""")
    site = stdlib / "site-packages"
    for wheel in ARTIFACTS:
        if not wheel.endswith(".whl"):
            continue
        with zipfile.ZipFile(cache / wheel) as pkg:
            for info in pkg.infolist():
                if info.is_dir():
                    continue
                dest = site / info.filename
                if not dest.resolve().is_relative_to(site) or dest.exists():
                    raise ValueError(info.filename)
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(pkg.read(info))
                if dest.suffix in (".dylib", ".so"):
                    dest.chmod(0o755)
    # Preserve wheel metadata/licenses (including the PDFium licenses), the
    # CPython license and upstream's notices for statically linked libraries.
    notices = root / "licenses"
    notices.mkdir()
    with tarfile.open(cache / SOURCE) as src:
        for member in src:
            path = Path(member.name)
            if member.isfile() and len(path.parts) == 2 and path.name in ("LICENSE", "python-licenses.rst"):
                (notices / path.name).write_bytes(src.extractfile(member).read())
    for name in ("LICENSE", "python-licenses.rst"):
        if not (notices / name).is_file():
            raise ValueError(f"Нет лицензии {name}")
    (notices / "sources.txt").write_text(
        "CPython: lib/python3.14/LICENSE.txt\n"
        "Pillow, pypdfium2, PDFium, rarfile: lib/python3.14/site-packages/*.dist-info/licenses\n"
        "CPython sysconfig paths adjusted at runtime. Development files, Tk and pip omitted.\n\n"
        + "\n".join(f"{digest}  {url + name if url.endswith('/') else url}"
                    for name, (url, digest) in ARTIFACTS.items())
    )


def check_native(root):
    binaries = [root / "bin/python3"]
    for file in root.rglob("*"):
        if file.is_symlink():
            raise ValueError(file)
        if file.suffix in (".dylib", ".so"):
            binaries.append(file)
    arches = subprocess.check_output(["/usr/bin/file", "-b", *binaries], text=True)
    if arches.count("arm64") != len(binaries):
        raise ValueError("Неверная архитектура Apple Silicon")
    # otool reports a dylib's own install name first. Only the subsequent
    # lines are actual dependencies to resolve with dyld.
    result = subprocess.check_output(["/usr/bin/otool", "-L", *binaries], text=True)
    for line in result.splitlines():
        if line.endswith(":"):
            current = Path(line[:-1])
            skip = current.suffix == ".dylib"
        elif line.startswith("\t"):
            if skip:
                skip = False
                continue
            name = line.strip().split(" (compatibility", 1)[0]
            if name.startswith(("/usr/lib/", "/System/Library/")):
                continue
            if name.startswith("@loader_path/"):
                dep = (current.parent / name[len("@loader_path/"):]).resolve()
                if dep.is_relative_to(root) and dep.is_file():
                    continue
            raise ValueError(f"Внешняя зависимость {current.name} · {name}")
    signed = 0
    for file in binaries:
        check = ["/usr/bin/codesign", "--verify", "--strict", file]
        if subprocess.run(check, stderr=subprocess.PIPE).returncode:
            subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-",
                            "--timestamp=none", file], check=True)
            subprocess.run(check, check=True)
            signed += 1
    print(f"Проверено Mach-O arm64 {len(binaries)}, подписано заново {signed}")


SMOKE = r"""
import io, os, sys, sysconfig, zipfile, sqlite3, ssl
from pathlib import Path
from PIL import Image, ImageFont
import pypdfium2 as pdf
import rarfile
root = Path(sys.argv[1])
assert sys.version_info[:3] == (3, 14, 11)
assert Path(sys.prefix) == root and Path(sysconfig.get_config_var('prefix')) == root
assert all(Path(p).resolve().is_relative_to(root) for p in sys.path)
assert all(Path(m.__file__).is_relative_to(root) for m in (Image, pdf, rarfile))
ImageFont.load_default(size=20)
for fmt in ('PNG', 'JPEG', 'WEBP'):
    file = io.BytesIO()
    Image.new("RGB", (37, 19), (100, 110, 30)).save(file, format=fmt)
    with Image.open(io.BytesIO(file.getvalue())) as im:
        im.load()
        assert im.size == (37, 19)
buf = io.BytesIO()
with pdf.PdfDocument.new() as doc:
    doc.new_page(37, 19)
    doc.save(buf)
with pdf.PdfDocument(buf.getvalue()) as doc:
    assert doc[0].render().to_pil().size == (37, 19)
rarfile.BSDTAR_TOOL = '/usr/bin/tar'
rarfile.tool_setup(unrar=False, unar=False, sevenzip=False, sevenzip2=False)
print(sys.version.split()[0], '· PNG JPEG WebP PDF rarfile OK')
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--offline", action="store_true")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    uv = shutil.which("uv")
    if platform.system() != "Darwin" or platform.machine() != "arm64" or not uv:
        parser.error("Нужны macOS arm64 и uv")
    if args.output.exists() or args.output.is_symlink():
        parser.error("Укажите новый каталог для готового комплекта")
    cache, output = args.cache.resolve(), args.output.resolve()
    cache.mkdir(parents=True, exist_ok=True)
    fetch(cache, args.offline)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        work = Path(tmp)
        home = work / "home"
        home.mkdir()
        env = dict(HOME=str(home), TMPDIR=tmp, UV_CACHE_DIR=str(home / "cache"),
                   PATH="/usr/bin:/bin", LC_CTYPE="UTF-8")
        fresh = interpreter(uv, work, cache, env)
        stage = work / "runtime"
        assemble(fresh, stage, cache)
        moved = work / "Тест переноса Omni Book"
        stage.rename(moved)
        check_native(moved)
        subprocess.run([moved / "bin/python3", "-I", "-B", "-c", SMOKE, moved],
                       check=True, cwd=home, env=env, timeout=30)
        moved.rename(output)
    print(output)


if __name__ == "__main__":
    main()
