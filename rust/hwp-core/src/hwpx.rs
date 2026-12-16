//! `.hwpx` (HWPX) 읽기 — ZIP 안의 `Contents/header.xml` · `Contents/section*.xml` · `BinData/*`.
//!
//! `header.xml` 의 `charPr`(크기·굵기·기울임·밑줄·취소선·글자색·음영) · `paraPr`(정렬·여백·
//! 줄간격) · `borderFill`(테두리·배경) 을 먼저 읽어 두고, `section*.xml` 의
//! `<hp:p>`(문단) → `<hp:run>` → `<hp:t>`(글자)·`<hp:tbl>`(표)·`<hp:pic>`(그림)·`<hp:drawText>`
//! (글상자)를 문서 순서대로 펼칩니다.

use crate::hwp::decode_image;
use crate::style;
use crate::xml::{self, Tree};
use crate::zip::Zip;
use crate::{
    err, Align, Block, Border, Cell, CellStyle, CharStyle, Doc, Image, ImageKind, PageSetup, Para,
    ParaStyle, Result, Table, VAlign,
};
use std::collections::HashMap;

const MAX_DEPTH: usize = 64;

#[derive(Default)]
struct Styles {
    chars: HashMap<u32, CharStyle>,
    paras: HashMap<u32, ParaStyle>,
    fills: HashMap<u32, CellStyle>,
    default_char: CharStyle,
}

impl Styles {
    fn char_style(&self, id: u32) -> CharStyle {
        self.chars.get(&id).cloned().unwrap_or_else(|| self.default_char.clone())
    }

    fn para_style(&self, id: u32) -> ParaStyle {
        self.paras.get(&id).cloned().unwrap_or_default()
    }

    fn fill(&self, id: u32) -> CellStyle {
        self.fills.get(&id).cloned().unwrap_or_default()
    }
}

pub fn parse(data: &[u8]) -> Result<Doc> {
    let zip = Zip::open(data)?;

    let sections = section_files(&zip);
    if sections.is_empty() {
        if zip.get("Contents/header.xml").is_some() {
            return err("HWPX 안에 본문(section)이 없어요. 배포용 문서이거나 빈 문서예요.");
        }
        return err("HWPX 구조가 아니에요(Contents 폴더가 없어요).");
    }

    let mut doc = Doc::new("hwpx");
    doc.version = read_version(&zip).unwrap_or_default();
    let manifest = read_manifest(&zip);
    doc.title = read_title(&zip);
    let styles = read_styles(&zip);

    for name in sections {
        let source = match zip.get_string(&name) {
            Some(v) => v,
            None => continue,
        };
        let tree = xml::parse(&source)?;
        let mut scratch = Doc::new("hwpx");
        let mut context = Context {
            zip: &zip,
            manifest: &manifest,
            styles: &styles,
            images: Vec::new(),
            by_id: HashMap::new(),
            page_done: false,
        };
        let mut blocks = Vec::new();
        collect_blocks(&tree, tree.root, &mut context, &mut blocks, 0, &mut scratch);
        // 첫 구역의 용지·머리말·꼬리말만 문서 전체 설정으로 씁니다.
        if doc.page == PageSetup::default() && scratch.page != PageSetup::default() {
            doc.page = scratch.page.clone();
        } else if !context.page_done && scratch.page != PageSetup::default() {
            doc.page = scratch.page.clone();
        }
        if doc.header.is_empty() {
            doc.header = scratch.header.clone();
        }
        if doc.footer.is_empty() {
            doc.footer = scratch.footer.clone();
        }
        // 이미지 번호는 문서 전체에서 이어지도록 다시 매깁니다.
        let offset = doc.images.len();
        let mut remap: HashMap<usize, usize> = HashMap::new();
        for local in 0..context.images.len() {
            remap.insert(local, offset + local);
        }
        for block in &mut blocks {
            remap_images(block, &remap);
        }
        for block in &mut doc.header {
            remap_images(block, &remap);
        }
        for block in &mut doc.footer {
            remap_images(block, &remap);
        }
        doc.images.extend(context.images);
        doc.blocks.extend(blocks);
    }
    if doc.blocks.is_empty() {
        doc.blocks.push(Block::P(Para::new(ParaStyle::default())));
    }
    Ok(doc)
}

