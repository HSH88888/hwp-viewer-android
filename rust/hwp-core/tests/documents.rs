//! 실제 문서로 확인하는 시험 — 한글 문단, 표(병합), 내장 그림, 제어문자, 손상 파일.

use hwp_core::{open, Align, Block, Doc};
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
            if let Block::Table(table) = block {
                out.push(table);
                for cell in &table.cells {
                    walk(&cell.blocks, out);
                }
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
                Block::P(_) => {}
            }
        }
    }
    walk(&doc.blocks, &mut out);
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
    // 문단 수가 넉넉해야 합니다.
    let (paras, _, _) = doc.stats();
    assert!(paras > 100, "문단이 너무 적어요: {paras}");
    // 제어문자가 새어 나오면 안 됩니다.
    for ch in text.chars() {
        assert!((ch as u32) >= 0x20 || ch == '\n' || ch == '\t', "제어문자가 남았어요: {}", ch as u32);
    }
    // 왼쪽 들여쓰기(전각 공백)가 살아 있어야 합니다.
    assert!(text.contains('\u{3000}'), "들여쓰기가 사라졌어요");
}

#[test]
fn hwp_rules_alignment() {
    let doc = open(&sample("rules.hwp")).expect("여는 데 실패");
    let mut centered = 0;
    let mut sizes = std::collections::HashSet::new();
    fn walk(blocks: &[Block], centered: &mut i32, sizes: &mut std::collections::HashSet<i32>) {
        for block in blocks {
            match block {
                Block::P(para) => {
                    if para.align == Align::Center {
                        *centered += 1;
                    }
                    for run in &para.runs {
                        sizes.insert((run.size * 10.0) as i32);
                    }
                }
                Block::Table(table) => {
                    for cell in &table.cells {
                        walk(&cell.blocks, centered, sizes);
                    }
                }
                Block::Image { .. } => {}
            }
        }
    }
    walk(&doc.blocks, &mut centered, &mut sizes);
    assert!(centered > 5, "가운데 정렬 문단이 없어요: {centered}");
    assert!(sizes.len() > 2, "글자 크기가 한 가지만 나와요: {sizes:?}");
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
    assert!(tables >= 4, "표가 모자라요: {tables}");
}

#[test]
fn two_formats_agree_on_content() {
    let hwp = open(&sample("rules.hwp")).expect("hwp");
    let hwpx = open(&sample("rules.hwpx")).expect("hwpx");
    let a: Vec<String> = hwp
        .plain_text()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| l.len() > 6)
        .collect();
    let b = hwpx.plain_text();
    let mut hits = 0;
    for line in &a {
        if b.contains(line.as_str()) {
            hits += 1;
        }
    }
    let ratio = hits as f32 / a.len().max(1) as f32;
    assert!(ratio > 0.95, "두 형식의 본문이 너무 달라요: {hits}/{}", a.len());
}

#[test]
fn hwp_notice_tables() {
    let doc = open(&sample("notice.hwp")).expect("여는 데 실패");
    let tables = tables(&doc);
    assert!(tables.len() > 20, "표가 모자라요: {}", tables.len());
    let sheet = tables
        .iter()
        .find(|t| t.rows == 5 && t.cols == 6)
        .expect("5x6 표를 찾지 못했어요");
    assert_eq!(sheet.cells.len(), 27);
    let merged: Vec<_> = sheet
        .cells
        .iter()
        .filter(|c| c.row_span > 1 || c.col_span > 1)
        .collect();
    assert!(!merged.is_empty(), "병합 셀이 없어요");
    let joined: String = sheet.cells.iter().map(|c| c.text()).collect::<Vec<_>>().join("|");
    assert!(joined.contains("연번"), "머리글이 없어요: {joined}");
    assert!(joined.contains("근무예정지"));
    assert!(joined.contains("채용분야"));
    // 첫 행의 열 번호가 0..5 로 채워져야 합니다.
    let first_row: Vec<u16> = sheet
        .cells
        .iter()
        .filter(|c| c.row == 0)
        .map(|c| c.col)
        .collect();
    assert_eq!(first_row, vec![0, 1, 2, 3, 4, 5], "{first_row:?}");
}

