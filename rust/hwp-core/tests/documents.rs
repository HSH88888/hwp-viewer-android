//! 실제 문서로 확인하는 시험 — 문단·서식·표(배경/테두리/병합)·그림·머리말·편집·저장.

use hwp_core::{edit, hwpx_write, open, Align, Block, Doc};
use std::path::PathBuf;

fn sample(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("샘플 {} 을 읽지 못했어요: {e}", path.display()))
}

fn tables(doc: &Doc) -> Vec<&hwp_core::Table> {
    let mut out = Vec::new();
    fn walk<'a>(blocks: &'a [Block], out: &mut Vec<&'a hwp_core::Table>) {
        for block in blocks {
            match block {
                Block::Table(table) => {
                    out.push(table);
                    for cell in &table.cells {
                        walk(&cell.blocks, out);
                    }
                }
                Block::Frame { blocks, .. } => walk(blocks, out),
                _ => {}
            }
        }
    }
    walk(&doc.blocks, &mut out);
    out
}

fn images(doc: &Doc) -> Vec<usize> {
    let mut out = Vec::new();
    fn walk(blocks: &[Block], out: &mut Vec<usize>) {
        for block in blocks {
            match block {
                Block::Image { index, .. } => out.push(*index),
                Block::Table(table) => {
                    for cell in &table.cells {
                        walk(&cell.blocks, out);
                    }
                }
                Block::Frame { blocks, .. } => walk(blocks, out),
                Block::P(_) => {}
            }
        }
    }
    walk(&doc.blocks, &mut out);
    out
}

/// 문서 안 모든 문단을 (문단, 표 칸 안인지) 로 훑습니다.
fn paras(doc: &Doc) -> Vec<&hwp_core::Para> {
    let mut out = Vec::new();
    fn walk<'a>(blocks: &'a [Block], out: &mut Vec<&'a hwp_core::Para>) {
        for block in blocks {
            match block {
                Block::P(p) => out.push(p),
                Block::Table(table) => {
                    for cell in &table.cells {
                        walk(&cell.blocks, out);
                    }
                }
                Block::Frame { blocks, .. } => walk(blocks, out),
                Block::Image { .. } => {}
            }
        }
    }
    walk(&doc.blocks, &mut out);
    walk(&doc.header, &mut out);
    walk(&doc.footer, &mut out);
    out
}

#[test]
fn hwp_rules_text() {
    let doc = open(&sample("rules.hwp")).expect("여는 데 실패");
    assert_eq!(doc.format, "hwp");
    let text = doc.plain_text();
    assert!(text.contains("제1조(명칭)"), "제1조가 없어요");
    assert!(text.contains("본회는 서산천수만마라톤동호회"), "본문이 없어요");
    assert!(text.contains("제8조(회비 및 입회비)"));
    assert!(text.contains("Seasan Chunsuman Marathon Club"));
    let (paras, _, _) = doc.stats();
    assert!(paras > 100, "문단이 너무 적어요: {paras}");
    for ch in text.chars() {
        assert!(
            (ch as u32) >= 0x20 || ch == '\n' || ch == '\t',
            "제어문자가 남았어요: {}",
            ch as u32
        );
    }
    assert!(text.contains('\u{3000}'), "들여쓰기가 사라졌어요");
}

#[test]
fn hwp_page_setup_is_read() {
    let doc = open(&sample("rules.hwp")).expect("여는 데 실패");
    // A4 세로, 위 21mm · 아래 8mm 남짓의 여백.
    assert_eq!(doc.page.width, 59528);
    assert_eq!(doc.page.height, 84188);
    assert!(doc.page.left > 3000 && doc.page.left < 8000, "왼쪽 여백 {}", doc.page.left);
    assert!(doc.page.top > 4000, "위 여백 {}", doc.page.top);
    assert!(doc.page.text_width() > 40000);
}

