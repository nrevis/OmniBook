pub const TEXT_LIMIT: usize = 16 * 1024 * 1024;

/// Decode UTF-8 or, only for legacy TXT, unambiguous Windows-1251.
pub fn decode_text(bytes: Vec<u8>, txt: bool) -> Result<String, String> {
    if bytes.len() > TEXT_LIMIT {
        return Err("Текст больше 16 МБ".into());
    }
    // A single-byte codec can turn almost any file into nominal text. Keep
    // UTF-8 authoritative, reject binary input and never guess for Markdown.
    if bytes
        .iter()
        .any(|b| b.is_ascii_control() && !matches!(*b, b'\t' | b'\r' | b'\n' | 12))
    {
        return Err("Файл содержит двоичные данные".into());
    }
    let bad = match String::from_utf8(bytes) {
        Ok(text) => return Ok(text),
        Err(_) if !txt => return Err("Для Markdown нужен текст UTF-8".into()),
        Err(e) => e,
    };
    let bytes = bad.as_bytes();
    let invalid = "Не удалось распознать TXT. Сохраните книгу в UTF-8";
    if bytes.starts_with(b"\xef\xbb\xbf")
        || bytes.starts_with(b"\xff\xfe")
        || bytes.starts_with(b"\xfe\xff")
        || bytes.contains(&0x98)
    {
        return Err(invalid.into());
    }
    let cyrillic = |c: char| ('\u{0400}'..='\u{04ff}').contains(&c) && c.is_alphabetic();
    // Do not reinterpret a UTF-8 Russian book because of a damaged byte.
    let prefix = &bytes[..bad.utf8_error().valid_up_to()];
    if std::str::from_utf8(prefix)
        .is_ok_and(|s| s.chars().filter(|&c| cyrillic(c)).take(2).count() == 2)
    {
        return Err(invalid.into());
    }
    let text = encoding_rs::WINDOWS_1251
        .decode_without_bom_handling_and_without_replacement(bytes)
        .ok_or(invalid)?;
    let word = text.split(|c| !cyrillic(c)).any(|part| {
        let Some(first) = part.chars().next() else {
            return false;
        };
        part.chars().any(|c| c != first)
            && part.contains([
                'а', 'е', 'ё', 'и', 'о', 'у', 'ы', 'э', 'ю', 'я', 'і', 'ї', 'є', 'ў', 'А', 'Е',
                'Ё', 'И', 'О', 'У', 'Ы', 'Э', 'Ю', 'Я', 'І', 'Ї', 'Є', 'Ў',
            ])
    });
    if !word {
        return Err(invalid.into());
    }
    Ok(text.into_owned())
}
