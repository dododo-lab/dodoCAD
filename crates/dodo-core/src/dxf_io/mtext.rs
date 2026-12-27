//! MTEXT 본문에서 서식 코드를 걷어 내고 문자와 줄바꿈만 남긴다.

/// `\P`는 줄바꿈, `\~`는 비분리 공백, `\{` `\}` `\\`는 글자 그대로다. 글꼴·높이·색 등의 서식과 묶음 괄호는 버린다.
pub fn plain_text(raw: &str) -> String {
    let decoded = decode_mif_escapes(raw);
    let mut out = String::new();
    let mut rest = decoded.chars();
    while let Some(c) = rest.next() {
        match c {
            '{' | '}' | '\r' => {}
            '\t' => out.push(' '),
            '\\' => match rest.next() {
                Some('P' | 'X' | 'N') => out.push('\n'),
                Some('~') => out.push('\u{A0}'),
                Some(c @ ('\\' | '{' | '}')) => out.push(c),
                Some('L' | 'l' | 'O' | 'o' | 'K' | 'k') => {}
                Some('f' | 'F' | 'H' | 'C' | 'c' | 'W' | 'A' | 'T' | 'Q' | 'p') => {
                    argument(&mut rest);
                }
                // 분수·공차는 서식만 버리고 위아래 문자를 남긴다.
                Some('S') => {
                    out.extend(
                        argument(&mut rest).trim_end().chars().map(|c| if matches!(c, '^' | '#') { '/' } else { c }),
                    );
                }
                Some('U') => match unicode(rest.as_str()) {
                    Some(c) => {
                        out.push(c);
                        rest.nth(4);
                    }
                    None => out.push_str("\\U"),
                },
                Some(c) => out.extend(['\\', c]),
                None => out.push('\\'),
            },
            c => out.push(c),
        }
    }
    out
}

/// `;`까지의 인자를 소비해 돌려준다. `;`가 없으면 본문을 잃지 않도록 아무것도 소비하지 않는다.
fn argument<'a>(rest: &mut std::str::Chars<'a>) -> &'a str {
    let text = rest.as_str();
    let Some((argument, tail)) = text.split_once(';') else { return "" };
    *rest = tail.chars();
    argument
}

/// `U` 뒤에 오는 `+XXXX`.
fn unicode(rest: &str) -> Option<char> {
    let hex = rest.strip_prefix('+')?.get(..4)?;
    char::from_u32(u32::from_str_radix(hex, 16).ok()?)
}

/// `%%c` 같은 제어 코드와 `\U+XXXX` / `\M+nXXXX`를 글자로 바꾼다.
pub(crate) fn plain_line(raw: &str) -> String {
    let decoded = decode_mif_escapes(raw);
    let mut out = String::new();
    let mut rest = decoded.as_str();
    while let Some(i) = rest.find("%%") {
        out.push_str(&rest[..i]);
        rest = &rest[i + 2..];
        let Some(code) = rest.chars().next() else {
            out.push_str("%%");
            break;
        };
        match code.to_ascii_lowercase() {
            'c' => out.push('Ø'),
            'd' => out.push('°'),
            'p' => out.push('±'),
            '%' => out.push('%'),
            // 밑줄·윗줄·취소선은 서식이다.
            'u' | 'o' | 'k' => {}
            _ => {
                out.push_str("%%");
                continue;
            }
        }
        rest = &rest[code.len_utf8()..];
    }
    out.push_str(rest);
    let mut pos = 0;
    while pos + 7 <= out.len() {
        let slice = &out[pos..];
        let Some(rel) = slice.find('\\') else { break };
        let at = pos + rel;
        let is_unicode = out.get(at..at + 3).is_some_and(|p| p.eq_ignore_ascii_case("\\U+"));
        if is_unicode
            && let Some(c) =
                out.get(at + 3..at + 7).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32)
        {
            let mut buf = [0; 4];
            let ch = c.encode_utf8(&mut buf);
            out.replace_range(at..at + 7, ch);
            pos = at + ch.len();
        } else {
            let next = out[at..].chars().next().map_or(1, char::len_utf8);
            pos = at + next;
        }
    }
    out
}

/// 구버전 AutoCAD의 MIF 이스케이프(`\M+nXXXX`)를 UTF-8 문자열로 푼다.
/// AutoCAD 표준: 1=Shift_JIS(932), 2=Big5(950), 3=Wansung/CP949(949), 4=Johab(1361), 5=GBK(936).
pub(crate) fn decode_mif_escapes(raw: &str) -> String {
    if !raw.contains("\\M+") && !raw.contains("\\m+") {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 8 <= bytes.len()
            && bytes[i] == b'\\'
            && matches!(bytes[i + 1], b'M' | b'm')
            && bytes[i + 2] == b'+'
            && let Some(enc) = match bytes[i + 3] {
                b'1' => Some(encoding_rs::SHIFT_JIS),
                b'2' => Some(encoding_rs::BIG5),
                b'3' => Some(encoding_rs::EUC_KR),
                b'5' => Some(encoding_rs::GBK),
                _ => None,
            }
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 4..i + 8])
            && let Ok(code) = u16::from_str_radix(hex, 16)
        {
            let pair = code.to_be_bytes();
            let (text, _, _) = enc.decode(&pair);
            out.push_str(&text);
            i += 8;
            continue;
        }
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{decode_mif_escapes, plain_text};

    #[test]
    fn decodes_mif_korean_escapes() {
        // AutoCAD MIF 표준: \M+3 = Wansung/CP949 ("가"=0xB0A1, "나"=0xB3AA), \M+5 = GBK ("件"=0xBCFE)
        assert_eq!(decode_mif_escapes(r"\M+3B0A1\M+3B3AA"), "가나");
        assert_eq!(decode_mif_escapes(r"\M+5BCFE"), "件");
        assert_eq!(plain_text(r"배관 \M+3B0A1\P다음"), "배관 가\n다음");
        assert_eq!(decode_mif_escapes(r"\M+3ZZZZ"), r"\M+3ZZZZ");
    }

    #[test]
    fn strips_formatting_only() {
        for (raw, plain) in [
            (r"첫 줄\P둘째 줄", "첫 줄\n둘째 줄"),
            (r"{\fMalgun Gothic|b0|i0|c129|p50;재질 {\H2.5x;SS\~400}}\P\C1;적색", "재질 SS\u{A0}400\n적색"),
            (r"\A1;\W0.8;집합 \{a\\b\} \Lx\l", r"집합 {a\b} x"),
            (r"\pxqc;가운데 \S1/2; \S+0.1^-0.2;", "가운데 1/2 +0.1/-0.2"),
            (r"\U+D55C\U+AE00 \U+12", "한글 \\U+12"),
            (r"끝\", "끝\\"),
            (r"\Hello", "ello"),
        ] {
            assert_eq!(plain_text(raw), plain, "{raw}");
        }
    }
}
