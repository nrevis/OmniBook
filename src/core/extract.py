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


# Block styles are side data. They never add Markdown to the text used by
# positions, quote ranges, speech, search and speed reading.
blocks = {}
images = []
skip = {"head", "script", "binary", "svg", "video", "audio", "iframe", "object", "form"}
inline_tags = {"b", "i", "em", "span", "a", "strong", "br", "u", "sup", "sub", "s", "small",
               "mark", "tt", "q", "abbr", "emphasis", "strikethrough", "img", "image"}


def reserve(length):
    global size
    size += length
    if size > 12000000 or len(paragraphs) > 300000:
        raise ValueError("Текст превышает лимит в 12 млн знаков или 300 тысяч абзацев")


def emit(text, heading=False, links=(), role=""):
    if role != "code":
        # Ellipses can also *start* a line of dialogue. Keep its separator.
        text = " ".join(text.split()).replace(". . .", "...")
        text = re.sub(r" (?=[,;:!?»)]|\.(?!\.\.))", "", text)
    if not text:
        return
    # Keep a scene break on its own line, including the spaced form ". . .".
    if (paragraphs and not heading and not role and not links and "..." not in text
            and re.fullmatch(r"[,.;:!?»)]+", text) and not paragraphs[-1][1]
            and len(paragraphs) - 1 not in blocks):
        reserve(len(text))
        paragraphs[-1][0] += text
        return
    if role and role != "item":
        blocks[len(paragraphs)] = role
    paragraphs.append([text, heading, list(links)])
    reserve(len(text))


def href(node):
    return next((v for k, v in node.attrib.items() if k.rsplit("}", 1)[-1] == "href"), "")


class Illustrations:
    """Only locally referenced, re-encoded rasters leave the helper."""
    def __init__(self):
        self.archive = None
        self.binaries = {}
        self.source_bytes = 24 * MiB
        self.remaining = 3 * MiB
        self.pixels = 36_000_000
        self.attempts = 48

    def add(self, node, base):
        if (action != "rich-text" or self.attempts <= 0 or len(images) >= 30 or not self.source_bytes
                or self.remaining < 512 or self.pixels <= 0):
            return
        self.attempts -= 1
        src = node.get("src") or href(node)
        if not src or len(src) > 2048:
            return
        try:
            limit = min(5 * MiB, self.source_bytes)
            if self.archive is not None:
                name = ref(base, src).partition("#")[0]
                data = read(self.archive, name, limit)
            else:
                if not src.startswith("#"):
                    return
                raw = self.binaries[src[1:]]
                if len(raw) > limit * 3 // 2:
                    return
                data = base64.b64decode(raw)
                if len(data) > limit:
                    return
            self.source_bytes -= len(data)
            from PIL import Image, ImageOps
            with Image.open(io.BytesIO(data), formats=("PNG", "JPEG", "GIF", "WEBP")) as img:
                pixels = img.width * img.height
                if max(img.size) > 8192 or pixels > min(10_000_000, self.pixels):
                    return
                self.pixels -= pixels
                img.thumbnail((1024, 1024))
                raster = ImageOps.exif_transpose(img).convert("RGBA")
            raster.info.clear()
            for edge in (1024, 512, 256):
                raster.thumbnail((edge, edge))
                buf = io.BytesIO()
                raster.save(buf, format="PNG")
                if buf.tell() <= min(self.remaining, MiB):
                    self.remaining -= buf.tell()
                    src = "data:image/png;base64," + base64.b64encode(buf.getvalue()).decode("ascii")
                    alt = (node.get("alt") or node.get("title") or "")[:240]
                    images.append([len(paragraphs), src, alt])
                    return
        except Exception:
            # Unsupported or broken artwork must not make the text unreadable.
            return


art = Illustrations()


def style(node, kind, inherited):
    if kind in {"poem", "stanza", "v"}:
        return "verse"
    if kind in {"pre", "code"}:
        return "code"
    if kind in {"cite", "epigraph", "blockquote", "text-author", "date"}:
        return "verse" if inherited == "verse" else "quote"
    if node.attrib:
        names = " ".join(v for k, v in node.attrib.items() if k.rsplit("}", 1)[-1] in {"class", "type"})
        if re.search(r"(?:^|[\s_-])(?:poem|poetry|verse|stanza)(?:$|[\s_-])", names, re.I):
            return "verse"
    if kind == "p" and len(node) == 1 and tag(node[0]) == "code" and not (
            (node.text or "").strip() or (node[0].tail or "").strip()):
        return "code"
    return inherited


