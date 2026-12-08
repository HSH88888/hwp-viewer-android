//! `.hwp` (HWP 5.0) 읽기 — OLE2 그릇 안의 `DocInfo` · `BodyText/Section*` 레코드.
//!
//! 본문은 레코드 나무입니다. 문단(PARA_HEADER/PARA_TEXT), 표(CTRL 'tbl ' → TABLE →
//! LIST_HEADER 셀), 그림(SHAPE_COMPONENT_PICTURE), 글상자(CTRL 'gso '), 구역 정의('secd'),
//! 머리말/꼬리말('head'/'foot')을 차례로 따라가며 구조로 바꿉니다.
//!
//! 글자 모양(CHAR_SHAPE)·문단 모양(PARA_SHAPE)·테두리/배경(BORDER_FILL)·글꼴(FACE_NAME)은
//! `DocInfo` 에서 먼저 읽어 두고, 본문이 그 아이디로 가리킵니다.

use crate::bmp;
use crate::cfb::CompoundFile;
use crate::style;
use crate::{
    err, Align, Block, Border, Cell, CellStyle, CharStyle, Doc, Error, Image, ImageKind, PageSetup,
    Para, ParaStyle, Result, Run, Table, VAlign,
};
use flate2::read::DeflateDecoder;
use std::collections::HashMap;
use std::io::Read;

// 본문 레코드 태그
const TAG_PARA_HEADER: u32 = 66;
const TAG_PARA_TEXT: u32 = 67;
const TAG_PARA_CHAR_SHAPE: u32 = 68;
const TAG_CTRL_HEADER: u32 = 71;
const TAG_LIST_HEADER: u32 = 72;
const TAG_PAGE_DEF: u32 = 73;
const TAG_TABLE: u32 = 77;
const TAG_SHAPE_PICTURE: u32 = 85;

// DocInfo 레코드 태그
const TAG_BIN_DATA: u32 = 18;
const TAG_FACE_NAME: u32 = 19;
const TAG_BORDER_FILL: u32 = 20;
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

fn i32_at(data: &[u8], at: usize) -> i32 {
    u32_at(data, at) as i32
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

#[derive(Default)]
struct DocInfo {
    char_shapes: Vec<CharStyle>,
    para_shapes: Vec<ParaStyle>,
    border_fills: Vec<CellStyle>,
    fonts: Vec<String>,
    bin_data: Vec<(u32, String)>,
}

impl DocInfo {
    fn char_style(&self, id: usize, fallback: &CharStyle) -> CharStyle {
        self.char_shapes.get(id).cloned().unwrap_or_else(|| fallback.clone())
    }

    fn para_style(&self, id: usize) -> ParaStyle {
        self.para_shapes.get(id).cloned().unwrap_or_default()
    }

    fn cell_style(&self, id: usize) -> CellStyle {
        // 문서 안의 테두리/배경 아이디는 1부터 시작합니다(1 = 첫 레코드).
        // 0 은 "지정 없음" 이므로 기본 모양을 씁니다.
        if id == 0 {
            return CellStyle::default();
        }
        self.border_fills.get(id - 1).cloned().unwrap_or_default()
    }

    fn default_char(&self) -> CharStyle {
        self.char_shapes
            .first()
            .cloned()
            .unwrap_or_else(|| CharStyle::plain(10.0))
    }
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

    let default = doc_info.default_char();
    let mut context = Context {
        info: &doc_info,
        cf: &cf,
        images: Vec::new(),
        by_bin: HashMap::new(),
        default,
    };

    // 구역(섹션)을 차례로 읽습니다. Section0 이 없으면 잘못된 파일입니다.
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
        let mut i = 0usize;
        while i < records.len() {
            let record = records[i];
            match record.tag {
                TAG_PARA_HEADER => {
                    let (para, mut extra, next) =
                        parse_paragraph(&records, i, &mut context, &mut doc);
                    // 빈 문단은 지면에 흘리지 않습니다(표 칸·글상자만 한 줄로 남깁니다).
                    if !para.is_empty() {
                        doc.blocks.push(Block::P(para));
                    }
                    doc.blocks.append(&mut extra);
                    i = if next > i { next } else { i + 1 };
                }
                TAG_TABLE => {
                    let (table, next) = parse_table(&records, i, &mut context, &mut doc);
                    doc.blocks.push(Block::Table(table));
                    i = if next > i { next } else { i + 1 };
                }
                _ => i += 1,
            }
        }
        section_index += 1;
        if section_index > 512 {
            break;
        }
    }
    if !seen_section {
        return err("본문(BodyText)이 없는 문서예요.");
    }
    doc.images = context.images;
    if doc.blocks.is_empty() {
        doc.blocks.push(Block::P(Para::new(ParaStyle::default())));
    }
    Ok(doc)
}