fn remap_images(block: &mut Block, remap: &HashMap<usize, usize>) {
    match block {
        Block::Image { index, .. } => {
            if let Some(next) = remap.get(index) {
                *index = *next;
            }
        }
        Block::Table(table) => {
            for cell in &mut table.cells {
                for inner in &mut cell.blocks {
                    remap_images(inner, remap);
                }
            }
        }
        Block::Frame { blocks, .. } => {
            for inner in blocks {
                remap_images(inner, remap);
            }
        }
        Block::P(_) => {}
    }
}

fn section_files(zip: &Zip) -> Vec<String> {
    let mut files: Vec<(u32, String)> = zip
        .starting_with("Contents/section")
        .into_iter()
        .filter(|name| name.ends_with(".xml"))
        .map(|name| {
            let digits: String = name
                .trim_start_matches("Contents/section")
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            (digits.parse::<u32>().unwrap_or(0), name)
        })
        .collect();
    files.sort_by_key(|(index, _)| *index);
    files.into_iter().map(|(_, name)| name).collect()
}

fn read_version(zip: &Zip) -> Option<String> {
    let text = zip.get_string("version.xml")?;
    let tree = xml::parse(&text).ok()?;
    find_first(&tree, "HCFVersion").and_then(|idx| {
        let node = tree.node(idx);
        let major = node.attr("major").unwrap_or("5");
        let minor = node.attr("minor").unwrap_or("1");
        let micro = node.attr("micro").unwrap_or("0");
        Some(format!("{major}.{minor}.{micro}"))
    })
}

fn read_title(zip: &Zip) -> Option<String> {
    let text = zip.get_string("Contents/content.hpf")?;
    let tree = xml::parse(&text).ok()?;
    let idx = find_first(&tree, "title")?;
    let title = deep_text(&tree, idx).trim().to_string();
    if title.is_empty() {
        None
    } else {
        Some(title)
    }
}

fn read_manifest(zip: &Zip) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let text = match zip.get_string("Contents/content.hpf") {
        Some(v) => v,
        None => return out,
    };
    let tree = match xml::parse(&text) {
        Ok(t) => t,
        Err(_) => return out,
    };
    for node in tree.nodes.iter() {
        if node.name == "item" {
            if let (Some(id), Some(href)) = (node.attr("id"), node.attr("href")) {
                out.insert(id.to_string(), href.to_string());
            }
        }
    }
    out
}

fn read_styles(zip: &Zip) -> Styles {
    let mut styles = Styles::default();
    styles.default_char = CharStyle::plain(10.0);
    let text = match zip.get_string("Contents/header.xml") {
        Some(v) => v,
        None => return styles,
    };
    let tree = match xml::parse(&text) {
        Ok(t) => t,
        Err(_) => return styles,
    };

    // 글꼴 계열 — 한글 글꼴 아이디별로 고딕인지.
    let mut fonts: HashMap<u32, bool> = HashMap::new();
    for node in tree.nodes.iter() {
        if node.name != "fontface" || node.attr_or("lang", "") != "HANGUL" {
            continue;
        }
        for child in &node.children {
            let font = tree.node(*child);
            if font.name != "font" {
                continue;
            }
            let id = font.attr_u32("id").unwrap_or(0);
            let face = font.attr_or("face", "");
            let mut sans = style::is_sans_font(&face);
            for part in &font.children {
                let info = tree.node(*part);
                if info.name == "typeInfo" {
                    if let Some(family) = info.attr("familyType") {
                        sans = style::is_sans_family(family) || sans;
                    }
                }
            }
            fonts.insert(id, sans);
        }
    }

    for node in tree.nodes.iter() {
        match node.name.as_str() {
            "charPr" => {
                let id = node.attr_u32("id").unwrap_or(0);
                let style = read_char_pr(&tree, node, &fonts);
                if id == 0 {
                    styles.default_char = style.clone();
                }
                styles.chars.insert(id, style);
            }
            "paraPr" => {
                let id = node.attr_u32("id").unwrap_or(0);
                styles.paras.insert(id, read_para_pr(&tree, node));
            }
            "borderFill" => {
                let id = node.attr_u32("id").unwrap_or(0);
                styles.fills.insert(id, read_border_fill(&tree, node));
            }
            _ => {}
        }
    }
    styles
}

