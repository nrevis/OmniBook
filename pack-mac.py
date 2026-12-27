#!/usr/bin/env python3
"""Build a relocatable app, installer and archive from an arm64 executable and runtime."""
import argparse
from pathlib import Path
import plistlib
import runpy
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
    helper = runpy.run_path(str(HERE / "pack-licenses.py"))
    packages = helper["packages"]("aarch64-apple-darwin")
    notices = helper["notices"](packages)
    dest.write_text("\n\n".join(notices), encoding="utf-8")
    return next(p["version"] for p in packages if p["name"] == "omni-book-desktop")


def package(exe, runtime, output):
    if not (runtime / "bin/python3").is_file():
        raise ValueError("Сначала соберите runtime")
    run("lipo", exe, "-verify_arch", "arm64")
    reader = exe.with_name("omni-book-reader")
    run("lipo", reader, "-verify_arch", "arm64")
    if b"WebKit" in subprocess.check_output(["otool", "-L", reader]):
        raise ValueError("Экспериментальная читалка не должна зависеть от WebKit")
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
    helper = binary.with_name(reader.name)
    shutil.copy(reader, helper)
    run("codesign", "--force", "--sign", "-", "--timestamp=none", helper)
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
        "В TXT, Markdown, FB2 и EPUB откройте «В книге» → «Читать в Rust · эксперимент».\n"
        "Для запуска без WebKit откройте Contents/MacOS/omni-book-reader внутри пакета.\n"
        "При обновлении сначала закройте оба окна. Предыдущий выпуск сохраняется в\n"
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