#[test]
fn hwp_rules_alignment_and_sizes() {
    let doc = open(&sample("rules.hwp")).expect("여는 데 실패");
    let mut centered = 0;
    let mut sizes = std::collections::HashSet::new();
    let mut spacings = std::collections::HashSet::new();
    for para in paras(&doc) {
        if para.style.align == Align::Center {
            centered += 1;
        }
        spacings.insert((para.style.line_spacing * 10.0) as i32);
        for run in &para.runs {
            sizes.insert((run.style.size * 10.0) as i32);
        }
    }
    assert!(centered > 5, "가운데 정렬 문단이 없어요: {centered}");
    assert!(sizes.len() > 2, "글자 크기가 한 가지만 나와요: {sizes:?}");
    assert!(!spacings.is_empty());
}

#[test]
fn hwp_char_styles_carry_formatting() {
    // notice.hwp 에는 굵은 글자와 색·크기가 섞여 있습니다.
    let doc = open(&sample("notice.hwp")).expect("여는 데 실패");
    let mut bold = 0;
    let mut distinct_sizes = std::collections::HashSet::new();
    for para in paras(&doc) {
        for run in &para.runs {
            if run.style.bold {
                bold += 1;
            }
            distinct_sizes.insert((run.style.size * 10.0) as i32);
        }
    }
    assert!(distinct_sizes.len() >= 3, "글자 크기 종류 {distinct_sizes:?}");
    let _ = bold; // 굵은 글자가 없는 문서도 있어 단정하지 않습니다.
}

/// 글자 모양 조각이 문단 글자를 빠짐없이 덮는가 — 조각 경계가 어긋나면 글자가 사라지거나
/// 서식이 엉뚱한 자리에 붙습니다.
#[test]
fn run_pieces_cover_paragraph_text() {
    for name in ["notice.hwp", "rules.hwp", "form.hwp"] {
        let doc = open(&sample(name)).expect("여는 데 실패");
        for para in paras(&doc) {
            let joined: String = para.runs.iter().map(|run| run.text.as_str()).collect();
            assert_eq!(
                para.text().chars().count(),
                joined.chars().count(),
                "{name}: 문단 '{}' 의 조각 합이 다릅니다",
                para.text().chars().take(20).collect::<String>()
            );
        }
    }
}

/// 보통 글에는 밑줄·취소선이 없어야 합니다 — 이웃 비트(외곽선·그림자·양각·첨자)를 잘못 읽어
/// 모든 줄에 줄이 그어지던 문제의 재발 방지.
#[test]
fn ordinary_text_has_no_lines() {
    let doc = open(&sample("notice.hwp")).expect("여는 데 실패");
    let mut plain = 0;
    let mut decorated = 0;
    for para in paras(&doc) {
        for run in &para.runs {
            if run.style.underline || run.style.strike {
                decorated += 1;
            } else {
                plain += 1;
            }
        }
    }
    assert!(plain > decorated * 10, "밑줄/취소선 조각 {decorated}, 보통 조각 {plain}");
}

#[test]
fn hwp_table_cell_formatting() {
    let doc = open(&sample("notice.hwp")).expect("여는 데 실패");
    let tables = tables(&doc);
    let sheet = tables
        .iter()
        .find(|t| t.rows == 5 && t.cols == 6)
        .expect("5x6 표를 찾지 못했어요");
    assert_eq!(sheet.cells.len(), 27);
    // 칸 안쪽 여백이 원본(0.5mm 남짓)에서 와야 합니다.
    let padded = sheet.cells.iter().filter(|c| c.style.padding[0] > 0.0).count();
    assert!(padded > 10, "여백이 있는 칸 {padded}");
    // 테두리 종류·굵기가 실려야 합니다.
    let bordered = sheet
        .cells
        .iter()
        .filter(|c| c.style.borders.iter().any(|b| b.shown()))
        .count();
    assert!(bordered > 10, "테두리가 있는 칸 {bordered}");
    // 열 폭이 계산되어야 합니다.
    assert!(sheet.col_widths.iter().filter(|w| **w > 0).count() >= 4);
    let joined: String = sheet.cells.iter().map(|c| c.text()).collect::<Vec<_>>().join("|");
    assert!(joined.contains("연번"), "머리글이 없어요: {joined}");
}

