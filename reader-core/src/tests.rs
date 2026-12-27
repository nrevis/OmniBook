use super::*;

#[test]
fn markdown_ranges_cover_the_canonical_text_without_style_insertions() {
    let source = "\u{feff}# Лето 🌊\r\n\rОбычный текст\r- ...Тише\n  • Эхо\n> Цитата\n```rs\n# код\n```\n## Конец\n";
    let doc = Document::plain(source.as_bytes().to_vec(), false).unwrap();
    let paragraphs: Vec<_> = doc.paragraphs().collect();
    assert_eq!(
        paragraphs.iter().map(|p| p.role).collect::<Vec<_>>(),
        [
            Role::Heading,
            Role::Blank,
            Role::Text,
            Role::Text,
            Role::List,
            Role::Quote,
            Role::Code,
            Role::Code,
            Role::Code,
            Role::Heading,
        ]
    );
    let mut parts = vec![];
    for p in &paragraphs {
        assert_eq!(&doc.body[p.range.clone()], p.text);
        parts.push(p.text);
    }
    assert_eq!(doc.body, parts.join("\n"));
    assert_eq!(doc.chapters.len(), 2);
    assert_eq!(doc.chapters[0], ("Лето 🌊".into(), 0));
    assert_eq!(doc.chapters[1], ("Конец".into(), paragraphs[9].range.start));
    assert_eq!(paragraphs[4].text, "  • Эхо");
}

#[test]
fn legacy_decoding_and_caller_filter_precede_chapter_offsets() {
    let legacy = b"\xcf\xf0\xe8\xe2\xe5\xf2!\r\n\xc3\xeb\xe0\xe2\xe0 2";
    assert!(Document::plain(legacy.to_vec(), false).is_err());
    let doc = Document::plain_with(legacy.to_vec(), true, |line| {
        Cow::Borrowed(line.trim_end_matches('!'))
    })
    .unwrap();
    assert_eq!(doc.body, "Привет\nГлава 2");
    assert_eq!(doc.chapters[1], ("Глава 2".into(), "Привет\n".len()));
    assert_eq!(doc.paragraphs().next().unwrap().role, Role::Text);
    assert!(Document::plain(b"abc\0data".to_vec(), true).is_err());
    assert!(Document::plain(b"  \n".to_vec(), true).is_err());
    assert!(Document::plain(vec![b'x'; TEXT_LIMIT + 1], true).is_err());
}

#[test]
fn extractor_targets_images_and_roles_share_the_same_offsets() {
    let doc = Document::from_paragraphs(
        vec![
            ("Начало".into(), true, vec![]),
            (
                "- Стих [1]".into(),
                false,
                vec![
                    ("[1]".into(), "note".into()),
                    ("[2]".into(), "missing".into()),
                    ("[3]".into(), "invalid".into()),
                ],
            ),
            ("Строка\t42".into(), false, vec![]),
            ("Примечание".into(), false, vec![]),
        ],
        &HashMap::from([("note".into(), 3), ("invalid".into(), 99)]),
        vec![
            (2, "table-head".into()),
            (1, "verse".into()),
            (1, "duplicate".into()),
            (42, "code".into()),
        ],
        vec![
            (2, "data:image/png;base64,AA==".into(), "Рисунок".into()),
            (3, "https://example.invalid/abc".into(), "Ссылка".into()),
        ],
    )
    .unwrap()
    .with_info("metadata");
    let ps: Vec<_> = doc.paragraphs().collect();
    assert_eq!(ps[0].role, Role::Heading);
    assert_eq!(ps[1].role, Role::Verse);
    assert_eq!(ps[2].role, Role::Table);
    assert_eq!(
        doc.links,
        [(ps[1].range.start, "[1]".into(), ps[3].range.start)]
    );
    assert_eq!(doc.images.len(), 1);
    assert_eq!(doc.images[0].0, ps[2].range.start);
    assert_eq!(doc.info, "metadata");
}

#[test]
fn dialogue_and_scene_breaks_never_produce_a_hanging_indent() {
    for s in [
        "- ...",
        "- . . . Слышишь?",
        "* …",
        "- - -",
        "...",
        "…",
        "*. текст",
    ] {
        assert_eq!(list_prefix(s), None, "{s}");
    }
    for s in ["\t 12) абзац", "• абзац", "- абзац", "23.   абзац"] {
        assert_eq!(&s[list_prefix(s).unwrap()..], "абзац");
    }
}

