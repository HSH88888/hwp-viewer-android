//! `.hwp` (HWP 5.0) 읽기 — OLE2 그릇 안의 `DocInfo` · `BodyText/Section*` 레코드.
//!
//! 본문은 레코드 나무입니다. 문단(PARA_HEADER/PARA_TEXT), 표(CTRL 'tbl ' → TABLE →
//! LIST_HEADER 셀), 그림(SHAPE_COMPONENT_PICTURE)을 차례로 따라가며 구조로 바꿉니다.

use crate::bmp;
use crate::cfb::CompoundFile;
use crate::{err, hwpx, Align, Block, Cell, Doc, Error, Image, ImageKind, Para, Result, Table};
use flate2::read::DeflateDecoder;
use std::collections::HashMap;
use std::io::Read;

// 본문 레코드 태그
const TAG_PARA_HEADER: u32 = 66;
const TAG_PARA_TEXT: u32 = 67;
const TAG_PARA_CHAR_SHAPE: u32 = 68;
const TAG_CTRL_HEADER: u32 = 71;
const TAG_LIST_HEADER: u32 = 72;
const TAG_TABLE: u32 = 77;
const TAG_SHAPE_PICTURE: u32 = 85;

// DocInfo 레코드 태그
const TAG_BIN_DATA: u32 = 18;
const TAG_CHAR_SHAPE: u32 = 21;
const TAG_PARA_SHAPE: u32 = 25;

#[derive(Debug, Clone, Copy)]
struct Record<'a> {
    tag: u32,
    level: u32,
    payload: &'a [u8],
}

fn u16_at(data: &[u8], at: usize) -> u32 {
    if at + 2 > data.len() {
        return 0;
    }
    u16::from_le_bytes([data[at], data[at + 1]]) as u32
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    if at + 4 > data.len() {
        return 0;
    }
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

/// 압축된 스트림을 풉니다. HWP 는 zlib 헤더 없는 raw deflate 를 씁니다.
fn inflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut decoder = DeflateDecoder::new(data);
    if decoder.read_to_end(&mut out).is_ok() && !out.is_empty() {
        return Ok(out);
    }
    let mut out = Vec::new();
    let mut decoder = flate2::read::ZlibDecoder::new(data);
    decoder
        .read_to_end(&mut out)
        .map_err(|e| Error::new(format!("본문 압축을 풀지 못했어요: {e}")))?;
    Ok(out)
}

fn records(buffer: &[u8]) -> Vec<Record<'_>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 4 <= buffer.len() {
        let header = u32_at(buffer, i);
        let tag = header & 0x3FF;
        let level = (header >> 10) & 0x3FF;
        let mut size = ((header >> 20) & 0xFFF) as usize;
        i += 4;
        if size == 0xFFF {
            if i + 4 > buffer.len() {
                break;
            }
            size = u32_at(buffer, i) as usize;
            i += 4;
        }
        if size > buffer.len().saturating_sub(i) {
            break;
        }
        out.push(Record { tag, level, payload: &buffer[i..i + size] });
        i += size;
    }
    out
}

/// CTRL_HEADER 의 첫 4바이트가 컨트롤 아이디입니다(`tbl ` 가 ` tbl` 로 거꾸로 저장됨).
fn ctrl_id(payload: &[u8]) -> [u8; 4] {
    let mut id = [0u8; 4];
    for i in 0..4 {
        id[i] = payload.get(3 - i).copied().unwrap_or(0);
    }
    id
}

/// 컨트롤의 자식 레코드가 끝나는 자리(레벨이 컨트롤보다 낮아지는 곳).
fn skip_children(records: &[Record], mut i: usize, level: u32) -> usize {
    while i < records.len() && records[i].level > level {
        i += 1;
    }
    i
}

struct DocInfo {
    char_shapes: Vec<(f32, bool)>,
    para_shapes: Vec<Align>,
    bin_data: Vec<(u32, String)>,
}

