#!/usr/bin/env python3
"""Build a portable x64 release from an already linked Windows executable.

python3 pack-windows.py --cache /tmp/omni-windows build.exe release.zip
Repeat with --offline to use only verified local artifacts. Requires the Cargo
registry sources used by the desktop build for the dependency notices.
"""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path, PureWindowsPath
import struct
import subprocess
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
APP = "Omni Book"
# SHA-256 from python.org/downloads/release/python-31411/ and PyPI release JSON.
# Keep the entire wheel, including PDFium's bundled third-party licenses.
PYTHON = "https://www.python.org/ftp/python/3.14.11/python-3.14.11-embed-amd64.zip"
PYPI = "https://files.pythonhosted.org/packages/"
ARTIFACTS = {
    PYTHON: "52b9775fe08eb7344068fb2ea161482cd78fdccbbe921603271cd60aaaec5964",
    PYPI + "50/e2/7ad17747517e4c813dca78257d6bb593466f8231baf1384bc98d92745edb/pillow-13.0.0-cp314-cp314-win_amd64.whl":
        "f7cbb7a64e7ec664775195e4f81923bc8a93d9451b963f844e59118f63147a7a",
    PYPI + "27/50/73023b28115d518e2e6a5b8f55e597bc6f64302bedc0fb80abb90fbe2e1c/pypdfium2-5.16.1-py3-none-win_amd64.whl":
        "90e3484ee3eec10daddf2d1509e7d7bd06e845437b76941e870720633df13391",
    PYPI + "f5/36/ffd87452bf72310dfd1185ade33e5b8be374ab370d19573a8197ca25c95b/rarfile-4.5-py3-none-any.whl":
        "c74341f4b9a3a3ebb35ef396d59daf059eb028f34995a7162950a41d97b84de9",
}
# All three webview2-com crates currently omit the workspace LICENSE from
# their .crate packages. Both commits in Cargo.lock carry the identical text.
WEBVIEW = "https://raw.githubusercontent.com/wravery/webview2-rs/b74dc5e2b394044bea5191052868ce7a106c202c/LICENSE"
WEBVIEW_SHA = "0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73"
SDK = ("https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.3650.58/"
       "microsoft.web.webview2.1.0.3650.58.nupkg")
SDK_SHA = "911a472128c82ac8baa0c486c23342cc9dd6e7dc50d754e676726642ca065c60"

HELP = """Omni Book для Windows 10/11 x64

Распакуйте ZIP полностью. Если Проводник сообщает о длинных путях,
распакуйте в короткий путь, например C:\\Books. Не открывайте EXE внутри ZIP.

Переносной режим. Запустите Omni Book.exe из распакованной папки.
Папка runtime с Python должна оставаться рядом с EXE. Системный Python
и установка дополнительных модулей не требуются. Библиотека и позиции
чтения остаются в профиле Windows, в %LOCALAPPDATA%\\Omni Book.

Установка и обновление. Закройте Omni Book. Запустите Install.cmd
из новой распакованной копии. Установщик проверит комплектность,
сохранит программу в %LOCALAPPDATA%\\Programs\\Omni Book и создаст
ярлык «Omni Book» в меню «Пуск». Права администратора не нужны.
Для проверки без установки запустите Check.cmd.

При обновлении старый каталог остаётся рядом с новым под именем
Omni Book.backup-ДАТА-ВРЕМЯ. Для возврата закройте программу, переименуйте
текущую папку и верните прежней имя Omni Book. Для удаления достаточно
убрать папку программы и ярлык из меню «Пуск». Книги удалять не нужно.

Для интерфейса нужен Microsoft Edge WebView2 Runtime. Если его нет,
установите Evergreen Runtime с сайта Microsoft.
https://developer.microsoft.com/microsoft-edge/webview2/
Для некоторых сжатых архивов CBR дополнительно требуется 7-Zip или UnRAR.
Цифровой подписи у сборки нет. Сверьте SHA-256 ZIP с источником
до запуска. Проверка файлов внутри ZIP помогает выявить неполную распаковку.

Уведомления и лицензии
Python и библиотеки времени выполнения — runtime\\LICENSE.txt
Pillow, pypdfium2 с PDFium, rarfile — runtime\\*.dist-info\\licenses
Программа, зависимости Rust и загрузчик Microsoft WebView2 — Licenses.txt
"""

