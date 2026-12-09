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

/// 글자 모양 속성(UINT32, 한글 문서 파일 형식 5.0 표 35)에서 뽑은 서식.
///
/// ```text
/// bit 0        기울임
/// bit 1        진하게
/// bit 2~3      밑줄 종류 (0 없음 · 1 글자 아래 · 2 글자 가운데 · 3 글자 위)
/// bit 4~7      밑줄 모양
/// bit 8~10     외곽선 종류
/// bit 11~12    그림자 종류
/// bit 13       양각 · bit 14 음각 · bit 15 위첨자 · bit 16 아래첨자
/// bit 18~20    취소선 여부 (0 없음)
/// bit 21~24    강조점 종류
/// bit 26~29    취소선 모양
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CharAttr {
    pub italic: bool,
    pub bold: bool,
    /// 밑줄 종류 0~3 (0 이면 밑줄 없음).
    pub underline: u8,
    pub outline: u8,
    pub shadow: u8,
    pub emboss: bool,
    pub engrave: bool,
    pub superscript: bool,
    pub subscript: bool,
    /// 취소선 종류 0~7 (0 이면 취소선 없음).
    pub strike: u8,
    pub emphasis: u8,
    pub strike_shape: u8,
}

impl CharAttr {
    /// 속성 4바이트를 스펙의 비트 자리대로 풉니다.
    pub fn from_bits(attr: u32) -> CharAttr {
        CharAttr {
            italic: attr & 0x1 != 0,
            bold: (attr >> 1) & 0x1 != 0,
            underline: ((attr >> 2) & 0x3) as u8,
            outline: ((attr >> 8) & 0x7) as u8,
            shadow: ((attr >> 11) & 0x3) as u8,
            emboss: (attr >> 13) & 0x1 != 0,
            engrave: (attr >> 14) & 0x1 != 0,
            superscript: (attr >> 15) & 0x1 != 0,
            subscript: (attr >> 16) & 0x1 != 0,
            strike: ((attr >> 18) & 0x7) as u8,
            emphasis: ((attr >> 21) & 0xF) as u8,
            strike_shape: ((attr >> 26) & 0xF) as u8,
        }
    }

    /// 밑줄이 그려지는가 — 종류가 0(없음)일 때만 안 그립니다.
    pub fn has_underline(&self) -> bool {
        self.underline != 0
    }

    /// 취소선이 그려지는가.
    pub fn has_strike(&self) -> bool {
        self.strike != 0
    }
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

    /// 표 35 의 비트 자리 — 흔한 본문 모양(속성 0)은 밑줄도 취소선도 없어야 합니다.
    #[test]
    fn plain_attribute_has_no_lines() {
        let attr = CharAttr::from_bits(0);
        assert!(!attr.has_underline());
        assert!(!attr.has_strike());
        assert!(!attr.bold);
        assert!(!attr.italic);
    }

    #[test]
    fn bold_and_italic_are_bits_1_and_0() {
        assert!(CharAttr::from_bits(0x1).italic);
        assert!(CharAttr::from_bits(0x2).bold);
        assert!(CharAttr::from_bits(0x3).italic && CharAttr::from_bits(0x3).bold);
    }

    /// 밑줄은 bit 2~3 의 종류가 0 이 아닐 때만: 1(아래) · 2(가운데) · 3(위).
    #[test]
    fn underline_only_from_type_bits() {
        assert!(CharAttr::from_bits(0b0000_0100).has_underline());
        assert!(CharAttr::from_bits(0b0000_1000).has_underline());
        assert!(CharAttr::from_bits(0b0000_1100).has_underline());
        assert_eq!(CharAttr::from_bits(0b0000_1100).underline, 3);
        // 밑줄 모양(bit 4~7)·외곽선(bit 8~10)만으로는 밑줄이 생기지 않습니다.
        assert!(!CharAttr::from_bits(0b1111_0000).has_underline());
        assert!(!CharAttr::from_bits(0b0111_0000_0000).has_underline());
    }

    /// 취소선은 bit 18~20 이 0 이 아닐 때만.
    #[test]
    fn strike_only_from_bits_18_to_20() {
        assert!(CharAttr::from_bits(1 << 18).has_strike());
        assert!(CharAttr::from_bits(0b111 << 18).has_strike());
        assert!(!CharAttr::from_bits(1 << 17).has_strike());
        assert!(!CharAttr::from_bits(1 << 21).has_strike());
        // 외곽선·그림자·양각·음각·첨자가 취소선으로 읽하면 안 됩니다.
        for bit in 8..=16 {
            assert!(!CharAttr::from_bits(1 << bit).has_strike(), "bit {bit}");
            assert!(!CharAttr::from_bits(1 << bit).has_underline(), "bit {bit}");
        }
    }

    #[test]
    fn other_flags_are_read_from_their_own_bits() {
        let attr = CharAttr::from_bits((3 << 8) | (2 << 11) | (1 << 13) | (1 << 14) | (1 << 15) | (1 << 16));
        assert_eq!(attr.outline, 3);
        assert_eq!(attr.shadow, 2);
        assert!(attr.emboss && attr.engrave);
        assert!(attr.superscript && attr.subscript);
    }

    /// 실제 문서에서 본 값 — 회칙의 취소선 모양(속성 0x0008_0000)은 취소선 2(글자 가운데).
    #[test]
    fn real_world_attribute() {
        let attr = CharAttr::from_bits(0x0008_0000);
        assert!(attr.has_strike());
        assert_eq!(attr.strike, 2);
        assert!(!attr.has_underline());
    }
}