pub fn parse(data: &[u8]) -> Result<Doc> {
    let cf = CompoundFile::open(data)?;

    let header = match cf.stream("FileHeader") {
        Some(v) => v,
        None => return err("한글 문서의 FileHeader 를 찾지 못했어요."),
    };
    if header.len() < 40 || !header.starts_with(b"HWP Document File") {
        return err("한글 문서(HWP 5.0)가 아니에요.");
    }
    let version = u32_at(&header, 32);
    let properties = u32_at(&header, 36);
    let version_text = format!(
        "{}.{}.{}.{}",
        (version >> 24) & 0xFF,
        (version >> 16) & 0xFF,
        (version >> 8) & 0xFF,
        version & 0xFF
    );
    if properties & 0x2 != 0 {
        return err("암호가 걸린 문서예요. 한글에서 암호를 푼 뒤 저장해 주세요.");
    }
    if properties & 0x4 != 0 || cf.stream("Distribution").is_some() {
        return err("배포용(보안) 문서는 아직 열 수 없어요. 한글에서 '배포용 해제' 후 저장해 주세요.");
    }
    let compressed = properties & 0x1 != 0;
    // 6.0 이후 버전이면 구조가 다른 문서라 미리 알려 줍니다.
    if version >> 24 > 5 {
        return err(format!("HWP {version_text} 문서는 아직 지원하지 않아요."));
    }

    let doc_info_bytes = match cf.stream("DocInfo") {
        Some(v) => v,
        None => return err("DocInfo 스트림이 없어요(손상된 파일 같아요)."),
    };
    let doc_info_bytes = if compressed { inflate(&doc_info_bytes)? } else { doc_info_bytes };
    let doc_info = read_doc_info(&doc_info_bytes);

    let mut doc = Doc::new("hwp");
    doc.version = version_text;

    // 구역(섹션)을 차례로 읽습니다. Section0 이 없으면 잘못된 파일입니다.
    let mut images: Vec<Image> = Vec::new();
    let mut by_bin: HashMap<u32, usize> = HashMap::new();
    let mut section_index = 0usize;
    let mut seen_section = false;
    loop {
        let name = format!("BodyText/Section{section_index}");
        let raw = match cf.stream(&name) {
            Some(v) => v,
            None => break,
        };
        seen_section = true;
        let raw = if compressed { inflate(&raw)? } else { raw };
        let records = records(&raw);
        parse_blocks(
            &records,
            0,
            records.len(),
            &doc_info,
            &mut doc,
            &cf,
            &mut images,
            &mut by_bin,
        );
        section_index += 1;
        if section_index > 512 {
            break;
        }
    }
    if !seen_section {
        return err("본문(BodyText)이 없는 문서예요.");
    }
    doc.images = images;
    if doc.title.is_none() {
        doc.title = None;
    }
    Ok(doc)
}

fn read_doc_info(buffer: &[u8]) -> DocInfo {
    let mut char_shapes = Vec::new();
    let mut para_shapes = Vec::new();
    let mut bin_data = Vec::new();
    for record in records(buffer) {
        match record.tag {
            TAG_CHAR_SHAPE => {
                let base_size = u32_at(record.payload, 42);
                let size = if base_size >= 100 && base_size <= 20000 {
                    base_size as f32 / 100.0
                } else {
                    10.0
                };
                char_shapes.push((size, false));
            }
            TAG_PARA_SHAPE => {
                para_shapes.push(Align::from_hwp(u32_at(record.payload, 0)));
            }
            TAG_BIN_DATA => {
                let id = u16_at(record.payload, 2);
                let length = u16_at(record.payload, 4) as usize;
                let mut units = Vec::new();
                for i in 0..length {
                    let at = 6 + i * 2;
                    units.push(u16_at(record.payload, at) as u16);
                }
                let ext = String::from_utf16_lossy(&units);
                bin_data.push((id, ext));
            }
            _ => {}
        }
    }
    DocInfo { char_shapes, para_shapes, bin_data }
}