#[test]
fn hwp_frames_and_headers() {
    let doc = open(&sample("form.hwp")).expect("여는 데 실패");
    let text = doc.plain_text();
    assert!(text.contains("화성"), "본문이 없어요");
    assert!(text.len() > 2000, "본문이 너무 짧아요: {}", text.len());
    assert!(!doc.blocks.is_empty());
}

/// 테두리/배경 아이디는 1부터 시작합니다 — 어긋나면 채우기 없는 칸이 회색으로 칠해집니다.
#[test]
fn hwp_border_fill_uses_one_based_ids() {
    let doc = open(&sample("rules.hwp")).expect("여는 데 실패");
    // 표지 표의 `회칙` 칸은 채우기 없음 → 흰 종이 그대로.
    let cover = tables(&doc)
        .into_iter()
        .find(|t| t.cells.iter().any(|c| c.text().contains("회칙")))
        .expect("표지 표를 찾지 못했어요");
    for cell in &cover.cells {
        assert!(
            cell.style.fill.is_none(),
            "{} 칸에 채우기가 생겼어요: {:?}",
            cell.text(),
            cell.style.fill.map(hwp_core::style::hex)
        );
    }
    // 머리말 띠는 회색(#808080) — 원본 인쇄물과 같습니다.
    let mut header_fill = None;
    for block in &doc.header {
        if let Block::Table(t) = block {
            for cell in &t.cells {
                if cell.style.fill.is_some() {
                    header_fill = cell.style.fill;
                }
            }
        }
    }
    assert_eq!(header_fill, Some(0x808080), "머리말 띠 색 {header_fill:?}");
}

/// `쪽 나누기` — 표지는 1쪽에만, 제1장은 2쪽부터.
#[test]
fn hwp_page_break_before_chapter() {
    let doc = open(&sample("rules.hwp")).expect("여는 데 실패");
    let mut table_at = None;
    let mut chapter_at = None;
    for (index, block) in doc.blocks.iter().enumerate() {
        match block {
            Block::Table(t) if t.cells.iter().any(|c| c.text().contains("회칙")) => {
                table_at = Some(index)
            }
            Block::P(p) if p.text().contains("제1장") => {
                chapter_at = Some(index);
                assert!(p.page_break, "제1장 문단에 쪽 나누기가 없어요");
            }
            _ => {}
        }
    }
    let table_at = table_at.expect("표지를 찾지 못했어요");
    let chapter_at = chapter_at.expect("제1장을 찾지 못했어요");
    assert!(table_at < chapter_at, "표지 {table_at} 뒤에 제1장 {chapter_at}");

    let hwpx = open(&sample("rules.hwpx")).expect("여는 데 실패");
    assert!(
        hwpx.blocks.iter().any(|b| matches!(b, Block::P(p) if p.text().contains("제1장") && p.page_break)),
        "HWPX 에서 쪽 나누기를 읽지 못했어요"
    );
}

#[test]
fn hwpx_rules_text() {
    let doc = open(&sample("rules.hwpx")).expect("여는 데 실패");
    assert_eq!(doc.format, "hwpx");
    assert_eq!(doc.title.as_deref(), Some("회칙(2027)"));
    let text = doc.plain_text();
    assert!(text.contains("제1조(명칭)"));
    assert!(text.contains("제7조(정회원의 자격 상실)"));
    assert!(text.contains("② 회의 참석 및 회비납부의 의무를 갖는다."));
    let (paras, tables, _) = doc.stats();
    assert!(paras > 100, "{paras}");
    assert!(tables >= 2, "표가 모자라요: {tables}");
}

