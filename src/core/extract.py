"""Private, bounded local importer. Never open a URL or unpack a member by its name."""
import base64
import io
import json
import pathlib
import posixpath
import re
import shutil
import subprocess
import sys
import zipfile
import xml.etree.ElementTree as ET
from urllib.parse import unquote, urlsplit

MiB = 1024 * 1024
source, action, out, member = sys.argv[1:5]
folder = pathlib.Path(out)
info = {"title": "", "author": "", "series": "", "number": ""}
paragraphs, targets = [], {}
size = 0


def safe(name):
    return not (name.startswith(("/", "\\")) or "\\" in name or ":" in name or
                ".." in name.split("/") or any(ord(c) < 32 for c in name))


def read(archive, name, limit):
    if not safe(name):
        raise ValueError("Небезопасный путь в архиве")
    item = archive.getinfo(name)
    if item.flag_bits & 1 or item.file_size > limit:
        raise ValueError("Запароленный или слишком большой файл")
    with archive.open(item) as stream:
        data = stream.read(limit + 1)
    if len(data) > limit:
        raise ValueError("Превышен размер файла")
    return data


def ref(base, href):
    url = urlsplit(href)
    if url.scheme or url.netloc:
        raise ValueError("Внешние ресурсы не загружаются")
    name = posixpath.normpath(posixpath.join(posixpath.dirname(base), unquote(url.path))) if url.path else base
    if not safe(name):
        raise ValueError("Неверное имя ресурса")
    return name + ("#" + unquote(url.fragment) if url.fragment else "")


def xml(data):
    # Reject declarations even for UTF-16. Predefined HTML entities in EPUB.
    raw = data.replace(b"\0", b"").lower()
    if b"<!entity" in raw or (b"<!doctype" in raw and b"[" in raw.split(b"<!doctype", 1)[1].split(b">", 1)[0]):
        raise ValueError("Книга содержит внешние XML-сущности")
    return ET.fromstring(data.replace(b"&nbsp;", b"&#160;"))


def tag(node):
    return node.tag.rsplit("}", 1)[-1].lower()


def plain(node):
    return " ".join("".join(node.itertext()).split())


def first(root, kind):
    return next((plain(n)[:300] for n in root.iter() if tag(n) == kind), "")


def emit(text, heading=False, links=()):
    global size
    text = re.sub(r"\s+([,.;:!?…»)])", r"\1", " ".join(text.split()))
    if text and paragraphs and re.fullmatch(r"[,.;:!?…»)]+", text):
        paragraphs[-1][0] += text
        return
    if not text:
        return
    size += len(text)
    if size > 12000000 or len(paragraphs) >= 300000:
        raise ValueError("Текст превышает лимит в 12 млн знаков или 300 тысяч абзацев")
    paragraphs.append([text, heading, list(links)])


def walk(node, base, depth=0):
    if depth > 80:
        raise ValueError("Слишком глубокая вложенность XML")
    kind = tag(node)
    if kind in {"head", "style", "script", "binary", "svg", "image", "img", "video", "audio", "iframe", "object", "form"}:
        return
    if node.get("id"):
        targets[base + "#" + node.get("id")] = len(paragraphs)
    heading = kind in {"title", "subtitle", "h1", "h2", "h3", "h4", "h5", "h6"}
    if kind in {"ol", "ul"}:
        def ordinal(raw, default):
            return int(raw) if raw and re.fullmatch(r"-?\d{1,8}", raw) else default
        index = ordinal(node.get("start"), 1)
        for child in node:
            if tag(child) != "li":
                walk(child, base, depth + 1)
                continue
            index = ordinal(child.get("value"), index)
            marker = f"{index}." if kind == "ol" else "•"
            index += 1
            # Keep each item and its nested list separate, including <li><p>…</p>.
            start = len(paragraphs)
            if child.get("id"):
                targets[base + "#" + child.get("id")] = start
            inline = ET.Element("p")
            inline.text = child.text
            for part in child:
                if tag(part) in {"ol", "ul", "p", "div"}:
                    walk(inline, base, depth + 1)
                    walk(part, base, depth + 1)
                    inline = ET.Element("p")
                    inline.text = part.tail
                else:
                    inline.append(part)
            walk(inline, base, depth + 1)
            if len(paragraphs) > start:
                paragraphs[start][0] = marker + " " + paragraphs[start][0]
        return
    if heading or kind in {"p", "v", "pre", "li", "td", "th", "text-author"} or (
        kind == "div" and all(tag(n) in {"b","i","em","span","a","strong","br","u","sup","sub"} for n in node)
    ):
        links = []
        for n in node.iter():
            if tag(n) in {"a", "span"} and n.get("id"):
                targets[base + "#" + n.get("id")] = len(paragraphs)
            if tag(n) == "a":
                href = next((v for k, v in n.attrib.items() if k.endswith("href")), "")
                if href:
                    try:
                        links.append((plain(n)[:120], ref(base, href)))
                    except ValueError:
                        pass
        value = " ".join(plain(n) for n in node) if kind == "title" and len(node) else plain(node)
        if any(tag(n) == "br" for n in node.iter()):
            for n in node.iter():
                if tag(n) == "br":
                    n.tail = "\n" + (n.tail or "")
            for line in "".join(node.itertext()).splitlines():
                emit(line, heading, links)
                links = []
        else:
            emit(value, heading, links)
        return
    emit(node.text or "")
    for child in node:
        walk(child, base, depth + 1)
        emit(child.tail or "")