/// 문단·표를 차례로 훑어 `doc.blocks` 에 채웁니다.
#[allow(clippy::too_many_arguments)]
fn parse_blocks(
    records: &[Record],
    mut i: usize,
    end: usize,
    doc_info: &DocInfo,
    doc: &mut Doc,
    cf: &CompoundFile,
    images: &mut Vec<Image>,
    by_bin: &mut HashMap<u32, usize>,
) -> usize {
    while i < end {
        let record = records[i];
        if record.tag == TAG_PARA_HEADER {
            let (para, next) = parse_paragraph(records, i, end, doc_info, doc, cf, images, by_bin);
            if !para.is_empty() {
                doc.blocks.push(Block::P(para));
            }
            i = if next > i { next } else { i + 1 };
            continue;
        }
        if record.tag == TAG_TABLE {
            let (table, next) = parse_table(records, i, end, 0, doc_info, doc, cf, images, by_bin);
            doc.blocks.push(Block::Table(table));
            i = if next > i { next } else { i + 1 };
            continue;
        }
        i += 1;
    }
    i
}

#[allow(clippy::too_many_arguments)]
fn parse_paragraph(
    records: &[Record],
    start: usize,
    end: usize,
    doc_info: &DocInfo,
    doc: &mut Doc,
    cf: &CompoundFile,
    images: &mut Vec<Image>,
    by_bin: &mut HashMap<u32, usize>,
) -> (Para, usize) {
    let header = records[start];
    let level = header.level;
    let shape_id = u32_at(header.payload, 8) as usize;
    let align = doc_info.para_shapes.get(shape_id).copied().unwrap_or(Align::Justify);
    let default = doc_info.char_shapes.first().copied().unwrap_or((10.0, false));
    let mut para = Para::new(align, default.0);
    let mut builder = TextBuilder::default();
    let mut shapes: Vec<(u32, f32, bool)> = Vec::new();
    let mut i = start + 1;

    while i < end && records[i].level > level {
        let record = records[i];
        match record.tag {
            TAG_PARA_TEXT => {
                builder.push(record.payload);
                i += 1;
            }
            TAG_PARA_CHAR_SHAPE => {
                let position = u32_at(record.payload, 0);
                let id = u32_at(record.payload, 4) as usize;
                let (size, bold) = doc_info.char_shapes.get(id).copied().unwrap_or(default);
                shapes.push((position, size, bold));
                i += 1;
            }
            TAG_CTRL_HEADER => {
                let id = ctrl_id(record.payload);
                let ctrl_level = record.level;
                i += 1;
                if &id == b"tbl " {
                    // 표: CTRL 다음의 TABLE 레코드부터 읽습니다.
                    let mut j = i;
                    while j < end && records[j].level > ctrl_level && records[j].tag != TAG_TABLE {
                        j += 1;
                    }
                    if j < end && records[j].tag == TAG_TABLE {
                        let (table, next) =
                            parse_table(records, j, end, level, doc_info, doc, cf, images, by_bin);
                        if !table.cells.is_empty() {
                            doc.blocks.push(Block::Table(table));
                        }
                        i = next.max(j + 1);
                    }
                } else if &id == b"gso " {
                    // 그리기 개체: 안에 그림이 있으면 이미지 블록으로.
                    let limit = skip_children(records, i, ctrl_level);
                    let mut j = i;
                    while j < limit {
                        if records[j].tag == TAG_SHAPE_PICTURE {
                            if let Some(block) =
                                picture_block(records[j].payload, doc_info, cf, images, by_bin)
                            {
                                doc.blocks.push(block);
                            }
                        }
                        j += 1;
                    }
                    i = limit;
                } else {
                    // 머리말·꼬리말·구역 정의·각주 등은 지면에 그대로 흐르지 않으므로 건너뜁니다.
                    i = skip_children(records, i, ctrl_level);
                }
            }
            TAG_SHAPE_PICTURE => {
                if let Some(block) = picture_block(record.payload, doc_info, cf, images, by_bin) {
                    doc.blocks.push(block);
                }
                i += 1;
            }
            _ => i += 1,
        }
    }

    if !builder.is_empty() {
        para.runs = builder.runs(&shapes, default);
        if let Some(first) = para.runs.first() {
            para.size = first.size;
        }
    }
    (para, i)
}