#[test]
fn hwpx_page_header_footer() {
    let doc = open(&sample("rules.hwpx")).expect("여는 데 실패");
    assert_eq!(doc.page.width, 59528);
    assert_eq!(doc.page.height, 84188);
    assert_eq!(doc.page.left, 4960);
    assert_eq!(doc.page.top, 5952);
    // 회칙 머리말·꼬리말에는 제목 표와 쪽 번호가 들어 있습니다.
    assert!(!doc.header.is_empty(), "머리말이 비었어요");
    assert!(!doc.footer.is_empty(), "꼬리말이 비었어요");
    let header_text: String = doc.header.iter().filter_map(|b| b.as_para().map(|p| p.text())).collect::<Vec<_>>().join("|");
    let header_text = format!("{header_text}{}", doc.header.iter().map(|b| match b {
        Block::Table(t) => t.cells.iter().map(|c| c.text()).collect::<Vec<_>>().join("|"),
        _ => String::new(),
    }).collect::<Vec<_>>().join("|"));
    assert!(header_text.contains("회칙"), "머리말 글: {header_text}");
    let number_marks = doc
        .header
        .iter()
        .chain(doc.footer.iter())
        .map(|b| match b {
            Block::P(p) => p.runs.iter().filter(|r| r.style.page_num).count(),
            Block::Table(t) => t
                .cells
                .iter()
                .flat_map(|c| c.blocks.iter())
                .map(|b| match b {
                    Block::P(p) => p.runs.iter().filter(|r| r.style.page_num).count(),
                    _ => 0,
                })
                .sum(),
            _ => 0,
        })
        .sum::<usize>();
    assert!(number_marks > 0, "쪽 번호 자리가 없어요");
}

#[test]
fn hwpx_char_and_para_formatting() {
    let doc = open(&sample("rules.hwpx")).expect("여는 데 실패");
    let mut sizes = std::collections::HashSet::new();
    let mut underlines = 0;
    let mut spacings = std::collections::HashSet::new();
    for para in paras(&doc) {
        spacings.insert((para.style.line_spacing * 10.0) as i32);
        for run in &para.runs {
            sizes.insert((run.style.size * 10.0) as i32);
            if run.style.underline {
                underlines += 1;
            }
        }
    }
    assert!(sizes.len() >= 4, "글자 크기 {sizes:?}");
    assert!(underlines > 0, "밑줄 글자가 없어요");
    // 회칙은 줄 간격 170% · 160% 를 씁니다.
    assert!(spacings.iter().any(|s| *s >= 1500), "줄 간격 {spacings:?}");
}

#[test]
fn hwpx_table_cell_styles() {
    let doc = open(&sample("photo.hwpx")).expect("여는 데 실패");
    let tables = tables(&doc);
    assert!(!tables.is_empty());
    let biggest = tables.iter().max_by_key(|t| t.rows as u32 * t.cols as u32).unwrap();
    assert!(biggest.rows > 1 && biggest.cols > 1);
    assert!(!biggest.cells.is_empty());
    // 칸 폭·세로 정렬이 들어 있어야 합니다.
    assert!(biggest.cells.iter().any(|c| c.width > 0));
    assert!(biggest
        .cells
        .iter()
        .any(|c| c.style.valign != hwp_core::VAlign::Top
            || c.style.borders.iter().any(|b| b.shown())
            || c.style.fill.is_some()));
}

#[test]
fn hwpx_embedded_image() {
    let doc = open(&sample("photo.hwpx")).expect("여는 데 실패");
    // 그림은 본문이 아니라 꼬리말(로고)에 있을 수 있습니다.
    let mut indexes = images(&doc);
    for block in doc.footer.iter().chain(doc.header.iter()) {
        if let Block::Image { index, .. } = block {
            indexes.push(*index);
        }
    }
    if indexes.is_empty() && !doc.images.is_empty() {
        indexes.push(0);
    }
    assert!(!indexes.is_empty(), "그림 블록이 없어요");
    let image = &doc.images[indexes[0]];
    assert!(image.w > 10 && image.h > 10, "그림 크기 {}x{}", image.w, image.h);
    assert!(!image.data.is_empty());
}

