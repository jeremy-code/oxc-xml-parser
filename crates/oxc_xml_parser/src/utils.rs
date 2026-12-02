/// [XML whitespace](https://www.w3.org/TR/xml/#NT-S) excludes `\x0C` unlike
/// `is_ascii_whitespace`.
#[inline]
pub const fn is_whitespace_char(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

/// [NameStartChar](https://www.w3.org/TR/xml/#NT-NameStartChar)
/// https://github.com/tafia/quick-xml/blob/0d9c63625c4ba13fd2fea253c7f9e20d0c6226a6/src/se/mod.rs#L515
#[inline]
pub const fn is_name_start_char(c: char) -> bool {
    matches!(c,
        ':' | 'A'..='Z' | '_' | 'a'..='z' |
        '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}' |
        '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' |
        '\u{200C}'..='\u{200D}' | '\u{2070}'..='\u{218F}' |
        '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}' |
        '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' |
        '\u{10000}'..='\u{EFFFF}'
    )
}

/// [NameChar](https://www.w3.org/TR/xml/#NT-NameChar)
#[inline]
pub const fn is_name_char(c: char) -> bool {
    is_name_start_char(c)
        || matches!(c, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

/// The first offset >= `at` that is not [XML whitespace](is_whitespace_char), or the end of `bytes`.
#[inline]
pub fn skip_whitespace(bytes: &[u8], at: usize) -> usize {
    at + bytes.get(at..).unwrap_or_default().iter().take_while(|&&b| is_whitespace_char(b)).count()
}