def anchor(node, base):
    if node.get("id"):
        targets[base + "#" + node.get("id")] = len(paragraphs)


def inline(node, base, depth, links):
    """Stream visible inline text. A None token ends a line or block."""
    if depth > 80:
        raise ValueError("Слишком глубокая вложенность XML")
    kind = tag(node)
    # A FictionBook <style> holds visible text, an XHTML <style> holds CSS.
    if kind in skip or (kind == "style" and base):
        return
    anchor(node, base)
    if kind in {"img", "image"}:
        art.add(node, base)
        return
    if kind == "br":
        yield None
        return
    if kind == "a" and href(node):
        try:
            links.append((plain(node)[:120], ref(base, href(node))))
        except ValueError:
            pass
    if node.text:
        yield node.text
    for part in node:
        yield from inline(part, base, depth + 1, links)
        if tag(part) in {"p", "div", "v"}:
            yield None
        if part.tail:
            yield part.tail


def row(node, base, depth):
    cells, links = [], []
    head = False
    for part in node:
        if tag(part) not in {"td", "th"}:
            continue
        chunks = inline(part, base, depth + 1, links)
        cells.append(" ".join("".join(c if c is not None else " " for c in chunks).split()))
        head |= tag(part) == "th"
    if any(cells):
        emit(" │ ".join(cells), False, links, "table-head" if head else "table")


def walk(node, base, depth=0, role=""):
    if depth > 80:
        raise ValueError("Слишком глубокая вложенность XML")
    kind = tag(node)
    if kind in skip or (kind == "style" and base):
        return
    anchor(node, base)
    if kind in {"img", "image"}:
        art.add(node, base)
        return
    if kind == "tr":
        row(node, base, depth)
        return
    heading = kind in {"title", "subtitle", "h1", "h2", "h3", "h4", "h5", "h6"}
    role = "" if heading else style(node, kind, role)
    if kind in {"ol", "ul"}:
        def ordinal(raw, default):
            return int(raw) if raw and re.fullmatch(r"-?\d{1,8}", raw) else default
        reverse = "reversed" in node.attrib
        index = ordinal(node.get("start"), sum(tag(c) == "li" for c in node) if reverse else 1)
        for child in node:
            if tag(child) != "li":
                walk(child, base, depth + 1, role)
                continue
            index = ordinal(child.get("value"), index)
            marker = f"{index}." if kind == "ol" else "•"
            index += -1 if reverse else 1
            start = len(paragraphs)
            # Only the first paragraph gets the marker. In particular a
            # wrapper <li><ul>…</ul></li> must not produce "1. • …".
            walk(child, base, depth + 1, "item")
            if len(paragraphs) > start and blocks.get(start) != "list":
                reserve(len(marker) + 1)
                paragraphs[start][0] = marker + " " + paragraphs[start][0]
                blocks[start] = "list"
        return
    links, chunks = [], []

    def flush():
        text = "".join(chunks)
        if role == "code":
            for line in text.split("\n"):
                emit(line, heading, links, role)
                links.clear()
        else:
            emit(text, heading, links, role)
        chunks.clear()
        links.clear()

    if node.text:
        chunks.append(node.text)
    for part in node:
        child_kind = tag(part)
        if (heading or child_kind in inline_tags or (not base and child_kind == "style") or role == "code"
                or kind in {"p", "v", "td", "th", "text-author"}):
            for token in inline(part, base, depth + 1, links):
                if token is None:
                    flush()
                else:
                    chunks.append(token)
            if heading and child_kind == "p":
                chunks.append(" ")
        else:
            flush()
            walk(part, base, depth + 1, role)
        if part.tail:
            chunks.append(part.tail)
    flush()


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
    if action in {"text", "rich-text"}:
        if action == "rich-text":
            art.binaries = {n.get("id"): n.text for n in root if tag(n) == "binary" and n.text}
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
        if action not in {"text", "rich-text"}:
            return
        art.archive = z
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
    if action in {"text", "rich-text"} and not paragraphs:
        raise ValueError("Не найден текст книги")
    for image in images:
        image[0] = min(image[0], len(paragraphs) - 1)
    return {"info": info, "paragraphs": paragraphs, "targets": targets,
            "blocks": sorted(blocks.items()), "images": images}


try:
    result = main()
except Exception as error:
    result = {"error": str(error)[:200] or "Не удалось разобрать структуру книги"}
(folder / "result.json").write_text(json.dumps(result,ensure_ascii=False),encoding="utf-8")