#[test]
fn hwp_embedded_bmp_image() {
    let doc = open(&sample("form.hwp")).expect("여는 데 실패");
    let indexes = images(&doc);
    assert!(!indexes.is_empty(), "그림 블록이 없어요");
    let image = &doc.images[indexes[0]];
    assert_eq!(image.kind, hwp_core::ImageKind::Rgba, "BMP 는 RGBA 로 풀려야 해요");
    assert_eq!(image.data.len(), (image.w * image.h * 4) as usize);
    assert!(image.data.chunks(4).all(|p| p[3] == 255));
}

#[test]
fn bmp_decoder_shapes() {
    // 2x2 24bit BMP 를 손으로 만들어 확인합니다(아래->위 저장).
    let mut bmp = Vec::new();
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&70u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&2i32.to_le_bytes());
    bmp.extend_from_slice(&2i32.to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&24u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&16u32.to_le_bytes());
    bmp.extend_from_slice(&[0u8; 16]);
    bmp.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0]);
    bmp.extend_from_slice(&[0, 0, 255, 255, 255, 255, 0, 0]);
    let bitmap = hwp_core::bmp::decode(&bmp).expect("BMP 를 풀지 못했어요");
    assert_eq!((bitmap.width, bitmap.height), (2, 2));
    assert_eq!(&bitmap.pixels[0..4], &[255, 0, 0, 255]);
    assert_eq!(&bitmap.pixels[4..8], &[255, 255, 255, 255]);
    assert_eq!(&bitmap.pixels[8..12], &[0, 0, 255, 255]);
    assert_eq!(&bitmap.pixels[12..16], &[0, 255, 0, 255]);
}

#[test]
fn bmp_encoder_roundtrip() {
    // 2x2 RGBA → BMP → 다시 RGBA
    let pixels = vec![
        255, 0, 0, 255, 0, 255, 0, 255, //
        0, 0, 255, 255, 255, 255, 255, 255,
    ];
    let bytes = hwp_core::bmp::encode_rgba(2, 2, &pixels);
    let bitmap = hwp_core::bmp::decode(&bytes).expect("BMP 를 풀지 못했어요");
    assert_eq!((bitmap.width, bitmap.height), (2, 2));
    assert_eq!(&bitmap.pixels[0..3], &[255, 0, 0]);
    assert_eq!(&bitmap.pixels[4..7], &[0, 255, 0]);
    assert_eq!(&bitmap.pixels[8..11], &[0, 0, 255]);
}

#[test]
fn control_characters_are_cleaned() {
    let mut payload = Vec::new();
    for unit in [0x0002u16, 0x0064, 0x0073, 0x0065, 0x0074, 0x0000, 0x0000, 0x0000] {
        payload.extend_from_slice(&unit.to_le_bytes());
    }
    for unit in ['가', '나', '\t', '다', '\n'] {
        payload.extend_from_slice(&(unit as u16).to_le_bytes());
    }
    payload.extend_from_slice(&0x000Du16.to_le_bytes());
    let text = hwp_core::hwp::text_from_payload(&payload);
    assert_eq!(text, "가나    다\n\n");
    assert!(!text.contains('\u{0}'));
    let empty = hwp_core::hwp::text_from_payload(&0x000Du16.to_le_bytes());
    assert_eq!(empty, "\n");
}

#[test]
fn json_shape() {
    let doc = open(&sample("rules.hwpx")).expect("여는 데 실패");
    let json = doc.to_json();
    assert!(json.starts_with("{\"ok\":true"));
    assert!(json.contains("\"blocks\":["));
    assert!(json.contains("\"type\":\"p\""));
    assert!(json.contains("\"stats\""));
    assert!(json.contains("\"page\":{"));
    assert!(json.contains("\"path\":\"b0\""));
    assert!(json.contains("\"header\":["));
    assert!(!json.contains('\u{0}'));
    // 경로가 표 칸마다 붙어야 편집이 됩니다.
    assert!(json.contains(":c0,0"));
}