fn read_char_pr(tree: &Tree, node: &xml::Node, fonts: &HashMap<u32, bool>) -> CharStyle {
    let height = node.attr("height").and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(1000.0);
    let size = if (50.0..=409600.0).contains(&height) { height / 100.0 } else { 10.0 };
    let color = node.attr("textColor").and_then(style::parse_hex).unwrap_or(0);
    let shade = node
        .attr("shadeColor")
        .filter(|v| !v.eq_ignore_ascii_case("none"))
        .and_then(style::parse_hex);
    let mut bold = false;
    let mut italic = false;
    let mut underline = node
        .attr("underline")
        .map(|v| v != "NONE" && !v.is_empty())
        .unwrap_or(false);
    let mut strike = node
        .attr("strikeout")
        .map(|v| v != "NONE" && !v.is_empty())
        .unwrap_or(false);
    let mut sans = false;
    let mut spacing = 0.0f32;
    let mut ratio = 100.0f32;
    let mut superscript = false;
    let mut subscript = false;
    for child in &node.children {
        let part = tree.node(*child);
        match part.name.as_str() {
            "bold" => bold = true,
            "italic" => italic = true,
            "underline" => {
                underline = part.attr_or("type", "BOTTOM") != "NONE";
            }
            "strikeout" => {
                strike = part.attr_or("shape", "SOLID") != "NONE";
            }
            "fontRef" => {
                let id = part.attr_u32("hangul").unwrap_or(0);
                sans = fonts.get(&id).copied().unwrap_or(false);
            }
            "spacing" => {
                spacing = part
                    .attr("hangul")
                    .and_then(|v| v.trim().parse::<f32>().ok())
                    .unwrap_or(0.0)
                    .clamp(-50.0, 50.0);
            }
            "ratio" => {
                let value = part
                    .attr("hangul")
                    .and_then(|v| v.trim().parse::<f32>().ok())
                    .unwrap_or(100.0);
                if (50.0..=200.0).contains(&value) {
                    ratio = value;
                }
            }
            "supscript" => superscript = true,
            "subscript" => subscript = true,
            _ => {}
        }
    }
    CharStyle {
        size: if size <= 0.0 { 10.0 } else { size },
        bold,
        italic,
        underline,
        strike,
        color,
        shade,
        sans,
        spacing,
        ratio,
        superscript,
        subscript,
        page_num: false,
    }
}

fn read_para_pr(tree: &Tree, node: &xml::Node) -> ParaStyle {
    let mut style = ParaStyle::default();
    for child in &node.children {
        let part = tree.node(*child);
        match part.name.as_str() {
            "align" => style.align = Align::from_hwpx(&part.attr_or("horizontal", "JUSTIFY")),
            "margin" => {
                for item in &part.children {
                    let value = tree.node(*item);
                    let number: f32 = value
                        .attr("value")
                        .and_then(|v| v.trim().parse::<f32>().ok())
                        .unwrap_or(0.0);
                    match value.name.as_str() {
                        "intent" => style.indent = number,
                        "left" => style.margin_left = number,
                        "right" => style.margin_right = number,
                        "prev" => style.space_before = number,
                        "next" => style.space_after = number,
                        _ => {}
                    }
                }
            }
            "lineSpacing" => {
                let kind = part.attr_or("type", "PERCENT");
                let value: f32 = part
                    .attr("value")
                    .and_then(|v| v.trim().parse::<f32>().ok())
                    .unwrap_or(160.0);
                style.line_spacing = if kind == "PERCENT" {
                    value.clamp(50.0, 400.0)
                } else {
                    // 고정값은 HWPUNIT 그대로 두고 표시만 따로 합니다.
                    style.line_fixed = true;
                    value.clamp(100.0, 20000.0)
                };
            }
            _ => {}
        }
    }
    style
}

fn read_border_fill(tree: &Tree, node: &xml::Node) -> CellStyle {
    let mut style = CellStyle::default();
    for child in &node.children {
        let part = tree.node(*child);
        let index = match part.name.as_str() {
            "leftBorder" => 0,
            "rightBorder" => 1,
            "topBorder" => 2,
            "bottomBorder" => 3,
            "fillBrush" => {
                for brush in &part.children {
                    let item = tree.node(*brush);
                    if item.name == "winBrush" {
                        if let Some(face) = item.attr("faceColor").and_then(style::parse_hex) {
                            style.fill = Some(face);
                        }
                    }
                }
                continue;
            }
            _ => continue,
        };
        let kind = style::border_kind_from_hwpx(&part.attr_or("type", "NONE"));
        let width = part.attr("width").map(style::parse_width_mm).unwrap_or(0.12);
        let color = part.attr("color").and_then(style::parse_hex).unwrap_or(0);
        style.borders[index] = Border { kind, width, color };
    }
    style
}