#[allow(clippy::too_many_arguments)]
fn parse_table(
    records: &[Record],
    start: usize,
    end: usize,
    parent_level: u32,
    doc_info: &DocInfo,
    doc: &mut Doc,
    cf: &CompoundFile,
    images: &mut Vec<Image>,
    by_bin: &mut HashMap<u32, usize>,
) -> (Table, usize) {
    let table_record = records[start];
    let level = table_record.level;
    let rows = u16_at(table_record.payload, 4).min(4096) as u16;
    let cols = u16_at(table_record.payload, 6).min(4096) as u16;
    let mut table = Table { rows, cols, cells: Vec::new() };
    let mut current: Option<Cell> = None;
    let mut i = start + 1;

    while i < end && records[i].level >= level {
        let record = records[i];
        if record.tag == TAG_TABLE && record.level == level {
            // 같은 레벨의 표가 또 나오면 여기서 끊습니다.
            break;
        }
        if record.tag == TAG_LIST_HEADER {
            if let Some(cell) = current.take() {
                table.cells.push(cell);
            }
            let row = u16_at(record.payload, 10) as u16;
            let col = u16_at(record.payload, 8) as u16;
            let col_span = u16_at(record.payload, 12).max(1) as u16;
            let row_span = u16_at(record.payload, 14).max(1) as u16;
            let width = u32_at(record.payload, 16);
            current = Some(Cell::new(row, col, row_span, col_span, width));
            i += 1;
            continue;
        }
        if record.tag == TAG_PARA_HEADER {
            let (para, next) = parse_paragraph(records, i, end, doc_info, doc, cf, images, by_bin);
            let cell = current.get_or_insert_with(|| Cell::new(0, 0, 1, 1, 0));
            if !para.is_empty() {
                cell.blocks.push(Block::P(para));
            }
            i = if next > i { next } else { i + 1 };
            continue;
        }
        if record.tag == TAG_CTRL_HEADER {
            let id = ctrl_id(record.payload);
            let ctrl_level = record.level;
            i += 1;
            if &id == b"tbl " {
                let mut j = i;
                while j < end && records[j].level > ctrl_level && records[j].tag != TAG_TABLE {
                    j += 1;
                }
                if j < end && records[j].tag == TAG_TABLE {
                    let (inner, next) =
                        parse_table(records, j, end, ctrl_level, doc_info, doc, cf, images, by_bin);
                    if !inner.cells.is_empty() {
                        let cell = current.get_or_insert_with(|| Cell::new(0, 0, 1, 1, 0));
                        cell.blocks.push(Block::Table(inner));
                    }
                    i = next.max(j + 1);
                }
            } else {
                i = skip_children(records, i, ctrl_level);
            }
            continue;
        }
        if record.tag == TAG_SHAPE_PICTURE {
            if let Some(block) = picture_block(record.payload, doc_info, cf, images, by_bin) {
                let cell = current.get_or_insert_with(|| Cell::new(0, 0, 1, 1, 0));
                cell.blocks.push(block);
            }
            i += 1;
            continue;
        }
        i += 1;
    }
    if let Some(cell) = current.take() {
        table.cells.push(cell);
    }
    // 같은 (행, 열)이 두 번 나오면 뒤엣것을 버립니다.
    let mut seen = std::collections::HashSet::new();
    table.cells.retain(|cell| seen.insert((cell.row, cell.col)));
    table.cells.sort_by_key(|c| (c.row, c.col));
    let _ = parent_level;
    (table, i)
}

/// 본문 글자 — UTF-16LE, 제어문자 정리.
pub fn text_from_payload(payload: &[u8]) -> String {
    text_and_map(payload).0
}