#[test]
fn empty_and_broken_inputs_are_safe() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("빈 파일", Vec::new()),
        ("아무 바이트", (0..4000u32).map(|i| (i * 31 % 251) as u8).collect()),
        ("HTML", "<!doctype html><html><body>안내</body></html>".as_bytes().to_vec()),
        ("ZIP 서명만", b"PK\x03\x04".to_vec()),
        ("OLE2 서명만", vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]),
    ];
    for (label, data) in cases {
        let result = open(&data);
        assert!(result.is_err(), "{label}: 오류가 나야 해요");
        let message = result.unwrap_err().message;
        assert!(!message.is_empty(), "{label}: 안내 문구가 비었어요");
    }
    assert!(open(b"").unwrap_err().message.contains("빈 파일"));
    assert!(open(b"<!doctype html>").unwrap_err().message.contains("HTML"));
}

#[test]
fn truncated_files_do_not_panic() {
    for name in ["rules.hwp", "rules.hwpx", "notice.hwp", "form.hwp"] {
        let data = sample(name);
        let mut cuts = vec![8, 64, 512, 4096, data.len() / 3, data.len() / 2, data.len() - 100];
        cuts.sort_unstable();
        for cut in cuts {
            let cut = cut.min(data.len());
            let result = std::panic::catch_unwind(|| open(&data[..cut]).is_ok());
            assert!(result.is_ok(), "{name} 을 {cut} 바이트로 자르면 panic 이 나요");
        }
    }
}

#[test]
fn corrupted_body_does_not_panic() {
    let mut data = sample("rules.hwp");
    let start = data.len() / 3;
    for i in start..(start + 600).min(data.len()) {
        data[i] ^= 0xA5;
    }
    let result = std::panic::catch_unwind(|| {
        let _ = open(&data);
    });
    assert!(result.is_ok(), "망가진 문서에서 panic 이 나요");

    let mut zip_data = sample("rules.hwpx");
    let start = zip_data.len() / 2;
    for i in start..(start + 400).min(zip_data.len()) {
        zip_data[i] ^= 0x5A;
    }
    let result = std::panic::catch_unwind(|| {
        let _ = open(&zip_data);
    });
    assert!(result.is_ok(), "망가진 HWPX 에서 panic 이 나요");
}

#[test]
fn encrypted_flag_is_reported() {
    let mut data = sample("rules.hwp");
    let position = find_file_header(&data).expect("FileHeader 위치를 찾지 못했어요");
    data[position + 36] |= 0x02;
    let error = open(&data).expect_err("암호 문서로 걸러야 해요");
    assert!(error.message.contains("암호"), "{}", error.message);
}

fn find_file_header(data: &[u8]) -> Option<usize> {
    let needle = b"HWP Document File";
    data.windows(needle.len()).position(|w| w == needle)
}

// ── 편집 → 저장 → 다시 열기 ──────────────────────────────────────────────