#[test]
fn hwpx_notice_tables() {
    let doc = open(&sample("photo.hwpx")).expect("여는 데 실패");
    let tables = tables(&doc);
    assert!(!tables.is_empty(), "표가 없어요");
    let biggest = tables.iter().max_by_key(|t| t.rows as u32 * t.cols as u32).unwrap();
    assert!(biggest.rows > 1 && biggest.cols > 1, "표 크기가 이상해요");
    assert!(!biggest.cells.is_empty());
}

#[test]
fn hwpx_embedded_image() {
    let doc = open(&sample("photo.hwpx")).expect("여는 데 실패");
    let indexes = images(&doc);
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
    assert!(image.w > 0 && image.h > 0);
    // 알파는 모두 불투명해야 합니다.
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
    // 아래 줄: 파랑, 초록 / 위 줄: 빨강, 흰색  (BGR 순서, 줄 간격 4바이트)
    bmp.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0]);
    bmp.extend_from_slice(&[0, 0, 255, 255, 255, 255, 0, 0]);
    let bitmap = hwp_core::bmp::decode(&bmp).expect("BMP 를 풀지 못했어요");
    assert_eq!((bitmap.width, bitmap.height), (2, 2));
    assert_eq!(&bitmap.pixels[0..4], &[255, 0, 0, 255], "왼쪽 위는 빨강");
    assert_eq!(&bitmap.pixels[4..8], &[255, 255, 255, 255], "오른쪽 위는 흰색");
    assert_eq!(&bitmap.pixels[8..12], &[0, 0, 255, 255], "왼쪽 아래는 파랑");
    assert_eq!(&bitmap.pixels[12..16], &[0, 255, 0, 255], "오른쪽 아래는 초록");
}

#[test]
fn control_characters_are_cleaned() {
    // 0x0002(확장 컨트롤) + 아이디 2워드 + 8바이트, 그 뒤 글자.
    let mut payload = Vec::new();
    for unit in [0x0002u16, 0x0064, 0x0073, 0x0065, 0x0074, 0x0000, 0x0000, 0x0000] {
        payload.extend_from_slice(&unit.to_le_bytes());
    }
    for unit in ['가', '나', '\t', '다', '\n'] {
        payload.extend_from_slice(&(unit as u16).to_le_bytes());
    }
    // 줄 끝 0x000D
    payload.extend_from_slice(&0x000Du16.to_le_bytes());
    let text = hwp_core::hwp::text_from_payload(&payload);
    // 탭은 공백 네 칸으로 펴집니다.
    assert_eq!(text, "가나    다\n\n");
    assert!(!text.contains('\u{0}'));

    // 제어문자만 있는 문단은 빈 문자열이 됩니다.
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
    // 따옴표·역슬래시가 그대로 새지 않아야 합니다.
    assert_eq!(json.matches("{\"type\":\"p\"").count(), json.matches("\"align\":").count());
    assert!(!json.contains('\u{0}'));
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
    // 본문 중간을 망가뜨립니다.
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
    // FileHeader 속성 비트를 세워 암호 문서로 만듭니다.
    let mut data = sample("rules.hwp");
    // OLE2 안의 FileHeader 스트림을 찾아 40번째 바이트(속성)를 건드립니다.
    // 속성은 FileHeader 시작 +36 이고, 예제 파일에서는 첫 섹터 안에 들어 있습니다.
    let position = find_file_header(&data).expect("FileHeader 위치를 찾지 못했어요");
    data[position + 36] |= 0x02;
    let error = open(&data).expect_err("암호 문서로 걸러야 해요");
    assert!(error.message.contains("암호"), "{}", error.message);
}

fn find_file_header(data: &[u8]) -> Option<usize> {
    let needle = b"HWP Document File";
    data.windows(needle.len()).position(|w| w == needle)
}