fn read_doc_info(buffer: &[u8]) -> DocInfo {
    let mut info = DocInfo::default();
    let mut pending: Vec<&[u8]> = Vec::new();
    for record in records(buffer) {
        match record.tag {
            TAG_FACE_NAME => {
                let name = face_name(record.payload);
                info.fonts.push(name);
            }
            TAG_CHAR_SHAPE => pending.push(record.payload),
            TAG_PARA_SHAPE => {
                info.para_shapes.push(read_para_shape(record.payload));
            }
            TAG_BORDER_FILL => {
                info.border_fills.push(read_border_fill(record.payload));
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
                info.bin_data.push((id, ext));
            }
            _ => {}
        }
    }
    // 글꼴 목록이 다 읽힌 뒤에야 글자 모양의 글꼴 계열을 가릴 수 있습니다.
    for payload in pending {
        info.char_shapes.push(read_char_shape(payload, &info.fonts));
    }
    if info.char_shapes.is_empty() {
        info.char_shapes.push(CharStyle::plain(10.0));
    }
    if info.para_shapes.is_empty() {
        info.para_shapes.push(ParaStyle::default());
    }
    info
}

fn face_name(payload: &[u8]) -> String {
    // BYTE 속성, WORD 이름 길이, 이름(UTF-16LE) …
    if payload.len() < 4 {
        return String::new();
    }
    let length = u16_at(payload, 1) as usize;
    let mut units = Vec::new();
    for i in 0..length.min(128) {
        let at = 3 + i * 2;
        if at + 2 > payload.len() {
            break;
        }
        units.push(u16_at(payload, at) as u16);
    }
    String::from_utf16_lossy(&units)
}

fn read_char_shape(payload: &[u8], fonts: &[String]) -> CharStyle {
    let base = i32_at(payload, 42);
    let size = if (50..=409600).contains(&base) { base as f32 / 100.0 } else { 10.0 };
    let attr = u32_at(payload, 46);
    let font_id = u16_at(payload, 0) as usize;
    let sans = fonts.get(font_id).map(|n| style::is_sans_font(n)).unwrap_or(false);
    let text_raw = u32_at(payload, 52);
    let color = if text_raw == 0xFFFF_FFFF { 0 } else { style::colorref_rgb(text_raw) };
    let shade_raw = u32_at(payload, 60);
    let shade = if shade_raw == 0xFFFF_FFFF || shade_raw == 0 {
        None
    } else {
        Some(style::colorref_rgb(shade_raw))
    };
    CharStyle {
        size: if size <= 0.0 { 10.0 } else { size },
        bold: (attr >> 1) & 0x1 != 0,
        italic: attr & 0x1 != 0,
        underline: (attr >> 2) & 0x3 != 0,
        strike: (attr >> 18) & 0x7 != 0,
        color,
        shade,
        sans,
        page_num: false,
    }
}