/// 글자와, 원본 워드 위치 → 글자 위치 지도.
///
/// HWP 는 문단 글자 모양(PARA_CHAR_SHAPE)을 글자 뒤에 두고 "몇 번째 글자부터"로
/// 가리킵니다. 제어문자를 걷어 내면 자리가 밀리므로 지도를 함께 만듭니다.
pub fn text_and_map(payload: &[u8]) -> (String, Vec<usize>) {
    let count = payload.len() / 2;
    let mut chars: Vec<char> = Vec::with_capacity(count);
    let mut map: Vec<usize> = vec![usize::MAX; count];
    let mut i = 0usize;
    while i < count {
        let at = i;
        let code = u16::from_le_bytes([payload[i * 2], payload[i * 2 + 1]]);
        i += 1;
        let mut keep = true;
        let ch: char;
        match code {
            0x0000 => {
                keep = false;
                ch = ' ';
            }
            0x0009 => ch = '\t', // 아래에서 공백 네 칸으로 폅니다
            0x000A | 0x000D => ch = '\n',
            0x0018 => {
                keep = false;
                ch = ' ';
            }
            0x001E | 0x001F => ch = ' ',
            c if c < 0x20 => {
                // 인라인/확장 컨트롤: 아이디 2워드 + 8바이트를 함께 건너뜁니다.
                keep = false;
                ch = ' ';
                i += 7;
            }
            c if (0xD800..0xDC00).contains(&c) => {
                let low = if i < count {
                    u16::from_le_bytes([payload[i * 2], payload[i * 2 + 1]])
                } else {
                    0
                };
                if (0xDC00..0xE000).contains(&low) {
                    let value = 0x10000
                        + (((c as u32) - 0xD800) << 10)
                        + ((low as u32) - 0xDC00);
                    ch = char::from_u32(value).unwrap_or('\u{FFFD}');
                    i += 1;
                } else {
                    ch = '\u{FFFD}';
                }
            }
            c => ch = char::from_u32(c as u32).unwrap_or('\u{FFFD}'),
        }
        if keep {
            map[at] = chars.len();
            if ch == '\t' {
                // 탭은 화면에서 보이도록 공백 네 칸으로 폅니다.
                chars.push(' ');
                chars.push(' ');
                chars.push(' ');
                chars.push(' ');
            } else {
                chars.push(ch);
            }
        }
    }
    (chars.into_iter().collect(), map)
}

/// 문단 하나의 글자를 모으고, 글자 모양 경계를 적용해 `Run` 목록으로 나눕니다.
#[derive(Default)]
struct TextBuilder {
    chars: Vec<char>,
    map: Vec<usize>,
}

impl TextBuilder {
    fn push(&mut self, payload: &[u8]) {
        let (text, map) = text_and_map(payload);
        let offset = self.chars.len();
        self.chars.extend(text.chars());
        for value in map {
            self.map.push(if value == usize::MAX { usize::MAX } else { value + offset });
        }
    }

    fn is_empty(&self) -> bool {
        self.chars.iter().all(|c| c.is_whitespace())
    }

    /// `shapes` 는 (원본 워드 위치, 글자 크기, 굵게).
    fn runs(&self, shapes: &[(u32, f32, bool)], default: (f32, bool)) -> Vec<crate::Run> {
        let mut spans: Vec<(usize, f32, bool)> = vec![(0, default.0, default.1)];
        for (position, size, bold) in shapes {
            let target = self
                .map
                .get(*position as usize)
                .copied()
                .unwrap_or(usize::MAX);
            let index = if target == usize::MAX { self.chars.len() } else { target };
            spans.push((index.min(self.chars.len()), *size, *bold));
        }
        spans.sort_by_key(|(index, _, _)| *index);
        let mut out: Vec<crate::Run> = Vec::new();
        for (order, (start, size, bold)) in spans.iter().enumerate() {
            let end = spans.get(order + 1).map(|(i, _, _)| *i).unwrap_or(self.chars.len());
            if end <= *start {
                continue;
            }
            let text: String = self.chars[*start..end].iter().collect();
            if text.is_empty() {
                continue;
            }
            match out.last_mut() {
                Some(last) if (last.size - size).abs() < 0.01 && last.bold == *bold => {
                    last.text.push_str(&text)
                }
                _ => out.push(crate::Run { text, size: *size, bold: *bold }),
            }
        }
        // 문단 끝 줄바꿈은 떼어 냅니다.
        while let Some(last) = out.last_mut() {
            let trimmed = last.text.trim_end_matches('\n').to_string();
            if trimmed.is_empty() {
                out.pop();
            } else {
                last.text = trimmed;
                break;
            }
        }
        out
    }
}