# The installer runs in the same isolated interpreter as the book parsers.
# Only manifest entries are staged. No recursive copy of the user's folder.
INSTALL = r'''"""Omni Book per-user installer. No network access or administrator rights."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from datetime import datetime

APP = "Omni Book"
EXE = APP + ".exe"
RECORD = "OmniBook.json"


def verify(root, stage=None):
    raw = (root / RECORD).read_bytes()
    record = json.loads(raw)
    files = record["files"]
    required = {EXE, "runtime/python.exe", "runtime/python314.dll", "runtime/python314._pth"}
    if record["app"] != APP or not required.issubset(files):
        raise ValueError("Это не комплект Omni Book")
    for name, digest in files.items():
        path = Path(name)
        src = root / path
        if (path.anchor or not path.parts or path.as_posix() != name or ".." in path.parts
                or ":" in name or src.resolve() != src or not src.is_file()):
            raise ValueError("Проверьте распаковку ZIP. Неверный путь " + name)
        if stage:
            dst = stage / path
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, dst)
            src = dst
        if hashlib.sha256(src.read_bytes()).hexdigest() != digest:
            raise ValueError("Файл повреждён. Распакуйте пакет заново. " + name)
    if stage:
        (stage / RECORD).write_bytes(raw)
    return record["version"]


def smoke(root):
    code = ("from PIL import Image, _imaging;import rarfile, pypdfium2 as pdf;"
            "doc=pdf.PdfDocument.new();page=doc.new_page(24,32);"
            "assert page.render().to_pil().size==(24,32)")
    subprocess.run([root / "runtime/python.exe", "-I", "-B", "-c", code],
                   cwd=root, check=True, timeout=30)
    subprocess.run([root / EXE, "--version"], cwd=root, check=True, timeout=15)


def check_webview():
    import winreg
    # Microsoft's WebView2 distribution guide gives separate machine and
    # per-user locations for the Evergreen Runtime on Windows x64.
    key = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
    for hive, base in ((winreg.HKEY_CURRENT_USER, "Software\\"),
                       (winreg.HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\")):
        try:
            with winreg.OpenKey(hive, base + key) as handle:
                version = winreg.QueryValueEx(handle, "pv")[0]
            if version and version != "0.0.0.0":
                print("WebView2 Runtime", version)
                return
        except OSError:
            continue
    print("WebView2 Runtime не обнаружен. До первого запуска проверьте его установку.")
    print("https://developer.microsoft.com/microsoft-edge/webview2/")


def shortcut(target):
    # No interpolation of path names into shell command text.
    script = """
    $ErrorActionPreference = 'Stop'
    $shell = New-Object -ComObject WScript.Shell
    $link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Omni Book.lnk'
    if (Test-Path -LiteralPath $link) {
        if ($shell.CreateShortcut($link).TargetPath -ne $env:BOOK_EXE) {
            throw 'The Omni Book shortcut belongs to a different application.'
        }
        $item = $shell.CreateShortcut($link)
        $item.IconLocation = $env:BOOK_EXE + ',0'
        $item.Save()
        exit 0
    }
    $temp = Join-Path ([IO.Path]::GetDirectoryName($link)) ([guid]::NewGuid().ToString() + '.lnk')
    try {
        $item = $shell.CreateShortcut($temp)
        $item.TargetPath = $env:BOOK_EXE
        $item.IconLocation = $env:BOOK_EXE + ',0'
        $item.WorkingDirectory = [IO.Path]::GetDirectoryName($env:BOOK_EXE)
        $item.Save()
        [IO.File]::Move($temp, $link)
    } finally {
        if ([IO.File]::Exists($temp)) { [IO.File]::Delete($temp) }
    }
    """
    powershell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    subprocess.run([powershell, "-NoProfile", "-NonInteractive", "-Command", script],
                   cwd=powershell.parent, env=dict(os.environ, BOOK_EXE=str(target / EXE)),
                   check=True, timeout=30)


def install(root, base):
    base.mkdir(parents=True, exist_ok=True)
    target = base / APP
    backup = base / (APP + ".backup-" + datetime.now().strftime("%Y%m%d-%H%M%S-%f"))
    if root.is_relative_to(target.resolve()) or target.resolve() != target:
        raise ValueError("Распакуйте новую копию в отдельный каталог")
    old = target.exists()
    if old and (not (target / EXE).is_file()
                or not (target / RECORD).is_file()
                or json.loads((target / RECORD).read_bytes()).get("app") != APP):
        raise ValueError("Каталог уже занят. Проверьте его вручную. " + str(target))
    with tempfile.TemporaryDirectory(dir=base, prefix=".omni-") as work:
        stage = Path(work) / APP
        stage.mkdir()
        version = verify(root, stage)
        smoke(stage)
        if old:
            target.rename(backup)
            print("Прежняя версия сохранена в", backup)
        try:
            stage.rename(target)
            try:
                shortcut(target)
            except Exception:
                target.rename(stage)
                raise
        except Exception:
            if old:
                backup.rename(target)
            raise
    print("Omni Book", version, "установлен. Откройте его в меню «Пуск».")


if __name__ == "__main__":
    try:
        folder = Path(__file__).resolve().parent
        if sys.argv[1:] == ["--check"]:
            version = verify(folder)
            smoke(folder)
            print("Проверка комплекта Omni Book", version, "прошла успешно.")
        elif len(sys.argv) == 1:
            install(folder, Path(os.environ["LOCALAPPDATA"]).resolve() / "Programs")
        else:
            raise ValueError("Неизвестный параметр")
        check_webview()
    except Exception as exc:
        print("Операция прервана. Закройте программу и проверьте распаковку ZIP.")
        print(exc)
        sys.exit(1)
'''


