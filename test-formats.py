"""Offline smoke tests for the unpacked runtime. Uses no library or live profile."""
from pathlib import Path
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
    with zipfile.ZipFile(epub, "w") as archive:
        archive.writestr("META-INF/container.xml", '<container><rootfile full-path="package.opf"/></container>')
        archive.writestr("package.opf", '<package><manifest><item id="a" href="c.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>')
        archive.writestr("c.xhtml", '<html><body><ol start="4"><li>Первый , тест .</li><li><p>Второй</p><ul><li>Пункт</li></ul></li></ol><p>Три<br/>Четыре</p></body></html>')
    run(EXTRACT, epub, "text", folder, "")
    data = json.loads((folder / "result.json").read_bytes())
    assert [p[0] for p in data["paragraphs"]] == [
        "4. Первый, тест.", "5. Второй", "• Пункт", "Три", "Четыре"], data


with tempfile.TemporaryDirectory() as work:
    check(Path(work))
print("PASS: PDF images, text layer and scans, CBZ, ZIP with .cbr extension, EPUB lists, breaks and punctuation")