def cover(data):
    if len(data) > 12 * MiB:
        return
    try:
        from PIL import Image
        im = Image.open(io.BytesIO(data))
        if im.width * im.height > 24000000:
            return
        im.thumbnail((144, 210))
        im.convert("RGB").save(folder / "cover.png")
    except Exception:
        pass


def fb2(path):
    if path.stat().st_size > 64 * MiB:
        raise ValueError("FB2 больше 64 МБ")
    root = xml(path.read_bytes())
    meta = next((e for e in root.iter() if tag(e) == "title-info"), root)
    info["title"] = first(meta, "book-title")
    author = next((e for e in meta if tag(e) == "author"), None)
    if author is not None:
        info["author"] = " ".join(filter(None,(first(author, k) for k in ("first-name", "middle-name", "last-name")))) or first(author,"nickname")
    seq = next((e for e in meta if tag(e) == "sequence"), None)
    if seq is not None:
        info.update(series=seq.get("name", "")[:300], number=seq.get("number", "")[:32])
    image_id = next((v[1:] for p in meta if tag(p) == "coverpage" for n in p.iter()
                     for k, v in n.attrib.items() if k.endswith("href") and v.startswith("#")), "")
    if image_id:
        for n in root:
            if tag(n) == "binary" and n.get("id") == image_id and len(n.text or "") <= 16 * MiB:
                try:
                    cover(base64.b64decode(n.text))
                except ValueError:
                    pass
                break
    if action == "text":
        for body in root:
            if tag(body) == "body":
                walk(body, "")


def epub(path):
    with zipfile.ZipFile(path) as z:
        if len(z.infolist()) > 16000:
            raise ValueError("Слишком много объектов EPUB")
        c = xml(read(z, "META-INF/container.xml", MiB))
        base = next(n.get("full-path") for n in c.iter() if tag(n) == "rootfile")
        root = xml(read(z, base, 4 * MiB))
        info.update(title=first(root, "title"), author=first(root, "creator"))
        items = {n.get("id"): n for n in root.iter() if tag(n) == "item" and n.get("href")}
        cover_id = ""
        for m in root.iter():
            if tag(m) == "meta":
                name = m.get("name")
                if name == "cover":
                    cover_id = m.get("content")
                if name in {"calibre:series", "calibre:series_index"}:
                    info["series" if name.endswith("series") else "number"] = m.get("content","")[:300]
                if m.get("property") == "belongs-to-collection":
                    info["series"] = plain(m)[:300]
        for k, item in items.items():
            if k == cover_id or "cover-image" in item.get("properties","").split():
                try:
                    cover(read(z, ref(base, item.get("href")), 12 * MiB))
                except (KeyError, ValueError):
                    pass
                break
        if action != "text":
            return
        budget = 64 * MiB
        count = 0
        for n in root.iter():
            if tag(n) != "itemref":
                continue
            item = items.get(n.get("idref"))
            if item is None or item.get("media-type") not in {"application/xhtml+xml","text/html"}:
                continue
            count += 1
            if count > 3000:
                raise ValueError("Слишком много разделов")
            name = ref(base,item.get("href"))
            targets[name] = len(paragraphs)
            data = read(z, name, min(8 * MiB, budget))
            budget -= len(data)
            chapter = xml(data)
            if not any(tag(e) in {"h1", "h2", "h3"} for e in chapter.iter()):
                emit(first(chapter, "title"), True)
            walk(chapter, name)