def batch(options=""):
    return ('@echo off\r\nsetlocal DisableDelayedExpansion\r\n'
            '"%~dp0runtime\\python.exe" -I -B "%~dp0Install.py"' + options +
            '\r\nset "rc=%errorlevel%"\r\npause\r\nexit /B %rc%\r\n').encode("ascii")


def obtain(cache: Path, url, expected, offline):
    name = "webview2-LICENSE.txt" if url == WEBVIEW else url.rsplit("/", 1)[1]
    path = cache / name
    if path.exists():
        data = path.read_bytes()
    elif offline:
        raise FileNotFoundError(f"В локальном кэше нет {name}")
    else:
        data = subprocess.check_output([
            "curl", "-q", "--proto", "=https", "--proto-redir", "=https", "-fsSL",
            "--max-time", "120", "--retry", "2", url,
        ])
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"Не совпала контрольная сумма SHA-256 {name}")
    if not path.exists():
        with path.open("xb") as file:
            file.write(data)
    return data


def licenses(cache, offline):
    meta = json.loads(subprocess.check_output([
        "cargo", "metadata", "--offline", "--locked", "--format-version", "1",
        "--filter-platform", "x86_64-pc-windows-msvc", "--manifest-path", str(HERE / "Cargo.toml"),
    ]))
    notices = [url + "\nSHA256 " + digest for url, digest in ARTIFACTS.items()]
    webview = obtain(cache, WEBVIEW, WEBVIEW_SHA, offline).decode()
    # Confirm that Microsoft's notices belong to the exact static loader
    # shipped by the locked Rust crate. Do not redistribute the full SDK.
    bindings = next(p for p in meta["packages"] if p["name"] == "webview2-com-sys")
    loader = Path(bindings["manifest_path"]).parent / "x64/WebView2LoaderStatic.lib"
    with zipfile.ZipFile(io.BytesIO(obtain(cache, SDK, SDK_SHA, offline))) as sdk:
        if sdk.read("build/native/x64/WebView2LoaderStatic.lib") != loader.read_bytes():
            raise ValueError("Для новой версии загрузчика WebView2 нужна сверка лицензий")
        notices.append(SDK + "\nSHA256 " + SDK_SHA)
        notices.extend(sdk.read(n).decode("utf-8-sig") for n in ("LICENSE.txt", "NOTICE.txt"))
    version = next(p["version"] for p in meta["packages"] if p["name"] == "omni-book-desktop")
    mit_text = webview[webview.index("Permission is hereby granted"):]
    for pkg in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        notices.append(f'{pkg["name"]} {pkg["version"]} — {pkg["license"] or ""}')
        if pkg["repository"]:
            notices.append(pkg["repository"])
        if pkg["source"] is None and pkg["license"] == "MIT":
            notices.append("MIT License\n\nCopyright (c) Omni contributors\n\n" + mit_text)
        elif pkg["repository"] == "https://github.com/wravery/webview2-rs":
            notices.append(webview)
        else:
            folder = Path(pkg["manifest_path"]).parent
            files = sorted(f for f in folder.iterdir() if f.is_file() and
                           f.name.lower().startswith(("license", "licence", "notice", "copying", "copyright")))
            if not files:
                raise ValueError("Нет лицензии " + pkg["name"])
            for file in files:
                notices += [file.name, file.read_text(encoding="utf-8")]
    return version, "\n\n".join(notices).encode("utf-8-sig")