#[test]
fn search_maps_length_changing_lowercase_and_combining_characters() {
    let text = "İ K 📖 Е\u{308}ж\nז ספר Е\u{308}Ж";
    let hits = search(text, " е\u{308}ж ", 20);
    assert_eq!(hits.len(), 2);
    assert_eq!(&text[hits[0].clone()], "Е\u{308}ж");
    assert_eq!(&text[hits[1].clone()], "Е\u{308}Ж");
    for (q, expected) in [("i", "İ"), ("\u{307}", "İ"), ("k", "K"), ("ספר", "ספר")] {
        assert_eq!(&text[search(text, q, 1)[0].clone()], expected);
    }
    assert!(search(text, " ", 10).is_empty());
    assert!(search(text, "ж", 0).is_empty());
    assert_eq!(search("АаАаАа", "аа", 2), [0..4, 4..8]);
}

#[test]
fn restore_prefers_nearest_context_including_overlaps_and_clamps_stale_offsets() {
    assert_eq!(restore_position("aaaa!", 3, "aaa"), 1);
    assert_eq!(restore_position("xxabc---abc", 7, "abc"), 8);
    assert_eq!(restore_position("xxabc---abc", 5, "abc"), 2);
    assert_eq!(restore_position("📖 книга", 2, "утрачено"), 0);
    assert_eq!(restore_position("📖", usize::MAX, ""), "📖".len());
    assert_eq!(restore_position("📖", usize::MAX, "📖"), 0);
}

#[test]
fn utf16_positions_and_quotes_round_trip_across_checkpoint_boundaries() {
    let text = "x".repeat(4095) + "📖 а\u{301}б\nעברית" + &"界".repeat(1800);
    let idx = TextIndex::new(text.clone());
    for (byte, ch) in text.char_indices().skip(4095).step_by(13) {
        let unit = text[..byte].encode_utf16().count();
        assert_eq!(idx.byte(unit + ch.len_utf16() - 1), byte);
        assert_eq!(idx.unit(byte + ch.len_utf8() - 1), unit);
    }
    let quote = search(&text, "עברית", 1).pop().unwrap();
    let from = idx.byte(idx.unit(quote.start));
    let to = idx.byte(idx.unit(quote.end));
    assert_eq!(&idx.text()[from..to], "עברית");
    assert_eq!(idx.byte(usize::MAX), text.len());
    assert_eq!(idx.unit(usize::MAX), text.encode_utf16().count());
}

#[test]
fn plain_and_markdown_keep_mixed_line_endings_and_real_intro_headings() {
    for s in [
        "a\rb\r",
        "a\r\nb\r\n",
        "a\nb\n",
        "a\n\r",
        "a\r\r\n",
        "a\rb\n\n",
    ] {
        let expected = s
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .lines()
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            Document::plain(s.as_bytes().to_vec(), true).unwrap().body,
            expected
        );
    }
    let source = "# Начало\n````rs\n```\n# внутри\n````\nЧАСТЬ 2";
    let doc = Document::plain(source.as_bytes().to_vec(), false).unwrap();
    assert_eq!(doc.chapters.len(), 2);
    assert_eq!(doc.paragraphs().next().unwrap().role, Role::Heading);
    assert_eq!(doc.paragraphs().nth(3).unwrap().role, Role::Code);
    let doc = doc.with_info("title").with_info(());
    assert_eq!(doc.chapters[1].0, "ЧАСТЬ 2");
}

#[test]
fn search_handles_long_prefixes_expansions_and_non_latin_case_pairs() {
    let text = "А".repeat(80_000) + "б\nStraße\nὈΔΥΣΣΕΎΣ\nΣΟΣ\n𐐀𐐨\nßß";
    for (query, expected) in [
        ("аааааб", "АААААб"),
        ("STRASSE", "Straße"),
        ("ὀδυσσεύς", "ὈΔΥΣΣΕΎΣ"),
        ("σος", "ΣΟΣ"),
        ("𐐨𐐀", "𐐀𐐨"),
    ] {
        let range = search(&text, query, 1).pop().unwrap();
        assert_eq!(&text[range], expected);
    }
    assert_eq!(search("ßß", "s", 10), [0..2, 2..4]);
    assert!(search("", "что-то", 10).is_empty());
}