def pdf(path):
    # The desktop packages ship PDFium on both platforms. Keep Poppler
    # available to terminal installations that use the system interpreter.
    try:
        import pypdfium2 as pdfium
    except ImportError:
        pdfium = None
    if pdfium:
        with pdfium.PdfDocument(str(path)) as doc:
            metadata = doc.get_metadata_dict()
            for field in ("Title", "Author"):
                info[field.lower()] = (metadata.get(field) or "")[:300]
            if action != "text":
                return
            if len(doc) > 5000:
                raise ValueError("Для текстового режима поддерживается до 5000 страниц PDF")
            has_text = False
            total = 0
            for i, page in enumerate(doc):
                try:
                    layer = page.get_textpage()
                    try:
                        if layer.count_chars() > 2000000:
                            raise ValueError("Слишком много текста на странице PDF")
                        text = layer.get_text_bounded().replace("\r\n", "\n").replace("\r", "\n")
                    finally:
                        layer.close()
                finally:
                    page.close()
                total += len(text.encode("utf-8"))
                if total > 32 * MiB:
                    raise ValueError("Текстовый слой PDF больше 32 МБ")
                emit("Страница " + str(i + 1), True)
                has_text |= bool(text.strip())
                for para in re.split(r"\n[ \t]*\n", text):
                    emit(para)
            if not has_text:
                raise ValueError("В PDF нет текстового слоя. Для сканов требуется распознавание текста")
        return
    if action == "info":
        cmd = shutil.which("pdfinfo") or "/opt/homebrew/bin/pdfinfo"
        data = subprocess.run([cmd, str(path)], stdin=subprocess.DEVNULL, capture_output=True, timeout=10, check=True).stdout
        for row in data.decode("utf8", "replace").splitlines():
            key, _, value = row.partition(":")
            if key.lower() in ("title", "author"):
                info[key.lower()] = value.strip()[:300]
        return
    cmd = shutil.which("pdftotext") or "/opt/homebrew/bin/pdftotext"
    with subprocess.Popen([cmd, "-enc", "UTF-8", str(path), "-"], stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as child:
        data = child.stdout.read(32 * MiB + 1)
        if len(data) > 32 * MiB:
            child.kill()
            raise ValueError("Текстовый слой PDF больше 32 МБ")
        if child.wait() != 0:
            raise ValueError("Не удалось прочитать текстовый слой PDF")
    if not data.strip():
        raise ValueError("В PDF нет текстового слоя. F6 — распознать страницы")
    for i, page in enumerate(data.decode("utf8").rstrip("\f").split("\f")):
        emit("Страница " + str(i + 1), True)
        for para in page.split("\n\n"):
            emit(para)


def main():
    path = pathlib.Path(source)
    if action in ("list", "flux") or member:
        if path.stat().st_size > 512 * MiB:
            raise ValueError("ZIP больше 512 МБ")
        with zipfile.ZipFile(path) as z:
            if len(z.infolist()) > 5000:
                raise ValueError("Слишком много файлов в ZIP")
            if action == "flux":
                names = set(z.namelist())
                if len(names) != len(z.infolist()):
                    raise ValueError("Повторяющиеся имена файлов в ZIP")
                root = "files/" if "files/library.json" in names else ""
                if root + "library.json" not in names:
                    raise ValueError("В ZIP нет library.json или files/library.json")

                def manifest(name):
                    key = root + name
                    return json.loads(read(z, key, 16 * MiB)) if key in names else []

                return {"flux": {"prefix": root, "books": manifest("library.json"),
                                 "folders": manifest("library-folders.json"),
                                 "notes": manifest("reader-annotations.json")}}
            if action == "flux-book":
                (folder / "import").write_bytes(read(z, member, 64 * MiB))
                return {}
            if action == "list":
                names = [e.filename for e in z.infolist() if not e.is_dir() and not e.flag_bits & 1
                         and safe(e.filename) and e.file_size <= 64 * MiB and len(e.filename) <= 1024 and
                         pathlib.Path(e.filename).suffix.lower() in {".fb2",".epub",".txt",".md",".markdown",".pdf",".cbz",".cbr"}]
                if len(names) > 256 or sum(z.getinfo(n).file_size for n in names) > 512 * MiB:
                    raise ValueError("В ZIP больше 256 книг или 512 МБ данных")
                return {"members": sorted(set(names))}
            ext = pathlib.Path(member).suffix.lower()
            if ext not in {".fb2",".epub",".txt",".md",".markdown",".pdf",".cbz",".cbr"}:
                raise ValueError("Неподдерживаемый тип книги")
            path = folder / ("entry" + ext)
            if not path.exists():
                path.write_bytes(read(z,member,64 * MiB))
    if action == "unpack":
        return {}
    suffix = path.suffix.lower()
    if suffix == ".fb2":
        fb2(path)
    elif suffix == ".epub":
        epub(path)
    elif action == "info" and suffix in {".pdf", ".cbz", ".cbr"}:
        try:
            _, meta = draw_page(path, folder / "cover.png", 0, 210)
            for field in ("Title", "Author"):
                info[field.lower()] = (meta.get(field) or "")[:300]
        except (Exception, SystemExit):
            if suffix == ".pdf":
                pdf(path)
    elif suffix == ".pdf":
        pdf(path)
    elif action == "cover":
        if path.stat().st_size <= 12 * MiB:
            cover(path.read_bytes())
    if action == "text" and not paragraphs:
        raise ValueError("Не найден текст книги")
    return {"info": info, "paragraphs": paragraphs, "targets": targets}


try:
    result = main()
except Exception as error:
    result = {"error": str(error)[:200] or "Не удалось разобрать структуру книги"}
(folder / "result.json").write_text(json.dumps(result,ensure_ascii=False),encoding="utf-8")