struct Context<'a> {
    zip: &'a Zip,
    manifest: &'a HashMap<String, String>,
    styles: &'a Styles,
    images: Vec<Image>,
    by_id: HashMap<String, usize>,
    page_done: bool,
}

fn collect_blocks(
    tree: &Tree,
    index: usize,
    context: &mut Context,
    out: &mut Vec<Block>,
    depth: usize,
    doc: &mut Doc,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let node = tree.node(index);
    match node.name.as_str() {
        "p" => parse_paragraph(tree, index, context, out, depth, doc),
        "tbl" => {
            if let Some(table) = parse_table(tree, index, context, depth) {
                out.push(Block::Table(table));
            }
        }
        "pic" => {
            if let Some(block) = parse_picture(tree, index, context) {
                out.push(block);
            }
        }
        _ => {
            for child in &node.children {
                collect_blocks(tree, *child, context, out, depth + 1, doc);
            }
        }
    }
}

/// 구역 첫 문단의 `secPr` 에서 용지 설정을 읽습니다.
fn read_section_pr(tree: &Tree, index: usize, doc: &mut Doc) {
    let mut stack = vec![index];
    let mut guard = 0;
    while let Some(current) = stack.pop() {
        guard += 1;
        if guard > 5000 {
            return;
        }
        let node = tree.node(current);
        if node.name == "pagePr" {
            let width = node.attr_u32("width").unwrap_or(59528);
            let height = node.attr_u32("height").unwrap_or(84188);
            // 실제 용지 방향은 폭·높이로 판단합니다(한글은 WIDELY 로 적어 두고도 세로인 경우가 있습니다).
            let landscape = width > height;
            let mut page = PageSetup { width, height, landscape, ..PageSetup::default() };
            for child in &node.children {
                let part = tree.node(*child);
                if part.name == "margin" {
                    page.left = part.attr_u32("left").unwrap_or(page.left);
                    page.right = part.attr_u32("right").unwrap_or(page.right);
                    page.top = part.attr_u32("top").unwrap_or(page.top);
                    page.bottom = part.attr_u32("bottom").unwrap_or(page.bottom);
                    page.header = part.attr_u32("header").unwrap_or(page.header);
                    page.footer = part.attr_u32("footer").unwrap_or(page.footer);
                    page.gutter = part.attr_u32("gutter").unwrap_or(page.gutter);
                }
            }
            doc.page = page;
            return;
        }
        for child in &node.children {
            stack.push(*child);
        }
    }
}

fn parse_paragraph(
    tree: &Tree,
    index: usize,
    context: &mut Context,
    out: &mut Vec<Block>,
    depth: usize,
    doc: &mut Doc,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let node = tree.node(index);
    let para_id = node.attr_u32("paraPrIDRef").unwrap_or(0);
    let mut para = Para::new(context.styles.para_style(para_id));
    // HWPX 문단의 pageBreak="1" — 이 문단 앞에서 쪽을 나뉩니다.
    para.page_break = matches!(node.attr("pageBreak"), Some("1"));
    let mut style = context.styles.default_char.clone();
    let mut pending: Vec<Block> = Vec::new();

    collect_inline(tree, index, context, &mut para, &mut style, &mut pending, depth, doc);

    // 빈 문단도 한 줄 자리를 차지합니다(.hwp 쪽과 같은 규칙).
    out.push(Block::P(para));
    out.append(&mut pending);
}