fn picture_block(
    payload: &[u8],
    doc_info: &DocInfo,
    cf: &CompoundFile,
    images: &mut Vec<Image>,
    by_bin: &mut HashMap<u32, usize>,
) -> Option<Block> {
    // 그림 개체 레코드의 빈 아이템 번호 — 5.1 대에서 한 바이트가 더 붙어 위치가 흔들립니다.
    // 알려진 자리부터 훑어 문서에 실제로 있는 번호일 때만 받아들입니다.
    let available = doc_info.bin_data.len() as u32;
    if available == 0 {
        return None;
    }
    let mut bin_id = 0u32;
    for offset in [71usize, 70, 69, 72] {
        if payload.len() > offset {
            let candidate = payload[offset] as u32;
            if candidate >= 1 && candidate <= available {
                bin_id = candidate;
                break;
            }
        }
    }
    if bin_id == 0 {
        if payload.len() > 68 {
            let candidate = u32_at(payload, 68);
            if candidate >= 1 && candidate <= available {
                bin_id = candidate;
            }
        }
    }
    if bin_id == 0 {
        // 번호를 못 읽으면 문서 순서대로 붙입니다.
        bin_id = (by_bin.len() as u32 + 1).min(available);
    }

    if let Some(&index) = by_bin.get(&bin_id) {
        return Some(Block::Image { index, width: 0, height: 0 });
    }
    let ext = doc_info
        .bin_data
        .iter()
        .find(|(id, _)| *id == bin_id)
        .map(|(_, ext)| ext.clone())
        .unwrap_or_default();
    let stream = match find_bin_stream(cf, bin_id, &ext) {
        Some(v) => v,
        None => {
            if std::env::var("HWP_DEBUG").is_ok() {
                eprintln!("[hwp] bin stream {} ({}) not found", bin_id, ext);
            }
            return None;
        }
    };
    let image = match decode_image(&format!("bin{bin_id}"), &stream, &ext) {
        Ok(v) => v,
        Err(e) => {
            if std::env::var("HWP_DEBUG").is_ok() {
                eprintln!("[hwp] image {} decode failed: {}", bin_id, e.message);
            }
            return None;
        }
    };
    let index = images.len();
    images.push(image);
    by_bin.insert(bin_id, index);
    Some(Block::Image { index, width: 0, height: 0 })
}

fn find_bin_stream(cf: &CompoundFile, bin_id: u32, ext: &str) -> Option<Vec<u8>> {
    for path in cf.paths() {
        let name = path.rsplit('/').next().unwrap_or(&path);
        let upper = name.to_ascii_uppercase();
        if !upper.starts_with("BIN") {
            continue;
        }
        let digits: String = upper[3..].chars().take_while(|c| c.is_ascii_digit()).collect();
        let number = digits.parse::<u32>().unwrap_or(0);
        if number != bin_id {
            continue;
        }
        if !ext.is_empty() {
            let lower = upper.to_ascii_lowercase();
            if !lower.ends_with(&ext.to_ascii_lowercase()) && !ext.is_empty() {
                // 확장자가 달라도 번호가 맞으면 그대로 씁니다.
            }
        }
        if let Some(bytes) = cf.stream(&path) {
            if !bytes.is_empty() {
                // 압축 문서는 BinData 스트림도 deflate 로 눌려 있습니다.
                if ImageKind::sniff(&bytes).is_some() || bmp::is_bmp(&bytes) {
                    return Some(bytes);
                }
                if let Ok(packed) = inflate(&bytes) {
                    if !packed.is_empty() {
                        return Some(packed);
                    }
                }
                return Some(bytes);
            }
        }
    }
    None
}

/// 그림 바이트를 앱이 바로 쓸 수 있는 형태로. BMP 는 RGBA 로 풉니다.
pub fn decode_image(id: &str, bytes: &[u8], ext: &str) -> Result<Image> {
    if let Some(kind) = ImageKind::sniff(bytes) {
        let (w, h) = hwpx::image_size(bytes, kind);
        return Ok(Image { id: id.to_string(), kind, w, h, data: bytes.to_vec() });
    }
    if bmp::is_bmp(bytes) || ext.eq_ignore_ascii_case("bmp") {
        let bitmap = bmp::decode(bytes)?;
        let data_uri = format!("{}x{}{}", bitmap.width, bitmap.height, "-rgba");
        let _ = data_uri;
        return Ok(Image {
            id: id.to_string(),
            kind: ImageKind::Rgba,
            w: bitmap.width,
            h: bitmap.height,
            data: bitmap.pixels,
        });
    }
    err(format!("{ext} 그림은 아직 표시하지 못해요."))
}