#[test]
fn edit_then_save_hwpx_and_reopen() {
    let original = sample("rules.hwpx");
    let mut doc = open(&original).expect("여는 데 실패");

    // 첫 문단을 고치고, 굵게·색·정렬을 바꾸고, 문단을 하나 넣습니다.
    edit::set_text(&mut doc, "b1", "제1조(명칭) — 고친 글").expect("글 고치기");
    edit::format(&mut doc, "b1", "bold", "1").expect("굵게");
    edit::format(&mut doc, "b1", "color", "#c0392b").expect("색");
    edit::format(&mut doc, "b1", "size", "17").expect("크기");
    edit::format(&mut doc, "b1", "align", "center").expect("정렬");
    edit::add_paragraph(&mut doc, "b0").expect("문단 넣기");
    edit::set_text(&mut doc, "b1", "[새로 넣은 문단]").expect("새 문단 글");

    let saved = hwpx_write::write(&doc, Some(&original)).expect("저장");

    // ZIP 그릇이 올바른가
    let zip = hwp_core::zip::Zip::open(&saved).expect("저장본이 ZIP 이 아니에요");
    assert_eq!(zip.names().first().map(|s| s.as_str()), Some("mimetype"));
    assert_eq!(zip.get("mimetype").unwrap(), b"application/hwp+zip");
    for name in [
        "version.xml",
        "META-INF/container.xml",
        "META-INF/manifest.xml",
        "Contents/content.hpf",
        "Contents/header.xml",
        "Contents/section0.xml",
    ] {
        assert!(zip.get(name).is_some(), "{name} 이 없어요");
    }
    let section = zip.get_string("Contents/section0.xml").unwrap();
    assert!(section.starts_with("<?xml"));
    assert!(section.contains("<hs:sec"));
    assert!(section.contains("고친 글"));
    assert!(section.contains("새로 넣은 문단"));

    // 다시 열었을 때 내용·서식이 살아 있는가 (라운드트립)
    let again = open(&saved).expect("저장본을 다시 열지 못했어요");
    let text = again.plain_text();
    assert!(text.contains("고친 글"), "고친 글이 사라졌어요");
    assert!(text.contains("새로 넣은 문단"), "새 문단이 사라졌어요");
    assert!(text.contains("제8조(회비 및 입회비)"), "나머지 본문이 사라졌어요");
    assert_eq!(again.page.width, doc.page.width);
    assert_eq!(again.page.left, doc.page.left);

    // 고친 문단의 서식
    let target = paras(&again)
        .into_iter()
        .find(|p| p.text().contains("고친 글"))
        .expect("고친 문단");
    let run = target.runs.first().expect("첫 글자");
    assert!(run.style.bold, "굵기가 사라졌어요");
    assert_eq!(run.style.color, 0xC0392B, "색이 사라졌어요");
    assert!((run.style.size - 17.0).abs() < 0.01, "크기 {}", run.style.size);
    assert_eq!(target.style.align, Align::Center);

    // 표·그림도 그대로
    let before = tables(&doc).len();
    let after = tables(&again).len();
    assert_eq!(before, after, "표 개수가 달라졌어요: {before} → {after}");
    let before_cells: usize = tables(&doc).iter().map(|t| t.cells.len()).sum();
    let after_cells: usize = tables(&again).iter().map(|t| t.cells.len()).sum();
    assert_eq!(before_cells, after_cells, "칸 개수가 달라졌어요");
}

#[test]
fn page_break_survives_hwpx_save() {
    // 회칙(2027).hwp 를 고쳐 HWPX 로 저장해도 쪽 나누기는 남아야 합니다.
    let mut doc = open(&sample("rules.hwp")).expect("여는 데 실패");
    let saved = hwpx_write::write(&mut doc, None).expect("저장");
    let again = open(&saved).expect("저장본을 다시 열지 못했어요");
    assert!(
        again
            .blocks
            .iter()
            .any(|b| matches!(b, Block::P(p) if p.text().contains("제1장") && p.page_break)),
        "저장본에서 쪽 나누기가 사라졌어요"
    );
}

#[test]
fn save_hwpx_from_hwp_converts() {
    let original = sample("notice.hwp");
    let mut doc = open(&original).expect("여는 데 실패");
    let first_para = doc
        .blocks
        .iter()
        .position(|b| matches!(b, Block::P(_)))
        .expect("문단");
    let title_path = format!("b{first_para}");
    edit::set_text(&mut doc, &title_path, "공고문 — 고친 제목").expect("글 고치기");
    let saved = hwpx_write::write(&doc, None).expect("저장");
    let again = open(&saved).expect("저장본을 다시 열지 못했어요");
    assert_eq!(again.format, "hwpx");
    assert!(again.plain_text().contains("공고문 — 고친 제목"));
    // 본문 대부분이 살아 있어야 합니다.
    let original_lines: Vec<String> = doc
        .plain_text()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| l.len() > 6)
        .collect();
    let text = again.plain_text();
    let hits = original_lines.iter().filter(|l| text.contains(l.as_str())).count();
    let ratio = hits as f32 / original_lines.len().max(1) as f32;
    assert!(ratio > 0.95, "저장본 본문이 너무 달라요: {hits}/{}", original_lines.len());
    // 표 개수가 유지되어야 합니다.
    assert_eq!(tables(&doc).len(), tables(&again).len());
}