def check_exe(data):
    if data[:2] == b"MZ" and len(data) >= 64:
        pe = struct.unpack_from("<I", data, 60)[0]
        if (data[pe:pe+6] == b"PE\0\0\x64\x86" and data[pe+24:pe+26] == b"\x0b\x02"
                and not (data[pe+23] & 0x20)):
            return
    raise ValueError("Нужен исполняемый файл Windows x64 (PE32+)")


def collect(exe, cache, offline):
    binary = exe.read_bytes()
    check_exe(binary)
    version, notice = licenses(cache, offline)
    files = {
        APP + ".exe": binary,
        "Licenses.txt": notice,
        "Readme.txt": HELP.replace("\n", "\r\n").encode("utf-8-sig"),
        "Install.cmd": batch(), "Check.cmd": batch(" --check"),
        "Install.py": INSTALL.encode(),
    }
    for url, digest in ARTIFACTS.items():
        data = obtain(cache, url, digest, offline)
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            for entry in archive.infolist():
                if entry.is_dir():
                    continue
                path = PureWindowsPath(entry.filename)
                if (path.anchor or ".." in path.parts or ":" in entry.filename
                        or path.as_posix() != entry.filename):
                    raise ValueError(entry.filename)
                key = "runtime/" + entry.filename
                if key in files:
                    raise ValueError(key)
                files[key] = archive.read(entry)
    # Loader of the Rust executable also needs the VC runtimes at its own level.
    for dll in ("vcruntime140.dll", "vcruntime140_1.dll"):
        files[dll] = files["runtime/" + dll]
    check_exe(files["runtime/python.exe"])
    if "." not in files["runtime/python314._pth"].decode().splitlines():
        raise ValueError("Встроенный Python не увидит библиотеки")
    if len(set(map(str.casefold, files))) != len(files):
        raise ValueError("Совпали имена файлов для Windows")
    manifest = {n: hashlib.sha256(data).hexdigest() for n, data in files.items()}
    files["OmniBook.json"] = json.dumps(
        dict(app=APP, version=version, files=manifest), indent=2, sort_keys=True,
    ).encode()
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("zip", type=Path)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--offline", action="store_true")
    args = parser.parse_args()
    if args.zip.suffix.lower() != ".zip" or args.zip.resolve() == args.exe.resolve():
        parser.error("Нужен отдельный выходной ZIP")
    args.cache.mkdir(parents=True, exist_ok=True)
    args.zip.parent.mkdir(parents=True, exist_ok=True)
    files = collect(args.exe, args.cache, args.offline)
    with tempfile.TemporaryDirectory(dir=args.zip.parent) as temp:
        out = Path(temp) / "portable.zip"
        with zipfile.ZipFile(out, "w") as archive:
            for name in sorted(files):
                item = zipfile.ZipInfo(APP + "/" + name, date_time=(2026, 1, 1, 0, 0, 0))
                item.create_system = 0
                item.external_attr = 0x20
                archive.writestr(item, files[name], compress_type=zipfile.ZIP_DEFLATED)
        with zipfile.ZipFile(out) as archive:
            if archive.testzip() is not None:
                raise ValueError("Ошибка проверки ZIP")
        os.replace(out, args.zip)
    print(f"{hashlib.sha256(args.zip.read_bytes()).hexdigest()}  {args.zip}")


if __name__ == "__main__":
    main()
