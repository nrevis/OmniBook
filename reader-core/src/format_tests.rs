use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::{Cursor, Write};
use zip::{write::SimpleFileOptions, ZipWriter};

fn picture() -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(24, 43)
        .write_to(&mut buffer, image::ImageFormat::Png)
        .unwrap();
    buffer.into_inner()
}

fn document(book: Extracted) -> crate::Document {
    crate::Document::from_paragraphs(book.paragraphs, &book.targets, book.blocks, book.images)
        .unwrap()
}

#[test]
fn legacy_fb2_namespaces_cover_notes_and_visible_dialogue_keep_offsets() {
    let source = format!(
        r##"<?xml version="1.0" encoding="windows-1251"?>
        <FictionBook xmlns="urn:fb2" xmlns:x="http://www.w3.org/1999/xlink">
        <description><title-info><author><first-name>Мира</first-name><last-name>Белая</last-name></author>
        <book-title>Тихий залив</book-title><sequence name="Волны" number="2"/>
        <coverpage><image x:href="#sea"/></coverpage><lang>ru</lang></title-info>
        <publish-info><publisher>Море</publisher><year>2025</year></publish-info></description>
        <body><section><title><p>Утро</p><p>в лесу</p></title>
        <p>— . . .Можно ?</p><p>Зелёный <style name="em">лес</style></p><p>.</p>
        <image x:href="#sea" alt="Хвоя"/><image x:href="file:///ignored"/>
        <poem><stanza><v>Строка 1</v><v>Строка 2</v></stanza></poem>
        <cite><p>Цитата</p><text-author>Автор</text-author></cite>
        <p><code>abc
  def</code></p><table><tr><td>Раз</td><td>Два</td></tr></table>
        <p>Сноска <a x:href="#note">1</a></p></section></body>
        <body name="notes"><section id="note"><p>Здесь.</p></section></body>
        <binary id="sea" content-type="image/png">
        {}
        </binary></FictionBook>"##,
        STANDARD.encode(picture())
    );
    let bytes = WINDOWS_1251.encode(&source).0.into_owned();
    let info = fb2(bytes.clone(), Mode::Metadata).unwrap();
    assert_eq!(info.title, "Тихий залив");
    assert_eq!(info.author, "Мира Белая");
    assert_eq!(info.series, "Волны");
    assert_eq!(info.number, "2");
    assert_eq!(info.publisher, "Море");
    assert_eq!(info.year, "2025");
    assert_eq!(info.language, "ru");
    assert!(info.paragraphs.is_empty());
    assert!(info.cover.unwrap().starts_with(b"\x89PNG"));
    let plain = document(fb2(bytes.clone(), Mode::Text).unwrap());
    let rich = document(fb2(bytes, Mode::Illustrated).unwrap());
    assert_eq!(rich.body, "Утро в лесу\n— ...Можно?\nЗелёный лес.\nСтрока 1\nСтрока 2\nЦитата\nАвтор\nabc\n  def\nРаз │ Два\nСноска 1\nЗдесь.");
    assert_eq!(rich.body, plain.body);
    assert_eq!(rich.links, plain.links);
    assert_eq!(rich.blocks, plain.blocks);
    assert_eq!(rich.chapters, [("Утро в лесу".into(), 0)]);
    assert_eq!(&rich.body[rich.links[0].2..], "Здесь.");
    assert_eq!(rich.images.len(), 1);
    assert_eq!(rich.images[0].0, rich.body.find("Строка 1").unwrap());
    assert_eq!(rich.images[0].2, "Хвоя");
    assert!(plain.images.is_empty());
}

fn package(chapter: &str) -> Cursor<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, data: &[u8]| {
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(data).unwrap();
    };
    add(
        "META-INF/container.xml",
        br#"<container><rootfile full-path="OPS/root.opf"/></container>"#,
    );
    add(
        "OPS/root.opf",
        r#"<package xmlns:dc="urn:dc"><metadata><dc:title>Море</dc:title>
        <dc:creator>М. Белая</dc:creator><meta property="belongs-to-collection">Волны</meta>
        <meta property="group-position">3</meta></metadata>
        <manifest><item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
        <item id="a" href="Pages/a%20one.xhtml" media-type="application/xhtml+xml"/>
        <item id="c" properties="cover-image" href="Рисунок.png" media-type="image/png"/></manifest>
        <spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#
            .as_bytes(),
    );
    add("OPS/b.xhtml", r#"<html><head><title>Примечания</title></head><body><p id="note">Здесь.</p></body></html>"#.as_bytes());
    add("OPS/Pages/a one.xhtml", chapter.as_bytes());
    add("OPS/Рисунок.png", &picture());
    zip.finish().unwrap()
}