fn read_para_shape(payload: &[u8]) -> ParaStyle {
    let attr = u32_at(payload, 0);
    let mut style = ParaStyle {
        align: Align::from_hwp(attr),
        margin_left: i32_at(payload, 4) as f32,
        margin_right: i32_at(payload, 8) as f32,
        indent: i32_at(payload, 12) as f32,
        space_before: i32_at(payload, 16) as f32,
        space_after: i32_at(payload, 20) as f32,
        line_spacing: 160.0,
        line_fixed: false,
    };
    // 줄 간격은 PARA_SHAPE 의 24번 자리(UINT32) 하나입니다.
    // 600 이하면 %(백분율), 그보다 크면 1/7200 인치 고정값(HWPUNIT)입니다.
    let raw = u32_at(payload, 24);
    if raw > 0 && raw <= 600 {
        style.line_spacing = raw as f32;
    } else if raw > 600 {
        style.line_spacing = raw.min(20000) as f32;
        style.line_fixed = true;
    }
    style.space_before = style.space_before.max(0.0);
    style.space_after = style.space_after.max(0.0);
    style
}

fn read_border_fill(payload: &[u8]) -> CellStyle {
    let mut style = CellStyle::default();
    // BORDER_FILL = [속성 2바이트] + [테두리 5개 × (종류 1 · 굵기 1 · 색 4)] + [채우기 종류 4] + [채우기 색 4]…
    // 테두리 하나가 6바이트씩 이어지고, 왼쪽·오른쪽·위·아래 순서로 놓입니다.
    for side in 0..4 {
        let at = 2 + side * 6;
        let kind_code = payload.get(at).copied().unwrap_or(255);
        let width_code = payload.get(at + 1).copied().unwrap_or(1);
        style.borders[side] = Border {
            kind: style::border_kind_from_hwp(kind_code),
            width: style::border_width_mm(width_code),
            color: style::colorref_rgb(u32_at(payload, at + 2)),
        };
    }
    // 채우기는 테두리 다음(32바이트 자리)부터 — 채우기 종류의 0번 비트(1)가
    // 서 있으면 단색 채우기이고, 그 뒤에 배경색·무늬색·무늬 종류가 붙습니다.
    // 0(채우기 없음)이면 배경을 칠하지 않습니다(흰 종이가 그대로 보입니다).
    let fill_type = u32_at(payload, 32);
    if fill_type & 0x01 != 0 {
        style.fill = Some(style::colorref_rgb(u32_at(payload, 36)));
    }
    style
}

/// 레코드 나무를 훑는 동안 함께 들고 다니는 것들.
struct Context<'a> {
    info: &'a DocInfo,
    cf: &'a CompoundFile<'a>,
    images: Vec<Image>,
    by_bin: HashMap<u32, usize>,
    default: CharStyle,
}

