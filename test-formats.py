"""Offline smoke tests for the unpacked runtime. Uses no library or live profile."""
from pathlib import Path
import base64
import io
import json
import subprocess
import sys
import tempfile
import zipfile

from PIL import Image
import pypdfium2 as pdf

HERE = Path(__file__).resolve().parent
CORE = HERE / "src/core" if (HERE / "src/core").is_dir() else HERE.parent / "src"
SHARED = (CORE / "page_images.py").read_text(encoding="utf-8") + "\n"
PAGE = SHARED + (HERE / "src/pages.py").read_text(encoding="utf-8")
EXTRACT = SHARED + (CORE / "extract.py").read_text(encoding="utf-8")


def run(script, *args, status=0):
    result = subprocess.run([sys.executable, "-I", "-B", "-c", script, *args],
                            capture_output=True, timeout=30)
    assert result.returncode == status, (result.returncode, result.stderr)
    return result.stdout.strip()


def make_pdf(path):
    objects = [b'<< /Type /Catalog /Pages 2 0 R >>', b'<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>']
    for i, text in enumerate([b'First page', b'Second page']):
        stream = 4 + i * 2
        objects.append(f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F1 7 0 R >> >> /Contents {stream} 0 R >>'.encode())
        data = b'BT /F1 16 Tf 30 100 Td (' + text + b') Tj ET'
        objects.append(f'<< /Length {len(data)} >>\nstream\n'.encode() + data + b'\nendstream')
    objects.append(b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>')
    data = bytearray(b'%PDF-1.4\n')
    offsets = [0]
    for i, obj in enumerate(objects, 1):
        offsets.append(len(data))
        data.extend(f'{i} 0 obj\n'.encode() + obj + b'\nendobj\n')
    xref = len(data)
    data.extend(f'xref\n0 {len(offsets)}\n0000000000 65535 f \n'.encode())
    for pos in offsets[1:]:
        data.extend(f'{pos:010} 00000 n \n'.encode())
    data.extend(f'trailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n'.encode())
    path.write_bytes(data)


def make_epub(path, body, assets=None):
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("META-INF/container.xml", '<container><rootfile full-path="package.opf"/></container>')
        archive.writestr("package.opf", '<package><manifest><item id="a" href="c.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>')
        archive.writestr("c.xhtml", "<html><body>" + body + "</body></html>")
        for name, value in (assets or {}).items():
            archive.writestr(name, value)


def rich_book(path):
    def extract(mode):
        run(EXTRACT, path, mode, path.parent, "")
        data = json.loads((path.parent / "result.json").read_bytes())
        assert not data.get("error"), data.get("error")
        return data

    basic = extract("text")
    rich = extract("rich-text")
    assert not basic["images"]
    for field in ("paragraphs", "blocks", "targets", "info"):
        assert basic[field] == rich[field], field
    return rich


def check_rich(folder):
    image = io.BytesIO()
    Image.new("RGB", (192, 384), "green").save(image, format="JPEG")
    jpeg = image.getvalue()

    def check_image(result, index, label):
        assert len(result["images"]) == 1
        number, uri, alt = result["images"][0]
        assert (number, alt) == (index, label)
        header, payload = uri.split(",", 1)
        assert header == "data:image/png;base64"
        with Image.open(io.BytesIO(base64.b64decode(payload, validate=True))) as raster:
            assert raster.format == "PNG" and raster.size == (192, 384)
            raster.verify()

    epub = folder / "Стихи.epub"
    make_epub(epub, """
        <h1>Путь</h1>
        <p>Лес</p><p>…</p><p>...</p><p>. . .</p>
        <p>— …Можно?</p><p>- ...Тише</p><p>… Поехали!</p>
        <p>Река</p><p>,</p>
        <section class="book-poetry"><p>Тает лёд<br/>Звенит вода</p></section>
        <blockquote>Море <i>рядом</i><p>И <a href="#north">север</a>.</p></blockquote>
        <pre><code>if ready:
    show(1 , 2)
    ...</code></pre>
        <table><thead><tr><th>Направление</th><th>Цель</th></tr></thead>
          <tbody><tr><td id="north">Север</td><td><p>Лёд</p><p>Вода</p></td></tr></tbody></table>
        <ol reversed=""><li>Обратно</li><li value="8"><p>Мост</p><ul><li>Лес</li></ul></li></ol>
        <svg><image href="рисунок.jpg"/></svg><img src="https://invalid.invalid/pic.png"/>
        <img src="../рисунок.jpg"/><img src="file:///tmp/not-an-image"/>
        <img src="bad.svg"/><img src="broken.png"/>
        <figure><img src="рисунок.jpg" alt="Ёлка"/><figcaption>Рисунок 1</figcaption></figure>
        <p>Тихо<script>hidden</script><style>hidden</style>!</p>
        """, {"рисунок.jpg": jpeg, "bad.svg": b"<svg></svg>", "broken.png": b"not an image"})
    data = rich_book(epub)
    assert [p[0] for p in data["paragraphs"]] == [
        "Путь", "Лес", "…", "...", "...", "— …Можно?", "- ...Тише", "… Поехали!", "Река,",
        "Тает лёд", "Звенит вода", "Море рядом", "И север.", "if ready:", "    show(1 , 2)",
        "    ...", "Направление │ Цель", "Север │ Лёд Вода", "2. Обратно", "8. Мост", "• Лес",
        "Рисунок 1", "Тихо!"], data["paragraphs"]
    assert dict(data["blocks"]) == {
        9: "verse", 10: "verse", 11: "quote", 12: "quote", 13: "code", 14: "code", 15: "code",
        16: "table-head", 17: "table", 18: "list", 19: "list", 20: "list"}, data["blocks"]
    assert data["targets"]["c.xhtml#north"] == 17
    assert data["paragraphs"][12][2] == [["север", "c.xhtml#north"]]
    check_image(data, 21, "Ёлка")

    fb2 = folder / "Цитаты.fb2"
    fb2.write_text("""<FictionBook xmlns="urn:fb2" xmlns:x="http://www.w3.org/1999/xlink">
        <body><section><title><p>Утро</p><p>в лесу</p></title>
        <p>…</p><p>...</p><p>Зелёный <style name="em">лес</style>.</p>
        <image x:href="#tree" alt="Хвоя"/><image x:href="https://invalid.invalid/pic.png"/>
        <poem><stanza><v>Строка 1</v><v>Строка 2</v></stanza></poem>
        <cite><p>Цитата</p><text-author>Автор</text-author></cite>
        <p><code>abc
  def</code></p><table><tr><td>Раз</td><td>Два</td></tr></table>
        <p>Сноска <a x:href="#note">1</a></p><p id="note">Здесь</p>
        </section></body><binary id="tree" content-type="image/jpeg">""" +
        base64.b64encode(jpeg).decode("ascii") + "</binary></FictionBook>", encoding="utf-8")
    data = rich_book(fb2)
    assert [p[0] for p in data["paragraphs"]] == [
        "Утро в лесу", "…", "...", "Зелёный лес.", "Строка 1", "Строка 2", "Цитата", "Автор",
        "abc", "  def", "Раз │ Два", "Сноска 1", "Здесь"], data["paragraphs"]
    assert dict(data["blocks"]) == {
        4: "verse", 5: "verse", 6: "quote", 7: "quote", 8: "code", 9: "code", 10: "table"}
    assert data["targets"]["#note"] == 12 and data["paragraphs"][11][2] == [["1", "#note"]]
    check_image(data, 4, "Хвоя")

    epub = folder / "Примеры.epub"
    make_epub(epub, '<p>Заголовок</p>' + '<img src="x.jpg"/>' * 40, {"x.jpg": jpeg})
    data = rich_book(epub)
    assert len(data["images"]) == 30 and all(row[0] == 0 for row in data["images"])

    make_epub(epub, """
        <ol><li><ul><li>Первый</li></ul></li>
        <li><p>Второй</p><p>Продолжение</p></li><li>...</li></ol>
        <p>…</p><p>Ночь<br/><a href="#there">День</a></p><p id="there">Здесь</p>
        """)
    data = rich_book(epub)
    assert [p[0] for p in data["paragraphs"]] == [
        "• Первый", "2. Второй", "Продолжение", "3. ...", "…", "Ночь", "День", "Здесь"]
    assert data["blocks"] == [[0, "list"], [1, "list"], [3, "list"]]
    assert data["targets"]["c.xhtml#there"] == 7
    assert data["paragraphs"][6][2] == [["День", "c.xhtml#there"]]


def check(folder):
    image = folder / "test.png"
    document = folder / "Пример.pdf"
    with pdf.PdfDocument.new() as doc:
        doc.new_page(128, 200)
        doc.new_page(230, 160)
        doc.save(document)
    for n in (1, 2):
        assert run(PAGE, document, image, str(n)) == b"2"
        with Image.open(image) as result:
            assert (result.width < result.height) == (n == 1)
    run(PAGE, document, image, "3", status=13)
    run(EXTRACT, document, "text", folder, "")
    assert "нет текстового слоя" in json.loads((folder / "result.json").read_bytes())["error"]
    make_pdf(document)
    run(EXTRACT, document, "text", folder, "")
    data = json.loads((folder / "result.json").read_bytes())
    assert [p[:2] for p in data["paragraphs"]] == [
        ["Страница 1", True], ["First page", False], ["Страница 2", True], ["Second page", False]], data
    for ext in (".cbz", ".cbr"):
        book = folder / ("Выпуск" + ext)
        with zipfile.ZipFile(book, "w") as archive:
            for i in [1, 10, 2]:
                data = io.BytesIO()
                Image.new("RGB", (i + 50, 80)).save(data, format="PNG")
                archive.writestr(str(i) + ".png", data.getvalue())
            archive.writestr("__MACOSX/._cover.jpg", b"hidden")
        assert run(PAGE, book, image, "2") == b"3"
        with Image.open(image) as result:
            assert result.size == (52, 80)
    epub = folder / "Списки.epub"
    make_epub(epub, '<ol start="4"><li>Первый , тест .</li><li><p>Второй</p><ul><li>Пункт</li></ul></li></ol><p>Три<br/>Четыре</p>')
    run(EXTRACT, epub, "text", folder, "")
    data = json.loads((folder / "result.json").read_bytes())
    assert [p[0] for p in data["paragraphs"]] == [
        "4. Первый, тест.", "5. Второй", "• Пункт", "Три", "Четыре"], data


with tempfile.TemporaryDirectory() as work:
    check(Path(work))
    check_rich(Path(work))
print("PASS: PDF images, text layer and scans, CBZ, ZIP with .cbr extension, EPUB/FB2 structure, punctuation, links and bounded local illustrations")