#[test]
fn epub_spine_relative_paths_hidden_elements_and_legacy_positions() {
    let xml = r##"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "http://example.invalid">
        <html><head><title>Скрыто</title></head><body><h1>Путь</h1>
        <p>…</p><p>...</p><p>. . .</p><p>— …Можно?</p>
        <section class="book-poetry"><p>Тает&nbsp;лёд<br/>Звенит вода</p></section>
        <blockquote>Море <i>рядом</i><p>И <a href="../b.xhtml#n%6Fte">север</a>.</p></blockquote>
        <table><tr><th>Направление</th><th>Цель</th></tr>
          <tr><td>Север</td><td><p>Лёд</p><p>Вода</p></td></tr></table>
        <ol reversed=""><li>Обратно</li><li value="8"><p>Мост</p><ul><li>Лес</li></ul></li></ol>
        <svg><image href="../Рисунок.png"/></svg><img src="https://invalid.invalid/pic.png"/>
        <img src="../../../Рисунок.png"/><img src="file:///ignored"/>
        <figure><img src="../Рисунок.png" alt="Ёлка"/><figcaption>Рисунок 1</figcaption></figure>
        <p>Тихо<script>hidden</script><style>hidden</style>!</p>
        </body></html>"##;
    let input = package(xml);
    let rich = epub::package(input.clone(), Mode::Illustrated).unwrap();
    assert_eq!(rich.title, "Море");
    assert_eq!(rich.author, "М. Белая");
    assert_eq!(rich.series, "Волны");
    assert_eq!(rich.number, "3");
    assert!(rich.cover.as_ref().unwrap().starts_with(b"\x89PNG"));
    let doc = document(rich);
    let plain = document(epub::package(input, Mode::Text).unwrap());
    assert_eq!(doc.body, "Путь\n…\n...\n...\n— …Можно?\nТает лёд\nЗвенит вода\nМоре рядом\nИ север.\nНаправление │ Цель\nСевер │ Лёд Вода\n2. Обратно\n8. Мост\n• Лес\nРисунок 1\nТихо!\nПримечания\nЗдесь.");
    assert_eq!(doc.body, plain.body);
    assert_eq!(doc.chapters, plain.chapters);
    assert_eq!(doc.chapters[1].1, doc.body.find("Примечания").unwrap());
    assert_eq!(doc.links, plain.links);
    assert_eq!(&doc.body[doc.links[0].2..], "Здесь.");
    assert_eq!(
        doc.blocks
            .iter()
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>(),
        [
            "verse",
            "verse",
            "quote",
            "quote",
            "table-head",
            "table",
            "list",
            "list",
            "list"
        ]
    );
    assert_eq!(doc.images.len(), 1);
    assert_eq!(doc.images[0].0, doc.body.find("Рисунок 1").unwrap());
    assert_eq!(doc.images[0].2, "Ёлка");
}

#[test]
fn restricted_paths_entities_nesting_and_image_count() {
    for name in [
        "file:///etc/passwd",
        "https://invalid/a",
        "/abs",
        "//host",
        "%2Fabs",
        "%2E%2E/../bad",
        "C%3a/file",
        "..%5Cfile",
        "test%00.png",
    ] {
        assert!(epub::reference("a/b.xhtml", name).is_none(), "{name}");
    }
    let hostile = "<!DOCTYPE book [<!ENTITY x SYSTEM 'file:///ignored'>]><book>&x;</book>";
    assert!(fb2(hostile.as_bytes().to_vec(), Mode::Text).is_err());
    let utf16 = std::iter::once(0xfeff)
        .chain(hostile.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    assert!(fb2(utf16, Mode::Text).is_err());
    let nested = format!(
        "<html><body>{}text{}</body></html>",
        "<div>".repeat(85),
        "</div>".repeat(85)
    );
    assert!(epub::package(package(&nested), Mode::Text).is_err());
    let photos = format!(
        "<html><body>{}<p>Текст</p></body></html>",
        r#"<img src="../Рисунок.png"/>"#.repeat(40)
    );
    let out = epub::package(package(&photos), Mode::Illustrated).unwrap();
    assert_eq!(out.images.len(), 30);
    assert_eq!(out.paragraphs[0].0, "Текст");
}
