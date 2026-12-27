#!/bin/bash
# Works from the unzipped release, without a developer toolchain.
set -Eeuo pipefail
cd "$(dirname "$0")"
app="Omni Book.app"
dest="$HOME/Applications/$app"
exe=Contents/MacOS/omni-book-desktop
reader=Contents/MacOS/omni-book-reader
bundle_id="org.nrevis.omni-book.desktop"
check() {
    [[ -d "$1" && ! -L "$1" && -x "$1/$exe" && -x "$1/$reader" && -x "$1/Contents/Resources/runtime/bin/python3" ]]
    [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$1/Contents/Info.plist")" == "$bundle_id" ]]
    codesign --verify --deep --strict "$1"
    "$1/$exe" --version
    "$1/$reader" --version
    "$1/Contents/Resources/runtime/bin/python3" -I -B -c 'from PIL import Image; import rarfile,pypdfium2'
}
check "$app"
if [[ "${1:-}" == "--check" ]]; then exit 0; fi
if [[ -e "$dest" || -L "$dest" ]]; then
    if [[ -L "$dest" || ! -d "$dest" || "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$dest/Contents/Info.plist")" != "$bundle_id" ]]; then
        echo "В папке программ найден другой объект с тем же именем. Установка остановлена."
        exit 1
    fi
    if pgrep -x omni-book-desktop >/dev/null || pgrep -x omni-book-reader >/dev/null ||
        /usr/sbin/lsof -t "$dest/$exe" >/dev/null 2>&1 ||
        { [[ -f "$dest/$reader" ]] && /usr/sbin/lsof -t "$dest/$reader" >/dev/null 2>&1; }; then
        echo "Закройте окна Omni Book и читалки Rust и повторите установку."
        exit 1
    fi
fi
mkdir -p "$HOME/Applications"
stage=$(mktemp -d "$HOME/Applications/.omni-book.XXXXXXXX")
ditto "$app" "$stage/$app"
check "$stage/$app"
cmp "$app/$exe" "$stage/$app/$exe"
cmp "$app/$reader" "$stage/$app/$reader"
backup=""
if [[ -e "$dest" ]]; then
    base="$HOME/.local/share/omni-book/backups"
    mkdir -p "$base"
    backup=$(mktemp -d "$base/$(date +%Y%m%d-%H%M%S).XXXXXX")
    mv "$dest" "$backup/$app"
    echo "Предыдущая версия — $backup/$app"
fi
rollback() {
    if [[ -d "$dest" ]]; then mv "$dest" "$stage/rejected.app"; fi
    if [[ -n "$backup" ]]; then mv "$backup/$app" "$dest"; fi
    echo "Не удалось завершить установку. Проверьте папку $stage"
    exit 1
}
if ! mv "$stage/$app" "$dest"; then
    if [[ -n "$backup" && ! -e "$dest" ]]; then mv "$backup/$app" "$dest"; fi
    exit 1
fi
trap rollback ERR
check "$dest"
cmp "$app/$exe" "$dest/$exe"
cmp "$app/$reader" "$dest/$reader"
trap - ERR
rmdir "$stage"
echo "Установлено — $dest"
