//! `dxf` 크레이트에 넘기기 전의 텍스트 DXF 손질.
//!
//! 크레이트의 한계를 우회한다.
//! - HATCH를 알리지 않고 버린다. 경계를 직접 읽고 같은 자리에 표식 SHAPE를 남겨 레이어·블록·순서를 지킨다.
//! - R2007 이전 파일의 문자열에서 `\`로 시작하는 끝부분을 잃고, UTF-8로 적힌 한글을 깨뜨린다. 해당 글자를
//!   크레이트가 이해하는 `\U+XXXX`로 바꾼다.
//! - 제어 문자 표기가 아닌 `^`를 버린다. 공차 표기(`\S+0.1^-0.2;`)에 쓰이므로 `^ `로 바꾼다.

use super::hatch::{Hatch, Pair};
use std::borrow::Cow;

/// 표식 SHAPE의 이름. 크기 필드에 [`Source::hatches`]의 번호를 담는다.
pub const HATCH_MARKER: &str = "DODOCAD:HATCH";

pub struct Source<'a> {
    pub data: Cow<'a, [u8]>,
    /// 해석하지 못한 HATCH는 `None`.
    pub hatches: Vec<Option<Hatch>>,
}

/// 줄 하나와 다음 위치. 줄바꿈 문자는 뺀다.
fn line(data: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let rest = data.get(at..).filter(|r| !r.is_empty())?;
    let n = rest.iter().position(|&b| b == b'\n');
    let text = &rest[..n.unwrap_or(rest.len())];
    Some((text.strip_suffix(b"\r").unwrap_or(text), at + n.map_or(rest.len(), |n| n + 1)))
}

fn pair(data: &[u8], at: usize) -> Option<(Pair<'_>, usize)> {
    let (code, at) = line(data, at)?;
    let code = std::str::from_utf8(code).ok()?.trim_start_matches('\u{FEFF}').trim().parse().ok()?;
    let (value, at) = line(data, at)?;
    Some(((code, value), at))
}

fn is_escape(rest: &[u8]) -> bool {
    rest.strip_prefix(b"\\U+").and_then(|h| h.get(..4)).is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))
}

/// 크레이트의 이스케이프 해석을 거치면 원래 문자열이 되도록 바꾼다.
fn escape(value: &[u8], out: &mut Vec<u8>) {
    let unicode = |c: u32, out: &mut Vec<u8>| out.extend_from_slice(format!("\\U+{c:04X}").as_bytes());
    let text = std::str::from_utf8(value).ok().filter(|t| !t.is_ascii());
    if let Some(text) = text {
        for (i, c) in text.char_indices() {
            match c {
                '\\' if !is_escape(&value[i..]) => unicode(0x5C, out),
                c if c.is_ascii() => out.push(c as u8),
                // 네 자리 표기로는 기본 평면만 적을 수 있다.
                c => unicode(if c as u32 <= 0xFFFF { c as u32 } else { 0xFFFD }, out),
            }
        }
        return;
    }
    for (i, &b) in value.iter().enumerate() {
        if b == b'\\' && !is_escape(&value[i..]) { unicode(0x5C, out) } else { out.push(b) }
    }
}

/// 제어 문자 표기(`^I`, `^J`, `^ ` 등)가 아닌 `^`를 글자 그대로 남긴다.
fn keep_carets(value: &[u8]) -> Cow<'_, [u8]> {
    if !value.contains(&b'^') {
        return value.into();
    }
    let mut out = vec![];
    let mut control = false;
    for (i, &b) in value.iter().enumerate() {
        out.push(b);
        control = b == b'^' && !control;
        if control && !value.get(i + 1).is_some_and(|n| matches!(n, b' ' | b'@'..=b'_')) {
            out.push(b' ');
            control = false;
        }
    }
    out.into()
}

pub fn prepare(data: &[u8]) -> Source<'_> {
    let interesting =
        data.iter().any(|b| matches!(b, b'\\' | b'^') || !b.is_ascii()) || data.windows(5).any(|w| w == b"HATCH");
    if !interesting {
        return Source { data: data.into(), hatches: vec![] };
    }
    let mut out = Vec::with_capacity(data.len() + data.len() / 8);
    let mut hatches = vec![];
    let mut legacy = true;
    let mut variable: &[u8] = b"";
    let mut at = 0;
    let emit = |out: &mut Vec<u8>, code: i32, value: &[u8], legacy: bool| {
        out.extend_from_slice(format!("{code}\n").as_bytes());
        // 숫자 값에는 바꿀 글자가 없으므로 코드별로 가리지 않아도 된다.
        let value = keep_carets(value);
        if legacy {
            escape(&value, out)
        } else {
            out.extend_from_slice(&value)
        }
        out.push(b'\n');
    };
    while let Some(((code, value), next)) = pair(data, at) {
        at = next;
        match code {
            9 => variable = value.trim_ascii(),
            // 크레이트는 R2007(AC1021)부터 UTF-8로 읽고 `\U+`를 해석하지 않는다.
            1 if variable == b"$ACADVER" => {
                legacy = value.trim_ascii() < &b"AC1021"[..];
                variable = b"";
            }
            0 => variable = b"",
            _ => {}
        }
        if code != 0 || value.trim_ascii() != b"HATCH" {
            emit(&mut out, code, value, legacy);
            continue;
        }
        let mut body = vec![];
        while let Some((p, next)) = pair(data, at).filter(|(p, _)| p.0 != 0) {
            body.push(p);
            at = next;
        }
        emit(&mut out, 0, b"SHAPE", legacy);
        // 레이어와 도면 공간 여부는 크레이트가 다른 엔티티와 똑같이 해석하게 둔다.
        for &(code, value) in body.iter().take_while(|p| p.0 != 91).filter(|p| matches!(p.0, 8 | 67)) {
            emit(&mut out, code, value, legacy);
        }
        emit(&mut out, 2, HATCH_MARKER.as_bytes(), legacy);
        emit(&mut out, 40, hatches.len().to_string().as_bytes(), legacy);
        hatches.push(Hatch::parse(&body));
    }
    // 쌍으로 읽을 수 없는 나머지는 그대로 넘겨 크레이트가 오류를 판정하게 한다.
    out.extend_from_slice(&data[at..]);
    Source { data: out.into(), hatches }
}
