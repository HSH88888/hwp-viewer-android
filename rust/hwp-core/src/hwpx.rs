//! `.hwpx` (HWPX) 읽기 — ZIP 안의 `Contents/section*.xml` 과 `BinData/*`.
//!
//! `<hp:p>`(문단) 안의 `<hp:run>` → `<hp:t>`(글자), `<hp:tbl>`(표), `<hp:pic>`(그림)을
//! 문서 순서대로 펼쳐 블록 목록으로 만듭니다.

use crate::hwp::decode_image;
use crate::xml::{self, Tree};
use crate::zip::Zip;
use crate::{err, Align, Block, Cell, Doc, Image, ImageKind, Para, Result, Table};
use std::collections::HashMap;

const MAX_DEPTH: usize = 64;

struct Styles {
    chars: HashMap<u32, (f32, bool)>,
    paras: HashMap<u32, Align>,
    default_size: f32,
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
        let mut context = Context {
            zip: &zip,
            manifest: &manifest,
            styles: &styles,
            images: Vec::new(),
            by_id: HashMap::new(),
        };
        let mut blocks = Vec::new();
        collect_blocks(&tree, tree.root, &mut context, &mut blocks, 0);
        // 이미지 번호는 문서 전체에서 이어지도록 다시 매깁니다.
        let offset = doc.images.len();
        let mut remap: HashMap<usize, usize> = HashMap::new();
        for (local, _image) in context.images.iter().enumerate() {
            remap.insert(local, offset + local);
        }
        for block in &mut blocks {
            remap_images(block, &remap);
        }
        doc.images.extend(context.images);
        doc.blocks.extend(blocks);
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
    find_first(&tree, "version").and_then(|idx| {
        let node = tree.node(idx);
        node.attr("version").map(|v| v.to_string()).or_else(|| node.attr("major").map(|m| m.to_string()))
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
    for (index, node) in tree.nodes.iter().enumerate() {
        let _ = index;
        if node.name == "item" {
            if let (Some(id), Some(href)) = (node.attr("id"), node.attr("href")) {
                out.insert(id.to_string(), href.to_string());
            }
        }
    }
    out
}

fn read_styles(zip: &Zip) -> Styles {
    let mut chars = HashMap::new();
    let mut paras = HashMap::new();
    let mut default_size = 10.0f32;
    let text = match zip.get_string("Contents/header.xml") {
        Some(v) => v,
        None => return Styles { chars, paras, default_size },
    };
    let tree = match xml::parse(&text) {
        Ok(t) => t,
        Err(_) => return Styles { chars, paras, default_size },
    };
    for (index, node) in tree.nodes.iter().enumerate() {
        match node.name.as_str() {
            "charPr" => {
                let id = node.attr_u32("id").unwrap_or(0);
                let height = node.attr("height").and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(1000.0);
                let size = if (100.0..20000.0).contains(&height) { height / 100.0 } else { 10.0 };
                let bold = node
                    .children
                    .iter()
                    .any(|child| tree.node(*child).name == "bold");
                chars.insert(id, (size, bold));
                if id == 0 {
                    default_size = size;
                }
                let _ = index;
            }
            "paraPr" => {
                let id = node.attr_u32("id").unwrap_or(0);
                let mut align = Align::Justify;
                for child in &node.children {
                    let item = tree.node(*child);
                    if item.name == "align" {
                        align = Align::from_hwpx(item.attr_or("horizontal", "JUSTIFY").as_str());
                    }
                }
                paras.insert(id, align);
            }
            _ => {}
        }
    }
    Styles { chars, paras, default_size }
}

struct Context<'a> {
    zip: &'a Zip,
    manifest: &'a HashMap<String, String>,
    styles: &'a Styles,
    images: Vec<Image>,
    by_id: HashMap<String, usize>,
}

fn collect_blocks(tree: &Tree, index: usize, context: &mut Context, out: &mut Vec<Block>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let node = tree.node(index);
    match node.name.as_str() {
        "p" => parse_paragraph(tree, index, context, out, depth),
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
                collect_blocks(tree, *child, context, out, depth + 1);
            }
        }
    }
}

