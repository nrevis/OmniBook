"""Offline dependency notices for both Omni Book desktop executables."""
import json
from pathlib import Path
import re
import subprocess

HERE = Path(__file__).resolve().parent


def packages(target):
    # Cargo metadata lists optional packages too, including unused renderers.
    # Ask Cargo for the activated normal/build edges of the whole workspace.
    common = ["--locked", "--offline", "--manifest-path", str(HERE / "Cargo.toml")]
    tree = subprocess.check_output([
        "cargo", "tree", *common, "--workspace", "--target", target,
        "--edges", "normal,build", "--prefix", "none", "--format", "{p}",
    ], text=True, encoding="utf-8")
    keys = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", *common, "--format-version", "1", "--filter-platform", target,
    ]))
    resolved = []
    for pkg in metadata["packages"]:
        if (pkg["name"], "v" + pkg["version"]) in keys:
            resolved.append(pkg)
    if not keys or len(resolved) != len(keys) or keys != {
            (p["name"], "v" + p["version"]) for p in resolved}:
        raise ValueError("Не удалось однозначно сверить зависимости пакета с деревом Cargo")
    return sorted(resolved, key=lambda p: (p["name"], p["version"]))


# The published archives omit workspace-level licenses. Each entry is
# pinned to the upstream commit recorded in the corresponding .crate.
PINNED = {
    "1669e52a7ccfc3489c1b0999b9ed48894a0b3887": "egui",
    "8271551172eb6fa4cba47369aedd93790c623df9": "profiling",
    "f5c82a7986ab40b61fc11969cdc10a243e73c175": "clipboard-win",
    "ea503e8d5fb6d73c6030e6191ce738cd3bf3433e": "gl-rs",
    "f150967b1c44ae888e6676f93f639ebc82771bdc": "gl-rs",
    "82d6c7a5b75dc0c71c3f46f87bb6c16a476f7748": "dispatch",
}


def notices(packages, webview=None):
    raw = (HERE / "THIRD_PARTY.txt").read_text(encoding="utf-8")
    parts = re.split(r"^===== (.+) =====\n", raw, flags=re.MULTILINE)
    missing = dict(zip(parts[1::2], parts[2::2]))
    mit = missing["dispatch"]
    mit = mit[mit.index("Permission is hereby granted"):]
    used = set()
    lines = []
    for pkg in packages:
        name, repo = pkg["name"], pkg["repository"]
        lines.append(f'{name} {pkg["version"]} — {pkg["license"] or ""}')
        if repo:
            lines.append(repo)
        directory = Path(pkg["manifest_path"]).parent
        files = sorted(f for f in directory.iterdir() if f.is_file() and
                       f.name.lower().startswith(("license", "licence", "notice", "copying", "copyright")))
        if pkg["source"] is None and pkg["license"] == "MIT":
            lines.append("MIT License\n\nCopyright (c) Omni contributors\n\n" + mit)
        elif repo == "https://github.com/wravery/webview2-rs" and webview:
            lines.append(webview)
        elif files:
            for path in files:
                lines += [path.name, path.read_text(encoding="utf-8")]
        else:
            info = directory / ".cargo_vcs_info.json"
            commit = json.loads(info.read_bytes())["git"]["sha1"] if info.is_file() else ""
            group = PINNED.get(commit)
            if repo == "https://github.com/madsmtm/objc2" and "MIT" in pkg["license"]:
                group = "objc2"
            if not group or group not in missing:
                raise ValueError(f"Нет лицензии {name} {pkg['version']}")
            lines.append("См. лицензии в приложении — " + group)
            used.add(group)
        if name == "epaint_default_fonts":
            # Use the exact files shipped alongside the embedded font data.
            for font, notice in [
                ("Hack-Regular.ttf", "Hack-Regular.txt"),
                ("NotoEmoji-Regular.ttf", "OFL.txt"),
                ("Ubuntu-Light.ttf", "UFL.txt"),
                ("emoji-icon-font.ttf", "emoji-icon-font-mit-license.txt"),
            ]:
                lines.append(font)
                if font == "NotoEmoji-Regular.ttf":
                    lines.append("Copyright 2013 Google Inc. All Rights Reserved.")
                if font == "Ubuntu-Light.ttf":
                    lines.append("Copyright 2011 Canonical Ltd.  Licensed under the Ubuntu Font Licence 1.0")
                lines.append((directory / "fonts" / notice).read_text(encoding="utf-8"))
    lines.extend(f"===== {key} =====\n{missing[key].rstrip()}" for key in sorted(used))
    return lines