fn parse_paragraph(
    records: &[Record],
    start: usize,
    ctx: &mut Context,
    doc: &mut Doc,
) -> (Para, Vec<Block>, usize) {
    let header = records[start];
    let level = header.level;
    let shape_id = u16_at(header.payload, 8) as usize;
    let style = ctx.info.para_style(shape_id);
    let mut para = Para::new(style);
    // 문단 헤더의 12번째 바이트는 단 나누기 종류입니다(표 59).
    // 0x01 구역 · 0x02 다단 · 0x04 쪽 · 0x08 단 — 쪽 나누기만 지면에 반영합니다.
    para.page_break = header.payload.get(11).copied().unwrap_or(0) & 0x04 != 0;
    let mut builder = TextBuilder::default();
    let mut shapes: Vec<(u32, CharStyle)> = Vec::new();
    let mut extra: Vec<Block> = Vec::new();
    let mut i = start + 1;

    while i < records.len() && records[i].level > level {
        let record = records[i];
        match record.tag {
            TAG_PARA_TEXT => {
                builder.push(record.payload);
                i += 1;
            }
            TAG_PARA_CHAR_SHAPE => {
                let count = record.payload.len() / 8;
                for at in 0..count {
                    let position = u32_at(record.payload, at * 8);
                    let id = u32_at(record.payload, at * 8 + 4) as usize;
                    let style = ctx.info.char_style(id, &ctx.default);
                    shapes.push((position, style));
                }
                i += 1;
            }
            TAG_CTRL_HEADER => {
                let id = ctrl_id(record.payload);
                let ctrl_level = record.level;
                i += 1;
                let mut handled = false;
                match &id {
                    b"tbl " => {
                        let mut j = i;
                        while j < records.len()
                            && records[j].level > ctrl_level
                            && records[j].tag != TAG_TABLE
                        {
                            j += 1;
                        }
                        if j < records.len() && records[j].tag == TAG_TABLE {
                            let (table, next) = parse_table(records, j, ctx, doc);
                            if !table.cells.is_empty() {
                                extra.push(Block::Table(table));
                            }
                            i = next.max(j + 1);
                            handled = true;
                        }
                    }
                    b"secd" => {
                        let limit = skip_children(records, i, ctrl_level);
                        let mut j = i;
                        while j < limit {
                            if records[j].tag == TAG_PAGE_DEF {
                                doc.page = read_page_def(records[j].payload);
                                break;
                            }
                            j += 1;
                        }
                        i = limit;
                        handled = true;
                    }
                    b"head" | b"foot" => {
                        let limit = skip_children(records, i, ctrl_level);
                        let mut blocks = Vec::new();
                        let mut j = i;
                        while j < limit {
                            if records[j].tag == TAG_PARA_HEADER {
                                let (inner, mut inner_extra, next) =
                                    parse_paragraph(records, j, ctx, doc);
                                if !inner.is_empty() {
                                    blocks.push(Block::P(inner));
                                }
                                blocks.append(&mut inner_extra);
                                j = next.max(j + 1);
                            } else {
                                j += 1;
                            }
                        }
                        if &id == b"head" {
                            if doc.header.is_empty() {
                                doc.header = blocks;
                            }
                        } else if doc.footer.is_empty() {
                            doc.footer = blocks;
                        }
                        i = limit;
                        handled = true;
                    }
                    b"pgnp" => {
                        doc.page_number = true;
                        i = skip_children(records, i, ctrl_level);
                        handled = true;
                    }
                    b"gso " => {
                        let limit = skip_children(records, i, ctrl_level);
                        let mut frame: Vec<Block> = Vec::new();
                        let mut pictures: Vec<Block> = Vec::new();
                        let mut j = i;
                        while j < limit {
                            let inner = records[j];
                            if inner.tag == TAG_SHAPE_PICTURE {
                                if let Some(block) = picture_block(inner.payload, ctx) {
                                    pictures.push(block);
                                }
                                j += 1;
                                continue;
                            }
                            if inner.tag == TAG_PARA_HEADER {
                                let (text_para, mut inner_extra, next) =
                                    parse_paragraph(records, j, ctx, doc);
                                if !text_para.is_empty() {
                                    frame.push(Block::P(text_para));
                                }
                                frame.append(&mut inner_extra);
                                j = next.max(j + 1);
                                continue;
                            }
                            j += 1;
                        }
                        // 그림이 있으면 그림을, 글상자 글이 있으면 글상자를 남깁니다.
                        if !pictures.is_empty() {
                            extra.append(&mut pictures);
                        }
                        if !frame.is_empty() {
                            extra.push(Block::Frame { width: 0, height: 0, blocks: frame });
                        }
                        i = limit;
                        handled = true;
                    }
                    _ => {}
                }
                if !handled {
                    // 각주·메모 등은 지면에 그대로 흐르지 않으므로 건너뜁니다.
                    i = skip_children(records, i, ctrl_level);
                }
            }
            TAG_SHAPE_PICTURE => {
                if let Some(block) = picture_block(record.payload, ctx) {
                    extra.push(block);
                }
                i += 1;
            }
            _ => i += 1,
        }
    }

    if !builder.is_empty() {
        para.runs = builder.runs(&shapes, &ctx.default);
    } else if let Some((_, style)) = shapes.first() {
        // 빈 문단도 한 줄을 차지합니다 — 글자 크기만이라도 들고 있어야 줄 높이를 압니다.
        para.runs.push(Run { text: String::new(), style: style.clone() });
    }
    (para, extra, i)
}

