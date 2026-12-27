//! MTEXT 본문에서 서식 코드를 걷어 내고 문자와 줄바꿈만 남긴다.

/// `\P`는 줄바꿈, `\~`는 비분리 공백, `\{` `\}` `\\`는 글자 그대로다. 글꼴·높이·색 등의 서식과 묶음 괄호는 버린다.
pub fn plain_text(raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw.chars();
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

#[cfg(test)]
mod tests {
    use super::plain_text;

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
