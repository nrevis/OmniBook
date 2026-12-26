"""Decode local pages to pixels; never extract an archive into a directory."""
import io
import os
import re
import sys
import zipfile


def draw_page(src, dest, number, edge=2400):
    if src.suffix.lower() == ".pdf":
        import pypdfium2 as pdf
        try:
            with pdf.PdfDocument(str(src)) as doc:
                if not 0 <= number < len(doc):
                    raise SystemExit(13)
                item = doc[number]
                scale = min(4, edge / max(1, *item.get_size()))
                item.render(scale=scale).to_pil().save(dest)
                return len(doc), doc.get_metadata_dict()
        except pdf.PdfiumError as error:
            if error.err_code == pdf.raw.FPDF_ERR_PASSWORD:
                raise SystemExit(10) from error
            raise

    from PIL import Image, ImageOps
    # Some tools rename ZIP files to CBR, or RAR files to CBZ.
    if zipfile.is_zipfile(src):
        archive = zipfile.ZipFile
    else:
        import rarfile
        tar = os.path.join(os.environ["SystemRoot"], "System32", "tar.exe") if sys.platform == "win32" else "/usr/bin/tar"
        rarfile.BSDTAR_TOOL = tar
        if sys.platform == "darwin" and os.path.isfile("/opt/homebrew/bin/unar"):
            rarfile.UNAR_TOOL = "/opt/homebrew/bin/unar"
        archive = rarfile.RarFile
    try:
        with archive(src) as package:
            items = [i for i in package.infolist()
                     if i.filename.lower().endswith((".jpg", ".jpeg", ".png", ".webp", ".gif", ".bmp", ".tif", ".tiff", ".avif"))
                     and not any(p.startswith((".", "__MACOSX")) for p in i.filename.replace("\\", "/").split("/"))]
            items.sort(key=lambda i: [int(x) if x.isdecimal() and len(x) < 30 else x.casefold()
                                      for x in re.split(r"([0-9]{1,29})", i.filename)])
            if not items:
                raise SystemExit(12)
            if not 0 <= number < len(items):
                raise SystemExit(13)
            item = items[number]
            if item.file_size > 64 * 1024**2:
                raise SystemExit(14)
            if (item.flag_bits & 1 if archive is zipfile.ZipFile else item.needs_password()):
                raise SystemExit(10)
            with package.open(item) as stream:
                data = stream.read(64 * 1024**2 + 1)
    except Exception as error:
        if archive is not zipfile.ZipFile:
            if isinstance(error, rarfile.PasswordRequired):
                raise SystemExit(10) from error
            if isinstance(error, (rarfile.RarCannotExec, rarfile.RarExecError)):
                raise SystemExit(11) from error
        raise
    if len(data) > 64 * 1024**2:
        raise SystemExit(14)
    with Image.open(io.BytesIO(data)) as image:
        if image.width * image.height > 64_000_000:
            raise SystemExit(14)
        image.thumbnail((edge, edge))
        ImageOps.exif_transpose(image).convert("RGB").save(dest)
    return len(items), {}