fn read_page_def(payload: &[u8]) -> PageSetup {
    if payload.len() < 36 {
        return PageSetup::default();
    }
    let width = u32_at(payload, 0);
    let height = u32_at(payload, 4);
    let attr = u32_at(payload, 36);
    let mut page = PageSetup {
        width: if width > 1000 { width } else { 59528 },
        height: if height > 1000 { height } else { 84188 },
        left: u32_at(payload, 8).min(20000),
        right: u32_at(payload, 12).min(20000),
        top: u32_at(payload, 16).min(20000),
        bottom: u32_at(payload, 20).min(20000),
        header: u32_at(payload, 24).min(20000),
        footer: u32_at(payload, 28).min(20000),
        gutter: u32_at(payload, 32).min(20000),
        landscape: attr & 0x1 != 0,
    };
    if page.landscape && page.width < page.height {
        std::mem::swap(&mut page.width, &mut page.height);
    }
    page
}

fn parse_table(
    records: &[Record],
    start: usize,
    ctx: &mut Context,
    doc: &mut Doc,
) -> (Table, usize) {
    let table_record = records[start];
    let level = table_record.level;
    let rows = u16_at(table_record.payload, 4).min(4096) as u16;
    let cols = u16_at(table_record.payload, 6).min(4096) as u16;
    let spacing = u16_at(table_record.payload, 8) as f32;
    let mut table = Table {
        rows,
        cols,
        cells: Vec::new(),
        col_widths: Vec::new(),
        cell_spacing: spacing,
    };
    let mut current: Option<Cell> = None;
    let mut i = start + 1;

    while i < records.len() && records[i].level >= level {
        let record = records[i];
        if record.tag == TAG_TABLE && record.level == level {
            break;
        }
        if record.tag == TAG_LIST_HEADER {
            if let Some(cell) = current.take() {
                table.cells.push(cell);
            }
            let payload = record.payload;
            let cell_attr = u32_at(payload, 2);
            let col = u16_at(payload, 8) as u16;
            let row = u16_at(payload, 10) as u16;
            let col_span = u16_at(payload, 12).max(1) as u16;
            let row_span = u16_at(payload, 14).max(1) as u16;
            let width = u32_at(payload, 16);
            let height = u32_at(payload, 20);
            let border_id = u16_at(payload, 32) as usize;
            let mut cell = Cell::new(row, col, row_span, col_span, width);
            cell.height = height;
            cell.style = ctx.info.cell_style(border_id);
            cell.style.valign = VAlign::from_hwp(cell_attr);
            cell.style.padding = [
                u16_at(payload, 24) as f32,
                u16_at(payload, 26) as f32,
                u16_at(payload, 28) as f32,
                u16_at(payload, 30) as f32,
            ];
            current = Some(cell);
            i += 1;
            continue;
        }
        if record.tag == TAG_PARA_HEADER {
            let (para, mut extra, next) = parse_paragraph(records, i, ctx, doc);
            let cell = current.get_or_insert_with(|| Cell::new(0, 0, 1, 1, 0));
            if !para.is_empty() {
                cell.blocks.push(Block::P(para));
            }
            cell.blocks.append(&mut extra);
            i = if next > i { next } else { i + 1 };
            continue;
        }
        if record.tag == TAG_CTRL_HEADER {
            let id = ctrl_id(record.payload);
            let ctrl_level = record.level;
            i += 1;
            if &id == b"tbl " {
                let mut j = i;
                while j < records.len() && records[j].level > ctrl_level && records[j].tag != TAG_TABLE
                {
                    j += 1;
                }
                if j < records.len() && records[j].tag == TAG_TABLE {
                    let (inner, next) = parse_table(records, j, ctx, doc);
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
            if let Some(block) = picture_block(record.payload, ctx) {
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

    // 열 폭 — 칸 폭을 병합 개수로 나눠 가장 넓은 값을 씁니다.
    let cols_n = table.cols.max(1) as usize;
    let mut widths = vec![0u32; cols_n];
    for cell in &table.cells {
        let share = cell.width / cell.col_span.max(1) as u32;
        let col = cell.col as usize;
        if col < cols_n && share > widths[col] {
            widths[col] = share;
        }
    }
    table.col_widths = widths;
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
                    let value = 0x10000 + (((c as u32) - 0xD800) << 10) + ((low as u32) - 0xDC00);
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

    /// `shapes` 는 (원본 워드 위치, 글자 모양).
    fn runs(&self, shapes: &[(u32, CharStyle)], default: &CharStyle) -> Vec<Run> {
        let mut spans: Vec<(usize, CharStyle)> = vec![(0, default.clone())];
        for (position, style) in shapes {
            let target = self.map.get(*position as usize).copied().unwrap_or(usize::MAX);
            let index = if target == usize::MAX { self.chars.len() } else { target };
            spans.push((index.min(self.chars.len()), style.clone()));
        }
        spans.sort_by_key(|(index, _)| *index);
        let mut out: Vec<Run> = Vec::new();
        for (order, (start, style)) in spans.iter().enumerate() {
            let end = spans.get(order + 1).map(|(i, _)| *i).unwrap_or(self.chars.len());
            if end <= *start {
                continue;
            }
            let text: String = self.chars[*start..end].iter().collect();
            if text.is_empty() {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.style.same_look(style) => last.text.push_str(&text),
                _ => out.push(Run { text, style: style.clone() }),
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

fn picture_block(payload: &[u8], ctx: &mut Context) -> Option<Block> {
    // 그림 개체 레코드의 빈 아이템 번호 — 5.1 대에서 한 바이트가 더 붙어 위치가 흔들립니다.
    // 알려진 자리부터 훑어 문서에 실제로 있는 번호일 때만 받아들입니다.
    let available = ctx.info.bin_data.len() as u32;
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
    if bin_id == 0 && payload.len() > 68 {
        let candidate = u32_at(payload, 68);
        if candidate >= 1 && candidate <= available {
            bin_id = candidate;
        }
    }
    if bin_id == 0 {
        bin_id = (ctx.by_bin.len() as u32 + 1).min(available);
    }

    if let Some(&index) = ctx.by_bin.get(&bin_id) {
        return Some(Block::Image { index, width: 0, height: 0 });
    }
    let ext = ctx
        .info
        .bin_data
        .iter()
        .find(|(id, _)| *id == bin_id)
        .map(|(_, ext)| ext.clone())
        .unwrap_or_default();
    let stream = match find_bin_stream(ctx.cf, bin_id) {
        Some(v) => v,
        None => return None,
    };
    let image = match decode_image(&format!("bin{bin_id}"), &stream, &ext) {
        Ok(v) => v,
        Err(_) => return None,
    };
    let index = ctx.images.len();
    ctx.images.push(image);
    ctx.by_bin.insert(bin_id, index);
    Some(Block::Image { index, width: 0, height: 0 })
}

fn find_bin_stream(cf: &CompoundFile, bin_id: u32) -> Option<Vec<u8>> {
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
        let (w, h) = crate::hwpx::image_size(bytes, kind);
        return Ok(Image { id: id.to_string(), kind, w, h, data: bytes.to_vec() });
    }
    if bmp::is_bmp(bytes) || ext.eq_ignore_ascii_case("bmp") {
        let bitmap = bmp::decode(bytes)?;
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