fn parse_paragraph(tree: &Tree, index: usize, context: &mut Context, out: &mut Vec<Block>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let node = tree.node(index);
    let para_id = node.attr_u32("paraPrIDRef").unwrap_or(0);
    let align = context.styles.paras.get(&para_id).copied().unwrap_or(Align::Justify);
    let mut para = Para::new(align, context.styles.default_size);
    let mut size = context.styles.default_size;
    let mut bold = false;
    let mut pending: Vec<Block> = Vec::new();

    collect_inline(tree, index, context, &mut para, &mut size, &mut bold, &mut pending, depth);

    if !para.is_empty() {
        out.push(Block::P(para));
    }
    out.append(&mut pending);
}

#[allow(clippy::too_many_arguments)]
fn collect_inline(
    tree: &Tree,
    index: usize,
    context: &mut Context,
    para: &mut Para,
    size: &mut f32,
    bold: &mut bool,
    out: &mut Vec<Block>,
    depth: usize,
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
                if let Some((s, b)) = context.styles.chars.get(&char_id) {
                    *size = *s;
                    *bold = *b;
                }
                collect_inline(tree, *child, context, para, size, bold, out, depth + 1);
            }
            "t" => {
                let text = deep_text(tree, *child);
                para.push_text(&text, *size, *bold);
            }
            "lineBreak" => para.push_text("\n", *size, *bold),
            "tab" => para.push_text("    ", *size, *bold),
            "nbSpace" => para.push_text(" ", *size, *bold),
            "fwSpace" => para.push_text(" ", *size, *bold),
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
            "linesegarray" | "secPr" | "ctrl" | "fieldBegin" | "fieldEnd" | "markpenBegin"
            | "markpenEnd" | "title" | "shapeComment" | "parameterset" => {
                // `ctrl` 안에 표·그림이 들어 있는 경우가 있어 한 겹 더 들어가 봅니다.
                if item.name == "ctrl" {
                    collect_inline(tree, *child, context, para, size, bold, out, depth + 1);
                }
            }
            _ => {
                // container·rect 같은 그리기 개체 안의 그림도 찾습니다.
                if has_descendant(tree, *child, "img") || has_descendant(tree, *child, "tbl") {
                    collect_inline(tree, *child, context, para, size, bold, out, depth + 1);
                }
            }
        }
    }
}

fn parse_table(tree: &Tree, index: usize, context: &mut Context, depth: usize) -> Option<Table> {
    if depth > MAX_DEPTH {
        return None;
    }
    let node = tree.node(index);
    let rows = node.attr_u32("rowCnt").unwrap_or(0).min(4096) as u16;
    let cols = node.attr_u32("colCnt").unwrap_or(0).min(4096) as u16;
    let mut table = Table { rows, cols, cells: Vec::new() };
    collect_cells(tree, index, context, &mut table, depth);
    if table.rows == 0 || table.cols == 0 {
        let max_row = table.cells.iter().map(|c| c.row).max().unwrap_or(0) + 1;
        let max_col = table.cells.iter().map(|c| c.col).max().unwrap_or(0) + 1;
        table.rows = max_row;
        table.cols = max_col;
    }
    if table.cells.is_empty() {
        return None;
    }
    Some(table)
}

fn collect_cells(tree: &Tree, index: usize, context: &mut Context, table: &mut Table, depth: usize) {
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
                    }
                    _ => {}
                }
            }
            let mut cell = Cell::new(row, col, row_span, col_span, width);
            // 셀 안의 문단들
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
            collect_cells(tree, *child, context, table, depth + 1);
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
    let align = context.styles.paras.get(&para_id).copied().unwrap_or(Align::Justify);
    let mut para = Para::new(align, context.styles.default_size);
    let mut size = context.styles.default_size;
    let mut bold = false;
    let mut pending: Vec<Block> = Vec::new();
    collect_inline(tree, index, context, &mut para, &mut size, &mut bold, &mut pending, depth + 1);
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
        let href = context.manifest.get(&reference).cloned().unwrap_or_else(|| {
            format!("BinData/{reference}")
        });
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

