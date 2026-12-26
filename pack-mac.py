#!/usr/bin/env python3
"""Build a relocatable app, installer and archive from an arm64 executable and runtime."""
import argparse
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent


def run(*args):
    subprocess.run(args, check=True)


def icon(dest):
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / "Book.iconset"
        folder.mkdir()
        for size in (16, 32, 128, 256, 512):
            for factor in (1, 2):
                suffix = "@2x" if factor == 2 else ""
                out = folder / f"icon_{size}x{size}{suffix}.png"
                run("rsvg-convert", "-w", str(size * factor), "-o", out, HERE / "icon.svg")
        run("iconutil", "-c", "icns", folder, "-o", dest)


def licenses(dest):
    packages = json.loads(subprocess.check_output([
        "cargo", "metadata", "--offline", "--locked", "--format-version", "1",
        "--filter-platform", "aarch64-apple-darwin", "--manifest-path", HERE / "Cargo.toml",
    ]))["packages"]
    by_name = {p["name"]: p for p in packages}
    wry = Path(by_name["wry"]["manifest_path"]).parent
    mit = (wry / "LICENSE-MIT").read_text()
    mit = mit[mit.index("Permission is hereby granted"):]
    notices = []
    for package in sorted(packages, key=lambda p: p["name"]):
        notices.append("{name} {version} · {license}".format(**package))
        repo = package.get("repository")
        if repo:
            notices.append(repo)
        directory = Path(package["manifest_path"]).parent
        files = sorted(f for f in directory.iterdir() if f.is_file() and
                       f.name.lower().startswith(("license", "licence", "notice", "copying", "copyright")))
        if files:
            for path in files:
                notices += [path.name, path.read_text()]
        elif repo == "https://github.com/madsmtm/objc2":
            notices.append("MIT License\nCopyright (c) Mads Marquart and objc2 contributors\n\n" + mit)
        elif not package["source"] and package["license"] == "MIT":
            notices.append("MIT License\nCopyright (c) Omni contributors\n\n" + mit)
        else:
            raise ValueError(f"Нет лицензии {package['name']}")
    dest.write_text("\n\n".join(notices), encoding="utf-8")
    return by_name["omni-book-desktop"]["version"]


def package(exe, runtime, output):
    if not (runtime / "bin/python3").is_file():
        raise ValueError("Сначала соберите runtime")
    run("lipo", exe, "-verify_arch", "arm64")
    output.mkdir(parents=True, exist_ok=True)
    name = "Omni Book"
    folder = output / name
    app = folder / (name + ".app")
    contents = app / "Contents"
    resources = contents / "Resources"
    folder.mkdir()  # Never merge into a previous build.
    resources.mkdir(parents=True)
    binary = contents / "MacOS/omni-book-desktop"
    binary.parent.mkdir()
    shutil.copy(exe, binary)
    version = licenses(resources / "Licenses.txt")
    icon(resources / "Book.icns")
    run("ditto", runtime, resources / "runtime")
    extensions = "fb2 epub txt md markdown pdf zip cbz cbr mp3 m4a m4b ogg oga wav aac flac opus"
    metadata = dict(
        CFBundleDevelopmentRegion="ru", CFBundleName=name, CFBundleDisplayName=name,
        CFBundleExecutable=binary.name, CFBundleIdentifier="org.nrevis.omni-book.desktop",
        CFBundleIconFile="Book.icns", CFBundlePackageType="APPL",
        CFBundleShortVersionString=version, CFBundleVersion=version,
        LSMinimumSystemVersion="13.0", NSHighResolutionCapable=True,
        NSRemovableVolumesUsageDescription="Для чтения книг из выбранных папок на внешних носителях.",
        CFBundleDocumentTypes=[dict(CFBundleTypeName="Книги и аудиокниги",
            CFBundleTypeRole="Viewer", LSHandlerRank="Alternate",
            CFBundleTypeExtensions=extensions.split())])
    (contents / "Info.plist").write_bytes(plistlib.dumps(metadata))
    run("plutil", "-lint", contents / "Info.plist")
    run("codesign", "--force", "--sign", "-", "--timestamp=none", app)
    run("codesign", "--verify", "--deep", "--strict", app)
    installer = folder / "Install.command"
    shutil.copy(HERE / "install-mac.command", installer)
    installer.chmod(0o755)
    run(installer, "--check")
    (folder / "README.txt").write_text(
        f"Omni Book {version} · macOS 13+ · Apple Silicon\n\n"
        "Распакуйте ZIP полностью. Запустите Install.command рядом с приложением.\n"
        "При обновлении сначала закройте Omni Book. Предыдущий выпуск сохраняется в\n"
        "~/.local/share/omni-book/backups. Можно также перенести Omni Book.app вручную\n"
        "в папку ~/Applications. Библиотека и позиции хранятся отдельно от программы.\n"
        "Приложение подписано локально без нотариального заверения Apple.\n"
        "Справка и обновления доступны в меню библиотеки. F5 обновляет папки.\n",
        encoding="utf-8")
    archive = output / f"Omni-Book-{version}-macOS-arm64.zip"
    run("ditto", "-c", "-k", "--keepParent", "--norsrc", folder, archive)
    print(archive)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("executable", "runtime", "output"):
        parser.add_argument(arg, type=lambda s: Path(s).resolve())
    args = parser.parse_args()
    package(args.executable, args.runtime, args.output)
