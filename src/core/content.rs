//! One canonical UTF-8 byte stream and chapter map for both readers.
use super::*;
use std::io::Read;

#[cfg(test)]
use omni_book_core::decode_text;
use omni_book_core::TEXT_LIMIT;

pub type ContentText = omni_book_core::Document<Info>;

pub fn read(
    b: &Book,
    file: &Path,
    dir: &Path,
    cached_pdf: impl FnOnce(&Path) -> Option<Data>,
) -> Result<ContentText, String> {
    read_with_media(b, file, dir, cached_pdf, false)
}

pub fn read_with_media(
    b: &Book,
    file: &Path,
    dir: &Path,
    cached_pdf: impl FnOnce(&Path) -> Option<Data>,
    illustrations: bool,
) -> Result<ContentText, String> {
    if b.only_text() {
        let mut bytes = Vec::new();
        fs::File::open(file)
            .and_then(|f| f.take(TEXT_LIMIT as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| format!("Не удалось прочитать книгу · {e}"))?;
        return omni_book_core::Document::plain_with(
            bytes,
            b.format() == "txt",
            omni_markdown::clean_chat_marks,
        )
        .map(|doc| doc.with_info(Info::default()));
    }
    let data = match b.format().as_str() {
        "pdf" => match cached_pdf(file) {
            Some(index) => index,
            None => helper(b, "text", dir)?,
        },
        "epub" | "fb2" => {
            use omni_book_core::formats::Mode;
            let mode = if illustrations {
                Mode::Illustrated
            } else {
                Mode::Text
            };
            catalog::read_native(b, file, dir, mode, false)?
        }
        _ => helper(b, "text", dir)?,
    };
    omni_book_core::Document::from_paragraphs(
        data.paragraphs,
        &data.targets,
        data.blocks,
        data.images,
    )
    .map(|doc| doc.with_info(data.info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_txt_and_utf8_have_identical_canonical_chapter_offsets() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Книга.TXT");
        let book = Book::new(path.clone());
        let legacy = b"\xc3\xeb\xe0\xe2\xe0 1\r\n\xce\xeb\xfc\xe3\xe0 \x97 \xb91!\r\xc3\xeb\xe0\xe2\xe0 2\r\n\xaf\xe6\xe0\xea \xb3 \xa8\xe6.";
        fs::write(&path, legacy).unwrap();
        let decoded = read(&book, &path, temp.path(), |_| None).unwrap();
        let standard = "Глава 1\nОльга — №1!\nГлава 2\nЇжак і Ёж.";
        assert_eq!(decoded.body, standard);
        assert_eq!(fs::read(&path).unwrap(), legacy);
        let at = standard.find("Глава 2").unwrap();
        assert_eq!(decoded.chapters[1], ("Глава 2".into(), at));
        assert_eq!(&decoded.body[at..], "Глава 2\nЇжак і Ёж.");
        fs::write(&path, standard).unwrap();
        let utf8 = read(&book, &path, temp.path(), |_| None).unwrap();
        assert_eq!(decoded.body, utf8.body);
        assert_eq!(decoded.chapters, utf8.chapters);
    }

    #[test]
    fn legacy_guess_rejects_binary_ambiguous_and_damaged_utf8() {
        for data in [
            &b"PK\x03\x04\xef\xf0\xe8\xe2\xe5\xf2"[..],
            b"abc\0def",
            b"caf\xe9",
            b"\xff\xff\xff",
            b"\x98\xef\xf0\xe8\xe2\xe5\xf2",
            b"\xef\xbb\xbf\xef\xf0\xe8\xe2\xe5\xf2",
            b"\xd0\x94\xd0\xb0\xff\xef\xf0\xe8",
        ] {
            assert!(decode_text(data.to_vec(), true).is_err());
        }
        assert!(decode_text(b"\xef\xf0\xe8\xe2\xe5\xf2".to_vec(), false).is_err());
    }

    #[test]
    fn markdown_and_unicode_remain_utf8_including_literal_replacement_character() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("sample.md");
        fs::write(&path, "\u{feff}# Лето 🌊\r\nСтрока �\n").unwrap();
        let data = read(&Book::new(path.clone()), &path, t.path(), |_| None).unwrap();
        assert_eq!(data.body, "# Лето 🌊\nСтрока �");
        assert_eq!(data.chapters, [("Лето 🌊".to_string(), 0)]);
    }
}