#[allow(clippy::too_many_arguments)]
fn collect_inline(
    tree: &Tree,
    index: usize,
    context: &mut Context,
    para: &mut Para,
    style: &mut CharStyle,
    out: &mut Vec<Block>,
    depth: usize,
    doc: &mut Doc,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let node = tree.node(index);
    for child in &node.children {
        let item = tree.node(*child);
        match item.name.as_str() {
            "run" => {
                let char_id = item.attr_u32("charPrIDRef").unwrap_or(0);
                *style = context.styles.char_style(char_id);
                collect_inline(tree, *child, context, para, style, out, depth + 1, doc);
            }
            "t" => {
                let text = deep_text(tree, *child);
                if !text.is_empty() {
                    para.push_text(&text, style);
                }
            }
            "lineBreak" => para.push_text("\n", style),
            "tab" => para.push_text("    ", style),
            "nbSpace" | "fwSpace" => para.push_text(" ", style),
            "tbl" => {
                if let Some(table) = parse_table(tree, *child, context, depth + 1) {
                    out.push(Block::Table(table));
                }
            }
            "pic" => {
                if let Some(block) = parse_picture(tree, *child, context) {
                    out.push(block);
                }
            }
            "drawText" => {
                // 글상자 — 안의 문단을 틀 안에 담습니다.
                let mut blocks = Vec::new();
                for inner in &item.children {
                    let part = tree.node(*inner);
                    if part.name == "subList" {
                        for inner_p in &part.children {
                            let block = tree.node(*inner_p);
                            if block.name == "p" {
                                parse_paragraph(tree, *inner_p, context, &mut blocks, depth + 1, doc);
                            }
                        }
                    }
                }
                if !blocks.is_empty() {
                    out.push(Block::Frame { width: 0, height: 0, blocks });
                }
            }
            "secPr" => {
                if !context.page_done {
                    read_section_pr(tree, *child, doc);
                    context.page_done = true;
                }
            }
            "ctrl" => {
                // 쪽 번호·머리말·꼬리말 같은 컨트롤
                for inner in &item.children {
                    let part = tree.node(*inner);
                    match part.name.as_str() {
                        "autoNum" => {
                            if part.attr_or("numType", "") == "PAGE" {
                                let mut number_style = style.clone();
                                number_style.page_num = true;
                                para.push_text("#", &number_style);
                            }
                        }
                        "header" => {
                            let blocks = read_list_blocks(tree, *inner, context, doc, depth + 1);
                            if doc.header.is_empty() {
                                doc.header = blocks;
                            }
                        }
                        "footer" => {
                            let blocks = read_list_blocks(tree, *inner, context, doc, depth + 1);
                            if doc.footer.is_empty() {
                                doc.footer = blocks;
                            }
                        }
                        "pageNumCtrl" | "pageHiding" | "pageNum" => {
                            doc.page_number = true;
                        }
                        "tbl" => {
                            if let Some(table) = parse_table(tree, *inner, context, depth + 1) {
                                out.push(Block::Table(table));
                            }
                        }
                        "pic" => {
                            if let Some(block) = parse_picture(tree, *inner, context) {
                                out.push(block);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "linesegarray" | "fieldBegin" | "fieldEnd" | "markpenBegin" | "markpenEnd" | "title"
            | "shapeComment" | "parameterset" | "equation" => {}
            _ => {
                // container·rect 같은 그리기 개체 안의 그림·글상자도 찾습니다.
                if has_descendant(tree, *child, "img")
                    || has_descendant(tree, *child, "tbl")
                    || has_descendant(tree, *child, "drawText")
                {
                    collect_inline(tree, *child, context, para, style, out, depth + 1, doc);
                }
            }
        }
    }
}

fn read_list_blocks(
    tree: &Tree,
    index: usize,
    context: &mut Context,
    doc: &mut Doc,
    depth: usize,
) -> Vec<Block> {
    let mut blocks = Vec::new();
    if depth > MAX_DEPTH {
        return blocks;
    }
    let node = tree.node(index);
    for child in &node.children {
        let item = tree.node(*child);
        if item.name == "subList" {
            for inner in &item.children {
                let part = tree.node(*inner);
                if part.name == "p" {
                    parse_paragraph(tree, *inner, context, &mut blocks, depth + 1, doc);
                }
            }
        }
    }
    blocks
}

fn parse_table(tree: &Tree, index: usize, context: &mut Context, depth: usize) -> Option<Table> {
    if depth > MAX_DEPTH {
        return None;
    }
    let node = tree.node(index);
    let rows = node.attr_u32("rowCnt").unwrap_or(0).min(4096) as u16;
    let cols = node.attr_u32("colCnt").unwrap_or(0).min(4096) as u16;
    let spacing = node
        .attr("cellSpacing")
        .and_then(|v| v.trim().parse::<f32>().ok())
        .unwrap_or(0.0);
    let table_fill = node.attr_u32("borderFillIDRef").unwrap_or(0);
    let mut table = Table {
        rows,
        cols,
        cells: Vec::new(),
        col_widths: Vec::new(),
        cell_spacing: spacing,
    };
    collect_cells(tree, index, context, &mut table, depth, table_fill);
    if table.rows == 0 || table.cols == 0 {
        let max_row = table.cells.iter().map(|c| c.row).max().unwrap_or(0) + 1;
        let max_col = table.cells.iter().map(|c| c.col).max().unwrap_or(0) + 1;
        table.rows = max_row;
        table.cols = max_col;
    }
    if table.cells.is_empty() {
        return None;
    }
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
    Some(table)
}

fn collect_cells(
    tree: &Tree,
    index: usize,
    context: &mut Context,
    table: &mut Table,
    depth: usize,
    table_fill: u32,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let node = tree.node(index);
    for child in &node.children {
        let item = tree.node(*child);
        if item.name == "tc" {
            let mut row = 0u16;
            let mut col = 0u16;
            let mut row_span = 1u16;
            let mut col_span = 1u16;
            let mut width = 0u32;
            let mut height = 0u32;
            let mut padding = [0f32; 4];
            let mut valign = VAlign::Top;
            let fill_id = item.attr_u32("borderFillIDRef").unwrap_or(table_fill);
            let header = item.attr_or("header", "0") != "0";
            for sub in &item.children {
                let part = tree.node(*sub);
                match part.name.as_str() {
                    "cellAddr" => {
                        row = part.attr_u32("rowAddr").unwrap_or(0) as u16;
                        col = part.attr_u32("colAddr").unwrap_or(0) as u16;
                    }
                    "cellSpan" => {
                        row_span = part.attr_u32("rowSpan").unwrap_or(1).max(1) as u16;
                        col_span = part.attr_u32("colSpan").unwrap_or(1).max(1) as u16;
                    }
                    "cellSz" => {
                        width = part.attr_u32("width").unwrap_or(0);
                        height = part.attr_u32("height").unwrap_or(0);
                    }
                    "cellMargin" => {
                        padding = [
                            part.attr("left").and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(0.0),
                            part.attr("right").and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(0.0),
                            part.attr("top").and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(0.0),
                            part.attr("bottom").and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(0.0),
                        ];
                    }
                    "subList" => {
                        valign = VAlign::from_hwpx(&part.attr_or("vertAlign", "TOP"));
                    }
                    _ => {}
                }
            }
            let mut cell = Cell::new(row, col, row_span, col_span, width);
            cell.height = height;
            cell.header = header;
            cell.style = context.styles.fill(fill_id);
            cell.style.valign = valign;
            if padding.iter().any(|v| *v > 0.0) {
                cell.style.padding = padding;
            }
            for sub in &item.children {
                let part = tree.node(*sub);
                match part.name.as_str() {
                    "subList" => {
                        for inner in &part.children {
                            let block_node = tree.node(*inner);
                            if block_node.name == "p" {
                                let mut blocks = Vec::new();
                                parse_cell_paragraph(tree, *inner, context, &mut blocks, depth + 1);
                                cell.blocks.extend(blocks);
                            }
                        }
                    }
                    "p" => {
                        let mut blocks = Vec::new();
                        parse_cell_paragraph(tree, *sub, context, &mut blocks, depth + 1);
                        cell.blocks.extend(blocks);
                    }
                    _ => {}
                }
            }
            table.cells.push(cell);
        } else if item.name == "tr" || item.name == "tbl" {
            collect_cells(tree, *child, context, table, depth + 1, table_fill);
        }
    }
}

fn parse_cell_paragraph(
    tree: &Tree,
    index: usize,
    context: &mut Context,
    out: &mut Vec<Block>,
    depth: usize,
) {
    let node = tree.node(index);
    let para_id = node.attr_u32("paraPrIDRef").unwrap_or(0);
    let mut para = Para::new(context.styles.para_style(para_id));
    let mut style = context.styles.default_char.clone();
    let mut pending: Vec<Block> = Vec::new();
    let mut scratch = Doc::new("hwpx");
    collect_inline(tree, index, context, &mut para, &mut style, &mut pending, depth + 1, &mut scratch);
    if !para.is_empty() {
        out.push(Block::P(para));
    }
    out.append(&mut pending);
}

fn parse_picture(tree: &Tree, index: usize, context: &mut Context) -> Option<Block> {
    let node = tree.node(index);
    // 그림 아이디
    let mut reference = None;
    let mut stack = vec![index];
    while let Some(current) = stack.pop() {
        let item = tree.node(current);
        if item.name == "img" {
            if let Some(id) = item.attr("binaryItemIDRef") {
                reference = Some(id.to_string());
                break;
            }
        }
        for child in &item.children {
            stack.push(*child);
        }
    }
    let reference = reference?;

    // 표시 크기(HWPUNIT)
    let mut width = 0u32;
    let mut height = 0u32;
    for child in &node.children {
        let item = tree.node(*child);
        if item.name == "curSz" || item.name == "sz" {
            let w = item.attr_u32("width").unwrap_or(0);
            let h = item.attr_u32("height").unwrap_or(0);
            if w > 0 && h > 0 {
                width = w;
                height = h;
                break;
            }
        }
    }

    let index = if let Some(&existing) = context.by_id.get(&reference) {
        existing
    } else {
        let href = context
            .manifest
            .get(&reference)
            .cloned()
            .unwrap_or_else(|| format!("BinData/{reference}"));
        let bytes = context.zip.get(&href)?;
        let ext = href.rsplit('.').next().unwrap_or("").to_string();
        let image = decode_image(&reference, bytes, &ext).ok()?;
        let position = context.images.len();
        context.images.push(image);
        context.by_id.insert(reference.clone(), position);
        position
    };
    Some(Block::Image { index, width, height })
}

fn has_descendant(tree: &Tree, index: usize, name: &str) -> bool {
    let mut stack = vec![index];
    let mut guard = 0;
    while let Some(current) = stack.pop() {
        guard += 1;
        if guard > 4000 {
            return false;
        }
        let node = tree.node(current);
        if node.name == name {
            return true;
        }
        for child in &node.children {
            stack.push(*child);
        }
    }
    false
}

fn find_first(tree: &Tree, name: &str) -> Option<usize> {
    let mut stack = vec![tree.root];
    let mut guard = 0;
    while let Some(current) = stack.pop() {
        guard += 1;
        if guard > 200_000 {
            return None;
        }
        let node = tree.node(current);
        if node.name == name {
            return Some(current);
        }
        for child in node.children.iter().rev() {
            stack.push(*child);
        }
    }
    None
}

/// 요소 안의 글자를 모두 이어 붙입니다(`<hp:t>` 안의 조각들).
fn deep_text(tree: &Tree, index: usize) -> String {
    let mut out = String::new();
    let mut stack = vec![index];
    let mut guard = 0;
    while let Some(current) = stack.pop() {
        guard += 1;
        if guard > 20_000 {
            break;
        }
        let node = tree.node(current);
        out.push_str(&node.text);
        for child in node.children.iter().rev() {
            stack.push(*child);
        }
    }
    out
}

/// PNG · JPEG · GIF 의 화소 크기만 읽습니다.
pub fn image_size(bytes: &[u8], kind: ImageKind) -> (u32, u32) {
    match kind {
        ImageKind::Png => {
            if bytes.len() >= 24 && &bytes[12..16] == b"IHDR" {
                let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
                let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
                return (w, h);
            }
            (0, 0)
        }
        ImageKind::Gif => {
            if bytes.len() >= 10 {
                let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
                let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
                return (w, h);
            }
            (0, 0)
        }
        ImageKind::Jpeg => jpeg_size(bytes),
        ImageKind::Rgba => (0, 0),
    }
}

fn jpeg_size(bytes: &[u8]) -> (u32, u32) {
    let mut i = 2usize;
    while i + 9 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = bytes[i + 1];
        if marker == 0xD8 || marker == 0xD9 || (0xD0..=0xD7).contains(&marker) || marker == 0xFF {
            i += 2;
            continue;
        }
        if marker == 0xDA {
            break;
        }
        let length = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
        if (0xC0..=0xCF).contains(&marker) && marker != 0xC4 && marker != 0xC8 && marker != 0xCC {
            let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
            let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
            return (w, h);
        }
        i += 2 + length;
    }
    (0, 0)
}
