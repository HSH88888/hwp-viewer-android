//! 서식 값 다루기 — 색, 테두리 굵기, 글꼴 계열 판별.

/// `0xRRGGBB` 를 `#rrggbb` 로.
pub fn hex(color: u32) -> String {
    format!("#{:06x}", color & 0x00FF_FFFF)
}

/// HWP COLORREF(0x00bbggrr) 를 `0xRRGGBB` 로.
pub fn colorref_rgb(value: u32) -> u32 {
    let r = value & 0xFF;
    let g = (value >> 8) & 0xFF;
    let b = (value >> 16) & 0xFF;
    (r << 16) | (g << 8) | b
}

/// `#rrggbb` 또는 `#aarrggbb` 를 `0xRRGGBB` 로.
pub fn parse_hex(value: &str) -> Option<u32> {
    let text = value.trim().trim_start_matches('#');
    let text = if text.len() == 8 { &text[2..] } else { text };
    if text.len() != 6 {
        return None;
    }
    u32::from_str_radix(text, 16).ok().map(|v| v & 0x00FF_FFFF)
}

/// HWP 테두리 굵기 코드(0.1mm ~ 5.0mm) → mm.
pub fn border_width_mm(code: u8) -> f32 {
    const WIDTHS: [f32; 16] = [
        0.1, 0.12, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.7, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0,
    ];
    WIDTHS.get(code as usize).copied().unwrap_or(0.12)
}

/// `0.12 mm` 같은 글자를 mm 값으로.
pub fn parse_width_mm(value: &str) -> f32 {
    let number: String = value
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    number.parse::<f32>().unwrap_or(0.12)
}

/// HWP 선 종류 코드 → 우리 코드(1 실선, 2 긴점선, 3 점선, 4 일점쇄선, 5 이점쇄선, 6 이중선).
/// HWP 는 0 이 실선이고 255 가 "없음"입니다.
pub fn border_kind_from_hwp(code: u8) -> u8 {
    match code {
        0 => 1,
        1 => 2,
        2 => 3,
        3 => 4,
        4 => 5,
        7 | 8 | 9 | 10 => 6,
        255 => 0,
        _ => 1,
    }
}

/// HWPX 선 종류 이름 → 우리 코드.
pub fn border_kind_from_hwpx(name: &str) -> u8 {
    match name {
        "NONE" => 0,
        "DASH" => 2,
        "DOT" => 3,
        "DASH_DOT" => 4,
        "DASH_DOT_DOT" => 5,
        "DOUBLE" | "DOUBLE_SLIM" | "SLIM_THICK" | "THICK_SLIM" | "SLIM_THICK_SLIM" => 6,
        _ => 1,
    }
}

/// 우리 코드 → HWPX 선 종류 이름.
pub fn border_kind_to_hwpx(kind: u8) -> &'static str {
    match kind {
        0 => "NONE",
        2 => "DASH",
        3 => "DOT",
        4 => "DASH_DOT",
        5 => "DASH_DOT_DOT",
        6 => "DOUBLE",
        _ => "SOLID",
    }
}

/// 글꼴 이름으로 고딕(산세리프) 계열인지 판단합니다.
pub fn is_sans_font(name: &str) -> bool {
    let lower = name.to_lowercase();
    const SANS: [&str; 18] = [
        "고딕", "돋움", "굴림", "맑은", "헤드라인", "sans", "arial", "helvetica", "verdana",
        "tahoma", "noto sans", "nanumgothic", "나눔고딕", "malgun", "dotum", "gulim", "droid sans",
        "segoe",
    ];
    const SERIF: [&str; 14] = [
        "바탕", "명조", "궁서", "신명", "함초롬바탕", "serif", "times", "garamond", "georgia",
        "batang", "myungjo", "myeongjo", "nanummyeongjo", "나눔명조",
    ];
    if SERIF.iter().any(|key| lower.contains(key)) {
        return false;
    }
    SANS.iter().any(|key| lower.contains(key))
}

/// HWPX typeInfo 의 familyType.
pub fn is_sans_family(family: &str) -> bool {
    matches!(family, "FCAT_GOTHIC" | "FCAT_SSERIF")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(hex(0xFF0000), "#ff0000");
        // COLORREF 0x00bbggrr → RGB
        assert_eq!(colorref_rgb(0x0000FF), 0xFF0000);
        assert_eq!(colorref_rgb(0x808080), 0x808080);
        assert_eq!(parse_hex("#123456"), Some(0x123456));
        assert_eq!(parse_hex("#ff123456"), Some(0x123456));
        assert_eq!(parse_hex("123456"), Some(0x123456));
    }

    #[test]
    fn widths_and_kinds() {
        assert_eq!(border_width_mm(1), 0.12);
        assert_eq!(border_width_mm(3), 0.2);
        assert_eq!(parse_width_mm("0.3 mm"), 0.3);
        assert_eq!(border_kind_from_hwp(0), 1);
        assert_eq!(border_kind_from_hwp(255), 0);
        assert_eq!(border_kind_from_hwpx("NONE"), 0);
        assert_eq!(border_kind_from_hwpx("SOLID"), 1);
    }

    #[test]
    fn font_families() {
        assert!(is_sans_font("맑은 고딕"));
        assert!(is_sans_font("돋움"));
        assert!(!is_sans_font("바탕"));
        assert!(!is_sans_font("함초롬바탕"));
        assert!(is_sans_family("FCAT_GOTHIC"));
        assert!(!is_sans_family("FCAT_MYUNGJO"));
    }
}