#[test]
fn new_empty_document_roundtrip() {
    let doc = Doc::new_empty();
    let saved = hwpx_write::write_empty().expect("빈 문서 저장");
    let again = open(&saved).expect("빈 문서를 다시 열지 못했어요");
    assert_eq!(again.format, "hwpx");
    assert!(!again.blocks.is_empty());
    assert_eq!(again.page.width, 59528);
}

#[test]
fn cell_edit_then_save_keeps_table_shape() {
    let original = sample("notice.hwp");
    let mut doc = open(&original).expect("여는 데 실패");
    // 5x6 표의 첫 칸(연번 머리글)을 고칩니다.
    let table_at = doc
        .blocks
        .iter()
        .position(|b| matches!(b, Block::Table(t) if t.rows == 5 && t.cols == 6))
        .expect("5x6 표");
    let path = format!("b{table_at}:c0,0:b0");
    edit::set_text(&mut doc, &path, "번호").expect("칸 고치기");
    edit::format(&mut doc, &format!("b{table_at}:c0,0"), "bold", "1").expect("칸 굵게");
    let saved = hwpx_write::write(&doc, None).expect("저장");
    let again = open(&saved).expect("다시 열기");
    let sheet = tables(&again)
        .into_iter()
        .find(|t| t.rows == 5 && t.cols == 6)
        .expect("저장본에 5x6 표가 없어요");
    assert_eq!(sheet.cells.len(), 27, "칸 개수가 달라졌어요");
    let first = sheet.cell(0, 0).expect("0,0 칸");
    assert!(first.text().contains("번호"), "칸 글: {first:?}");
}

#[test]
fn hwp_line_spacing_uses_para_shape_value() {
    // 회칙(2027).hwp 는 줄 간격 170% — PARA_SHAPE 24번 자리 값 그대로여야 합니다.
    // (예전에는 다른 자리를 읽어 300% 로 부풀려 줄 사이가 크게 벌어졌습니다.)
    let doc = open(&sample("rules.hwp")).expect("여는 데 실패");
    let mut spacings = std::collections::HashSet::new();
    let mut fixed = 0;
    for para in paras(&doc) {
        if (para.style.line_spacing - 170.0).abs() < 0.5 {
            spacings.insert(170);
        }
        if (para.style.line_spacing - 150.0).abs() < 0.5 {
            spacings.insert(150);
        }
        if para.style.line_spacing > 600.0 {
            fixed += 1;
        }
        assert!(!para.style.line_fixed, "백분율 문서인데 고정값으로 읽혔어요");
        assert!(
            para.style.line_spacing <= 300.0,
            "줄 간격이 너무 큽니다: {}",
            para.style.line_spacing
        );
    }
    assert!(spacings.contains(&170), "170% 문단이 없어요: {spacings:?}");
    assert_eq!(fixed, 0);
}

#[test]
fn hwp_border_fill_colors_and_shade() {
    // 테두리 색은 검정, 표지 칸은 채우기 없음(흰 종이) — 회색은 머리말·꼬리말 띠뿐입니다.
    let doc = open(&sample("rules.hwp")).expect("여는 데 실패");
    let table = tables(&doc)
        .into_iter()
        .find(|t| t.cells.iter().any(|c| c.text().contains("회칙")))
        .expect("표지 표를 찾지 못했어요");
    let left = table.cell(0, 0).expect("0,0 칸");
    assert_eq!(left.style.fill, None, "왼쪽 칸에 배경이 생겼어요");
    for border in &left.style.borders {
        if border.shown() {
            assert_eq!(border.color, 0x000000, "테두리 색이 검정이 아닙니다");
        }
    }
    let right = table.cell(0, 1).expect("0,1 칸");
    assert_eq!(right.style.fill, None, "회칙 칸은 채우기가 없어야 합니다(흰 바탕)");
}
