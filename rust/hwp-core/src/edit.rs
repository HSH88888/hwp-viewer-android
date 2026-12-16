//! 문서 편집 — 문단 글자 고치기, 문단 넣고 빼기, 글자·문단 서식 바꾸기.
//!
//! 화면(안드로이드)은 블록마다 받은 길(`b3`, `b5:c0,0:b1`)로 무엇을 고칠지 가리킵니다.
//! 실행 취소는 부르는 쪽(JNI)이 문서를 통째로 복사해 두는 방식으로 합니다.

use crate::style;
use crate::{
    err, Align, Block, Cell, CellStyle, CharStyle, Doc, Image, ImageKind, Para, ParaStyle,
    Result, Run, Table, VAlign,
};

#[derive(Debug, Clone, Copy)]
struct Seg {
    kind: char,
    a: usize,
    b: usize,
}

fn parse_path(path: &str) -> Result<Vec<Seg>> {
    let mut out = Vec::new();
    for part in path.split(':') {
        if part.trim().is_empty() {
            continue;
        }
        let part = part.trim();
        let mut chars = part.chars();
        let kind = chars.next().unwrap_or(' ');
        let rest: String = chars.collect();
        if kind != 'b' && kind != 'c' {
            return err(format!("알 수 없는 자리 표시예요: {part}"));
        }
        let numbers: Vec<usize> = rest
            .split(',')
            .map(|value| value.trim().parse::<usize>().unwrap_or(0))
            .collect();
        out.push(Seg {
            kind,
            a: numbers.first().copied().unwrap_or(0),
            b: numbers.get(1).copied().unwrap_or(0),
        });
    }
    if out.is_empty() {
        return err("자리 표시가 비었어요.");
    }
    Ok(out)
}

enum Loc<'a> {
    Para(&'a mut Para),
    Cell(&'a mut Cell),
}

fn locate<'a>(blocks: &'a mut Vec<Block>, segs: &[Seg]) -> Option<Loc<'a>> {
    let first = segs.first()?;
    if first.kind != 'b' {
        return None;
    }
    let block = blocks.get_mut(first.a)?;
    if segs.len() == 1 {
        return match block {
            Block::P(p) => Some(Loc::Para(p)),
            _ => None,
        };
    }
    let rest = &segs[1..];
    match block {
        Block::Table(table) => {
            let seg = rest.first()?;
            if seg.kind != 'c' {
                return None;
            }
            let cell = table.cell_mut(seg.a as u16, seg.b as u16)?;
            if rest.len() == 1 {
                return Some(Loc::Cell(cell));
            }
            locate(&mut cell.blocks, &rest[1..])
        }
        Block::Frame { blocks, .. } => locate(blocks, rest),
        _ => None,
    }
}

fn for_each_para(block: &mut Block, work: &mut dyn FnMut(&mut Para)) {
    match block {
        Block::P(p) => work(p),
        Block::Table(table) => {
            for cell in &mut table.cells {
                for inner in &mut cell.blocks {
                    for_each_para(inner, work);
                }
            }
        }
        Block::Frame { blocks, .. } => {
            for inner in blocks {
                for_each_para(inner, work);
            }
        }
        Block::Image { .. } => {}
    }
}

/// 문단(또는 표 칸)의 글을 통째로 바꿉니다.
pub fn set_text(doc: &mut Doc, path: &str, text: &str) -> Result<()> {
    let segs = parse_path(path)?;
    match locate(&mut doc.blocks, &segs) {
        Some(Loc::Para(p)) => {
            p.set_text(text);
            Ok(())
        }
        Some(Loc::Cell(cell)) => {
            cell.first_para_mut().set_text(text);
            Ok(())
        }
        None => err("고칠 자리를 찾지 못했어요."),
    }
}

/// 문단 뒤에 빈 문단을 하나 넣습니다. `path` 가 비면 문서 끝에 붙입니다.
pub fn add_paragraph(doc: &mut Doc, path: &str) -> Result<()> {
    if path.trim().is_empty() {
        let mut para = Para::new(ParaStyle::default());
        para.runs.push(Run::new("", CharStyle::plain(11.0)));
        doc.blocks.push(Block::P(para));
        return Ok(());
    }
    let segs = parse_path(path)?;
    let new = Block::P(Para::new(ParaStyle::default()));
    if insert_after(&mut doc.blocks, &segs, new) {
        Ok(())
    } else {
        err("문단을 넣을 자리를 찾지 못했어요.")
    }
}

fn insert_after(blocks: &mut Vec<Block>, segs: &[Seg], new: Block) -> bool {
    let Some(first) = segs.first().copied() else { return false };
    if first.kind != 'b' {
        return false;
    }
    if segs.len() == 1 {
        if first.a < blocks.len() {
            blocks.insert(first.a + 1, new);
            return true;
        }
        return false;
    }
    let rest = &segs[1..];
    let Some(block) = blocks.get_mut(first.a) else { return false };
    match block {
        Block::Table(table) => {
            let Some(seg) = rest.first().copied() else { return false };
            if seg.kind != 'c' {
                return false;
            }
            let Some(cell) = table.cell_mut(seg.a as u16, seg.b as u16) else { return false };
            if rest.len() == 1 {
                let mut para = Para::new(ParaStyle::default());
                para.runs.push(Run::new("", CharStyle::plain(10.0)));
                cell.blocks.push(Block::P(para));
                return true;
            }
            insert_after(&mut cell.blocks, &rest[1..], new)
        }
        Block::Frame { blocks, .. } => insert_after(blocks, rest, new),
        _ => false,
    }
}

/// 문단 하나를 지웁니다. 마지막 남은 문단이면 글자만 비웁니다.
pub fn delete_paragraph(doc: &mut Doc, path: &str) -> Result<()> {
    let segs = parse_path(path)?;
    if let Some(Loc::Cell(_)) = locate(&mut doc.blocks, &segs) {
        return err("표 칸은 지울 수 없어요. 칸 안의 글은 고쳐서 비워 주세요.");
    }
    if remove_at(&mut doc.blocks, &segs) {
        Ok(())
    } else {
        err("지울 문단을 찾지 못했어요.")
    }
}

fn remove_at(blocks: &mut Vec<Block>, segs: &[Seg]) -> bool {
    let Some(first) = segs.first().copied() else { return false };
    if first.kind != 'b' || first.a >= blocks.len() {
        return false;
    }
    if segs.len() == 1 {
        if blocks.len() == 1 {
            if let Block::P(p) = &mut blocks[first.a] {
                let size = p.size();
                p.runs.clear();
                p.runs.push(Run::new("", CharStyle::plain(size)));
            }
            return true;
        }
        blocks.remove(first.a);
        return true;
    }
    let rest = &segs[1..];
    match &mut blocks[first.a] {
        Block::Table(table) => {
            let Some(seg) = rest.first().copied() else { return false };
            if seg.kind != 'c' {
                return false;
            }
            let Some(cell) = table.cell_mut(seg.a as u16, seg.b as u16) else { return false };
            remove_at(&mut cell.blocks, &rest[1..])
        }
        Block::Frame { blocks, .. } => remove_at(blocks, rest),
        _ => false,
    }
}

/// 서식 바꾸기 — `field` 는 bold · italic · underline · strike · color · size · align · sans · shade · lineSpacing.
/// 값이 비어 있는 참/거짓 항목은 지금 상태를 뒤집습니다.
pub fn format(doc: &mut Doc, path: &str, field: &str, value: &str) -> Result<()> {
    if field == "bullet" || field == "number" {
        return toggle_list(doc, path, field == "number");
    }
    let segs = parse_path(path)?;
    let Some(loc) = locate(&mut doc.blocks, &segs) else {
        return err("서식을 바꿀 자리를 찾지 못했어요.");
    };
    let mut error: Option<String> = None;
    let mut work = |para: &mut Para| {
        if let Err(problem) = apply_to_para(para, field, value) {
            if error.is_none() {
                error = Some(problem.message);
            }
        }
    };
    match loc {
        Loc::Para(p) => work(p),
        Loc::Cell(cell) => {
            for block in &mut cell.blocks {
                for_each_para(block, &mut work);
            }
        }
    }
    match error {
        Some(message) => err(message),
        None => Ok(()),
    }
}

fn apply_to_para(para: &mut Para, field: &str, value: &str) -> Result<()> {
    // pt 단위 증감값 (1pt = 100 HWPUNIT)
    let delta = value.trim().parse::<f32>().unwrap_or(0.0) * 100.0;
    match field {
        "align" => {
            para.style.align = Align::parse(value);
            Ok(())
        }
        "lineSpacing" => {
            let spacing = value.trim().parse::<f32>().unwrap_or(160.0).clamp(60.0, 400.0);
            para.style.line_spacing = spacing;
            para.style.line_fixed = false;
            Ok(())
        }
        "indentDelta" => {
            para.style.indent = (para.style.indent + delta).clamp(-5000.0, 20000.0);
            Ok(())
        }
        "marginLeftDelta" => {
            para.style.margin_left = (para.style.margin_left + delta).clamp(0.0, 30000.0);
            Ok(())
        }
        "marginRightDelta" => {
            para.style.margin_right = (para.style.margin_right + delta).clamp(0.0, 30000.0);
            Ok(())
        }
        "spaceBeforeDelta" => {
            para.style.space_before = (para.style.space_before + delta).clamp(0.0, 10000.0);
            Ok(())
        }
        "spaceAfterDelta" => {
            para.style.space_after = (para.style.space_after + delta).clamp(0.0, 10000.0);
            Ok(())
        }
        "pageBreak" => {
            para.page_break = !para.page_break;
            Ok(())
        }
        _ => {
            for run in &mut para.runs {
                apply_to_style(&mut run.style, field, value)?;
            }
            Ok(())
        }
    }
}

fn apply_to_style(style_value: &mut CharStyle, field: &str, value: &str) -> Result<()> {
    let flag = |current: bool| -> bool {
        match value.trim() {
            "" => !current,
            "1" | "true" | "on" | "yes" => true,
            "0" | "false" | "off" | "no" => false,
            _ => !current,
        }
    };
    match field {
        "bold" => style_value.bold = flag(style_value.bold),
        "italic" => style_value.italic = flag(style_value.italic),
        "underline" => style_value.underline = flag(style_value.underline),
        "strike" => style_value.strike = flag(style_value.strike),
        "sans" => style_value.sans = flag(style_value.sans),
        "color" => match style::parse_hex(value) {
            Some(color) => style_value.color = color,
            None => return err(format!("색을 알아보지 못했어요: {value}")),
        },
        "shade" => {
            if value.trim().is_empty() || value.eq_ignore_ascii_case("none") {
                style_value.shade = None;
            } else {
                match style::parse_hex(value) {
                    Some(color) => style_value.shade = Some(color),
                    None => return err(format!("색을 알아보지 못했어요: {value}")),
                }
            }
        }
        "size" => {
            let size = value.trim().parse::<f32>().unwrap_or(style_value.size);
            style_value.size = size.clamp(5.0, 96.0);
        }
        "superscript" => {
            style_value.superscript = flag(style_value.superscript);
            if style_value.superscript {
                style_value.subscript = false;
            }
        }
        "subscript" => {
            style_value.subscript = flag(style_value.subscript);
            if style_value.subscript {
                style_value.superscript = false;
            }
        }
        // 자간(%) 증감 — 값은 더할 %포인트
        "spacingDelta" => {
            let step = value.trim().parse::<f32>().unwrap_or(0.0);
            style_value.spacing = (style_value.spacing + step).clamp(-50.0, 100.0);
        }
        // 장평(%) 증감
        "ratioDelta" => {
            let step = value.trim().parse::<f32>().unwrap_or(0.0);
            style_value.ratio = (style_value.ratio + step).clamp(50.0, 200.0);
        }
        other => return err(format!("모르는 서식이에요: {other}")),
    }
    Ok(())
}

/// 표 칸의 세로 정렬 바꾸기.
pub fn cell_valign(doc: &mut Doc, path: &str, value: &str) -> Result<()> {
    let segs = parse_path(path)?;
    match locate(&mut doc.blocks, &segs) {
        Some(Loc::Cell(cell)) => {
            cell.style.valign = VAlign::from_hwpx(&value.to_ascii_uppercase());
            Ok(())
        }
        _ => err("표 칸을 찾지 못했어요."),
    }
}

// ── 목록(글머리표·번호) ──────────────────────────────────────────────
//
// 문서 모델에 번호 매기기 정의가 없어, 목록 표시는 문단 앞머리 글자
// ("• " / "1. ")로 넣습니다. HWPX 저장·다시 열기에서 그대로 유지되고,
// 번호는 이어지는 문단끼리 자동으로 다시 매깁니다.

fn bullet_prefix_len(text: &str) -> usize {
    for prefix in ["• ", "· ", "- ", "•", "·"] {
        if text.starts_with(prefix) {
            return prefix.chars().count();
        }
    }
    0
}

/// "12. " 꼴이면 (번호, 글자 수).
fn number_prefix(text: &str) -> Option<(usize, usize)> {
    let digits: usize = text.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let rest: String = text.chars().skip(digits).take(2).collect();
    if rest == ". " {
        let number: usize = text.chars().take(digits).collect::<String>().parse().ok()?;
        Some((number, digits + 2))
    } else {
        None
    }
}

fn strip_prefix_chars(para: &mut Para, count: usize) {
    let mut left = count;
    for run in &mut para.runs {
        if left == 0 {
            break;
        }
        let run_chars = run.text.chars().count();
        if run_chars <= left {
            left -= run_chars;
            run.text.clear();
        } else {
            run.text = run.text.chars().skip(left).collect();
            left = 0;
        }
    }
    para.runs.retain(|run| !run.text.is_empty() || run.style.page_num);
}

fn prepend_text(para: &mut Para, prefix: &str) {
    if para.runs.is_empty() {
        para.runs.push(Run::new(prefix, CharStyle::plain(para.size())));
    } else {
        para.runs[0].text = format!("{prefix}{}", para.runs[0].text);
    }
}

/// 문단이 든 블록 목록과 그 안에서의 자리.
fn parent_blocks<'a>(blocks: &'a mut Vec<Block>, segs: &[Seg]) -> Option<(&'a mut Vec<Block>, usize)> {
    let first = segs.first().copied()?;
    if first.kind != 'b' || first.a >= blocks.len() {
        return None;
    }
    if segs.len() == 1 {
        return Some((blocks, first.a));
    }
    let rest = &segs[1..];
    match &mut blocks[first.a] {
        Block::Table(table) => {
            let seg = rest.first().copied()?;
            if seg.kind != 'c' || rest.len() < 2 {
                return None;
            }
            let cell = table.cell_mut(seg.a as u16, seg.b as u16)?;
            parent_blocks(&mut cell.blocks, &rest[1..])
        }
        Block::Frame { blocks, .. } => parent_blocks(blocks, rest),
        _ => None,
    }
}

fn renumber_following(blocks: &mut [Block], start: usize, mut next: usize) {
    for block in blocks.iter_mut().skip(start) {
        let Block::P(para) = block else { break };
        let text = para.text();
        let Some((_, len)) = number_prefix(&text) else { break };
        strip_prefix_chars(para, len);
        prepend_text(para, &format!("{next}. "));
        next += 1;
    }
}

fn toggle_list(doc: &mut Doc, path: &str, numbered: bool) -> Result<()> {
    let segs = parse_path(path)?;
    // 표 칸을 골랐으면 칸 안 문단 전체에 적용합니다.
    if let Some(Loc::Cell(cell)) = locate(&mut doc.blocks, &segs) {
        let mut paras: Vec<&mut Para> = Vec::new();
        for block in &mut cell.blocks {
            if let Block::P(p) = block {
                paras.push(p);
            }
        }
        if paras.is_empty() {
            return err("목록으로 만들 문단이 없어요.");
        }
        let all_listed = paras.iter().all(|p| {
            let text = p.text();
            if numbered { number_prefix(&text).is_some() } else { bullet_prefix_len(&text) > 0 }
        });
        for (index, para) in paras.into_iter().enumerate() {
            let text = para.text();
            if let Some((_, len)) = number_prefix(&text) {
                strip_prefix_chars(para, len);
            } else {
                let len = bullet_prefix_len(&text);
                if len > 0 {
                    strip_prefix_chars(para, len);
                }
            }
            if !all_listed {
                if numbered {
                    prepend_text(para, &format!("{}. ", index + 1));
                } else {
                    prepend_text(para, "• ");
                }
            }
        }
        return Ok(());
    }
    let Some((blocks, index)) = parent_blocks(&mut doc.blocks, &segs) else {
        return err("목록으로 만들 문단을 찾지 못했어요.");
    };
    let Block::P(para) = &blocks[index] else {
        return err("문단에서만 목록을 만들 수 있어요.");
    };
    let text = para.text();
    if numbered {
        if let Some((_, len)) = number_prefix(&text) {
            // 번호 빼기 + 뒤 문단 번호 당기기
            if let Block::P(p) = &mut blocks[index] {
                strip_prefix_chars(p, len);
            }
            renumber_following(blocks, index + 1, 1);
            return Ok(());
        }
        // 앞의 이어지는 번호 문단 수 + 1
        let mut number = 1usize;
        let mut at = index;
        while at > 0 {
            at -= 1;
            match &blocks[at] {
                Block::P(p) if number_prefix(&p.text()).is_some() => number += 1,
                _ => break,
            }
        }
        if let Block::P(p) = &mut blocks[index] {
            let len = bullet_prefix_len(&p.text());
            if len > 0 {
                strip_prefix_chars(p, len);
            }
            prepend_text(p, &format!("{number}. "));
        }
        renumber_following(blocks, index + 1, number + 1);
        Ok(())
    } else {
        if let Block::P(p) = &mut blocks[index] {
            let text = p.text();
            if bullet_prefix_len(&text) > 0 {
                strip_prefix_chars(p, bullet_prefix_len(&text));
            } else {
                if let Some((_, len)) = number_prefix(&text) {
                    strip_prefix_chars(p, len);
                }
                prepend_text(p, "• ");
            }
        }
        Ok(())
    }
}

// ── 찾기·바꾸기 ──────────────────────────────────────────────────────

/// 문서 전체에서 찾아 바꿉니다. 바꾼 개수를 돌려줍니다.
/// 글자 모양이 바뀌는 경계를 걸친 찾기도 문단 단위로 처리합니다.
pub fn replace_all(doc: &mut Doc, find: &str, replace: &str) -> Result<usize> {
    if find.is_empty() {
        return err("찾을 말을 넣어 주세요.");
    }
    let mut count = 0usize;
    replace_in_blocks(&mut doc.blocks, find, replace, &mut count);
    replace_in_blocks(&mut doc.header, find, replace, &mut count);
    replace_in_blocks(&mut doc.footer, find, replace, &mut count);
    Ok(count)
}

fn replace_in_blocks(blocks: &mut [Block], find: &str, replace: &str, count: &mut usize) {
    for block in blocks {
        match block {
            Block::P(para) => *count += replace_in_para(para, find, replace),
            Block::Table(table) => {
                for cell in &mut table.cells {
                    replace_in_blocks(&mut cell.blocks, find, replace, count);
                }
            }
            Block::Frame { blocks, .. } => replace_in_blocks(blocks, find, replace, count),
            Block::Image { .. } => {}
        }
    }
}

fn replace_in_para(para: &mut Para, find: &str, replace: &str) -> usize {
    // 글자마다 모양을 붙여 두고 바꾼 뒤 같은 모양끼리 다시 묶습니다.
    let mut chars: Vec<(char, CharStyle)> = Vec::new();
    for run in &para.runs {
        if run.style.page_num {
            continue;
        }
        for ch in run.text.chars() {
            chars.push((ch, run.style.clone()));
        }
    }
    let text: String = chars.iter().map(|(c, _)| *c).collect();
    if !text.contains(find) {
        return 0;
    }
    let find_chars: Vec<char> = find.chars().collect();
    let mut out: Vec<(char, CharStyle)> = Vec::new();
    let mut i = 0usize;
    let mut replaced = 0usize;
    while i < chars.len() {
        let matched = i + find_chars.len() <= chars.len()
            && chars[i..i + find_chars.len()]
                .iter()
                .zip(find_chars.iter())
                .all(|((c, _), f)| c == f);
        if matched {
            let style = chars[i].1.clone();
            for ch in replace.chars() {
                out.push((ch, style.clone()));
            }
            i += find_chars.len();
            replaced += 1;
        } else {
            out.push(chars[i].clone());
            i += 1;
        }
    }
    para.runs.clear();
    for (ch, style) in out {
        let mut buffer = [0u8; 4];
        para.push_text(ch.encode_utf8(&mut buffer), &style);
    }
    replaced
}

// ── 삽입(표·그림·붙여넣기) ──────────────────────────────────────────

fn insert_block_after(doc: &mut Doc, path: &str, new: Block) -> Result<()> {
    if path.trim().is_empty() {
        doc.blocks.push(new);
        return Ok(());
    }
    let segs = parse_path(path)?;
    if let Some((blocks, index)) = parent_blocks(&mut doc.blocks, &segs) {
        blocks.insert(index + 1, new);
        return Ok(());
    }
    // 표 칸 등을 골랐으면 그 표 뒤에 넣습니다.
    let first = segs[0];
    if first.kind == 'b' && first.a < doc.blocks.len() {
        doc.blocks.insert(first.a + 1, new);
        return Ok(());
    }
    err("넣을 자리를 찾지 못했어요.")
}

/// 표를 새로 넣어 고른 문단 뒤에 둡니다.
pub fn insert_table(doc: &mut Doc, path: &str, rows: usize, cols: usize) -> Result<()> {
    let rows = rows.clamp(1, 30) as u16;
    let cols = cols.clamp(1, 12) as u16;
    let text_width = doc.page.text_width().max(cols as u32 * 2000);
    let col_width = text_width / cols as u32;
    let mut table = Table {
        rows,
        cols,
        cells: Vec::new(),
        col_widths: vec![col_width; cols as usize],
        cell_spacing: 0.0,
    };
    for row in 0..rows {
        for col in 0..cols {
            let mut cell = Cell::new(row, col, 1, 1, col_width);
            cell.height = 1200;
            cell.style = CellStyle::boxed(0.12);
            let mut para = Para::new(ParaStyle::default());
            para.runs.push(Run::new("", CharStyle::plain(10.0)));
            cell.blocks.push(Block::P(para));
            table.cells.push(cell);
        }
    }
    insert_block_after(doc, path, Block::Table(table))
}

fn image_dimensions(kind: ImageKind, data: &[u8]) -> (u32, u32) {
    match kind {
        ImageKind::Png if data.len() >= 24 => {
            let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
            let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
            (w, h)
        }
        ImageKind::Gif if data.len() >= 10 => {
            let w = u16::from_le_bytes([data[6], data[7]]) as u32;
            let h = u16::from_le_bytes([data[8], data[9]]) as u32;
            (w, h)
        }
        ImageKind::Jpeg => {
            // SOF0~SOF15 마커에서 크기를 읽습니다.
            let mut i = 2usize;
            while i + 9 < data.len() {
                if data[i] != 0xFF {
                    i += 1;
                    continue;
                }
                let marker = data[i + 1];
                if (0xC0..=0xCF).contains(&marker) && marker != 0xC4 && marker != 0xC8 && marker != 0xCC {
                    let h = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
                    let w = u16::from_be_bytes([data[i + 7], data[i + 8]]) as u32;
                    return (w, h);
                }
                if i + 3 >= data.len() {
                    break;
                }
                let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
                if len < 2 {
                    break;
                }
                i += 2 + len;
            }
            (0, 0)
        }
        _ => (0, 0),
    }
}

/// 그림 파일(PNG·JPEG·GIF)을 넣어 고른 문단 뒤에 둡니다.
pub fn insert_image(doc: &mut Doc, path: &str, data: &[u8]) -> Result<()> {
    let Some(kind) = ImageKind::sniff(data) else {
        return err("PNG·JPEG·GIF 그림만 넣을 수 있어요.");
    };
    let (mut w, mut h) = image_dimensions(kind, data);
    if w == 0 || h == 0 {
        w = 800;
        h = 600;
    }
    let mut number = doc.images.len() + 1;
    let id = loop {
        let candidate = format!("image{number}");
        if doc.images.iter().all(|image| image.id != candidate) {
            break candidate;
        }
        number += 1;
    };
    doc.images.push(Image { id, kind, w, h, data: data.to_vec() });
    let index = doc.images.len() - 1;
    // 96dpi 기준 1px = 75 HWPUNIT, 본문 폭을 넘으면 줄입니다.
    let text_width = doc.page.text_width() as f32;
    let mut width = (w as f32 * 75.0).min(text_width * 0.9);
    if width <= 0.0 {
        width = text_width * 0.6;
    }
    let height = width * h as f32 / w as f32;
    insert_block_after(
        doc,
        path,
        Block::Image { index, width: width as u32, height: height as u32 },
    )
}

/// 붙여넣기 — 여러 줄 글을 문단으로 나눠 고른 자리 뒤에 넣습니다.
/// 고른 문단이 비어 있으면 그 자리에 첫 줄을 채웁니다.
pub fn insert_text(doc: &mut Doc, path: &str, text: &str) -> Result<()> {
    let owned = text.replace("\r\n", "\n");
    let lines: Vec<&str> = owned.split('\n').collect();
    if lines.iter().all(|line| line.trim().is_empty()) {
        return err("붙여넣을 글이 없어요.");
    }
    if path.trim().is_empty() {
        for line in lines {
            let mut para = Para::new(ParaStyle::default());
            para.runs.push(Run::new(line, CharStyle::plain(11.0)));
            doc.blocks.push(Block::P(para));
        }
        return Ok(());
    }
    let segs = parse_path(path)?;
    // 표 칸이면 칸 안에 문단으로 붙입니다.
    if let Some(Loc::Cell(cell)) = locate(&mut doc.blocks, &segs) {
        for line in lines {
            let mut para = Para::new(ParaStyle::default());
            para.runs.push(Run::new(line, CharStyle::plain(10.0)));
            cell.blocks.push(Block::P(para));
        }
        return Ok(());
    }
    let Some((blocks, index)) = parent_blocks(&mut doc.blocks, &segs) else {
        return err("붙여넣을 자리를 찾지 못했어요.");
    };
    let style = match &blocks[index] {
        Block::P(p) => p.first_style(),
        _ => CharStyle::plain(11.0),
    };
    let para_style = match &blocks[index] {
        Block::P(p) => p.style.clone(),
        _ => ParaStyle::default(),
    };
    let mut at = index;
    let mut rest = lines.as_slice();
    if let Block::P(p) = &mut blocks[index] {
        if p.is_empty() {
            p.set_text(lines[0]);
            rest = &lines[1..];
        }
    }
    for line in rest {
        at += 1;
        let mut para = Para::new(para_style.clone());
        para.runs.push(Run::new(*line, style.clone()));
        blocks.insert(at, Block::P(para));
    }
    Ok(())
}

// ── 머리말·꼬리말 ────────────────────────────────────────────────────

/// 머리말/꼬리말 글을 바꿉니다. `{쪽}` 자리에 자동 쪽 번호가 들어갑니다.
/// 빈 글을 주면 지웁니다.
pub fn set_header_footer(doc: &mut Doc, which: &str, text: &str) -> Result<()> {
    let target = match which {
        "header" => &mut doc.header,
        "footer" => &mut doc.footer,
        other => return err(format!("머리말/꼬리말 구분이 이상해요: {other}")),
    };
    if text.trim().is_empty() {
        target.clear();
        return Ok(());
    }
    let mut style = CharStyle::plain(10.0);
    let mut para_style = ParaStyle::default();
    para_style.align = Align::Center;
    if let Some(Block::P(old)) = target.first() {
        style = old.first_style();
        para_style = old.style.clone();
    }
    let mut para = Para::new(para_style);
    let mut rest = text;
    loop {
        let at = rest.find("{쪽}").or_else(|| rest.find("{page}"));
        match at {
            Some(index) => {
                let token_len = if rest[index..].starts_with("{쪽}") { "{쪽}".len() } else { "{page}".len() };
                if index > 0 {
                    para.runs.push(Run::new(&rest[..index], style.clone()));
                }
                let mut num_style = style.clone();
                num_style.page_num = true;
                para.runs.push(Run::new("", num_style));
                rest = &rest[index + token_len..];
            }
            None => {
                if !rest.is_empty() {
                    para.runs.push(Run::new(rest, style.clone()));
                }
                break;
            }
        }
    }
    if para.runs.is_empty() {
        para.runs.push(Run::new("", style));
    }
    *target = vec![Block::P(para)];
    Ok(())
}

// ── 표 작업 ──────────────────────────────────────────────────────────

fn locate_table_cell<'a>(
    blocks: &'a mut Vec<Block>,
    segs: &[Seg],
) -> Option<(&'a mut Table, u16, u16)> {
    let first = segs.first().copied()?;
    if first.kind != 'b' || first.a >= blocks.len() {
        return None;
    }
    let rest = &segs[1..];
    match &mut blocks[first.a] {
        Block::Table(table) => {
            let seg = rest.first().copied()?;
            if seg.kind != 'c' {
                return None;
            }
            if rest.len() == 1 {
                return Some((table, seg.a as u16, seg.b as u16));
            }
            // 표 칸 안의 표
            let cell = table.cell_mut(seg.a as u16, seg.b as u16)?;
            locate_table_cell(&mut cell.blocks, &rest[1..])
        }
        Block::Frame { blocks, .. } => locate_table_cell(blocks, rest),
        _ => None,
    }
}

fn empty_cell(row: u16, col: u16, width: u32, style: CellStyle) -> Cell {
    let mut cell = Cell::new(row, col, 1, 1, width.max(1000));
    cell.height = 1200;
    cell.style = style;
    let mut para = Para::new(ParaStyle::default());
    para.runs.push(Run::new("", CharStyle::plain(10.0)));
    cell.blocks.push(Block::P(para));
    cell
}

fn column_width(table: &Table, col: u16) -> u32 {
    if let Some(w) = table.col_widths.get(col as usize) {
        if *w > 0 {
            return *w;
        }
    }
    table
        .cells
        .iter()
        .find(|c| c.col == col)
        .map(|c| c.width / c.col_span.max(1) as u32)
        .unwrap_or(4000)
}

fn insert_row(table: &mut Table, at: u16) {
    for cell in &mut table.cells {
        if cell.row >= at {
            cell.row += 1;
        } else if cell.row + cell.row_span > at {
            cell.row_span += 1;
        }
    }
    table.rows += 1;
    // 병합 칸이 덮은 열은 새 칸을 만들지 않습니다.
    let covered: Vec<u16> = table
        .cells
        .iter()
        .filter(|c| c.row < at && c.row + c.row_span > at)
        .flat_map(|c| c.col..c.col + c.col_span)
        .collect();
    let style = table.cells.first().map(|c| c.style.clone()).unwrap_or_else(|| CellStyle::boxed(0.12));
    for col in 0..table.cols {
        if !covered.contains(&col) {
            let width = column_width(table, col);
            table.cells.push(empty_cell(at, col, width, style.clone()));
        }
    }
}

fn insert_col(table: &mut Table, at: u16) {
    for cell in &mut table.cells {
        if cell.col >= at {
            cell.col += 1;
        } else if cell.col + cell.col_span > at {
            cell.col_span += 1;
        }
    }
    table.cols += 1;
    let width = column_width(table, at.saturating_sub(1).min(table.cols - 2));
    if (at as usize) <= table.col_widths.len() && !table.col_widths.is_empty() {
        table.col_widths.insert(at as usize, width);
    }
    let covered: Vec<u16> = table
        .cells
        .iter()
        .filter(|c| c.col < at && c.col + c.col_span > at)
        .flat_map(|c| c.row..c.row + c.row_span)
        .collect();
    let style = table.cells.first().map(|c| c.style.clone()).unwrap_or_else(|| CellStyle::boxed(0.12));
    for row in 0..table.rows {
        if !covered.contains(&row) {
            table.cells.push(empty_cell(row, at, width, style.clone()));
        }
    }
}

fn delete_row(table: &mut Table, at: u16) -> Result<()> {
    if table.rows <= 1 {
        return err("마지막 행은 지울 수 없어요.");
    }
    table.cells.retain(|cell| !(cell.row == at && cell.row_span <= 1));
    for cell in &mut table.cells {
        if cell.row > at {
            cell.row -= 1;
        } else if cell.row <= at && cell.row + cell.row_span > at {
            cell.row_span -= 1;
        }
    }
    table.rows -= 1;
    Ok(())
}

fn delete_col(table: &mut Table, at: u16) -> Result<()> {
    if table.cols <= 1 {
        return err("마지막 열은 지울 수 없어요.");
    }
    table.cells.retain(|cell| !(cell.col == at && cell.col_span <= 1));
    for cell in &mut table.cells {
        if cell.col > at {
            cell.col -= 1;
        } else if cell.col <= at && cell.col + cell.col_span > at {
            cell.col_span -= 1;
        }
    }
    table.cols -= 1;
    if (at as usize) < table.col_widths.len() {
        table.col_widths.remove(at as usize);
    }
    Ok(())
}

fn merge_cells(table: &mut Table, row: u16, col: u16, right: bool) -> Result<()> {
    let Some(main_at) = table.cells.iter().position(|c| c.row == row && c.col == col) else {
        return err("병합할 칸을 찾지 못했어요.");
    };
    let (nrow, ncol) = if right {
        (row, col + table.cells[main_at].col_span)
    } else {
        (row + table.cells[main_at].row_span, col)
    };
    let Some(other_at) = table.cells.iter().position(|c| c.row == nrow && c.col == ncol) else {
        return err("옆에 병합할 칸이 없어요.");
    };
    if right && table.cells[other_at].row_span != table.cells[main_at].row_span {
        return err("행 높이가 다른 칸끼리는 옆으로 병합할 수 없어요.");
    }
    if !right && table.cells[other_at].col_span != table.cells[main_at].col_span {
        return err("열 너비가 다른 칸끼리는 아래로 병합할 수 없어요.");
    }
    let other = table.cells.remove(other_at);
    let main_at = table.cells.iter().position(|c| c.row == row && c.col == col).unwrap();
    let main = &mut table.cells[main_at];
    if right {
        main.col_span += other.col_span;
        main.width += other.width;
    } else {
        main.row_span += other.row_span;
        main.height += other.height;
    }
    for block in other.blocks {
        let keep = match &block {
            Block::P(p) => !p.is_empty(),
            _ => true,
        };
        if keep {
            main.blocks.push(block);
        }
    }
    Ok(())
}

fn split_cell(table: &mut Table, row: u16, col: u16) -> Result<()> {
    let Some(at) = table.cells.iter().position(|c| c.row == row && c.col == col) else {
        return err("나눌 칸을 찾지 못했어요.");
    };
    let (row_span, col_span, style) = {
        let cell = &table.cells[at];
        (cell.row_span, cell.col_span, cell.style.clone())
    };
    if row_span <= 1 && col_span <= 1 {
        return err("이미 나뉜 칸이에요.");
    }
    table.cells[at].row_span = 1;
    table.cells[at].col_span = 1;
    table.cells[at].width = column_width(table, col);
    for r in row..row + row_span {
        for c in col..col + col_span {
            if r == row && c == col {
                continue;
            }
            let width = column_width(table, c);
            table.cells.push(empty_cell(r, c, width, style.clone()));
        }
    }
    Ok(())
}

/// 표 작업 — addRowBelow · addRowAbove · deleteRow · addColRight · addColLeft ·
/// deleteCol · mergeRight · mergeDown · splitCell · cellFill · cellBorder · cellValign
pub fn table_op(doc: &mut Doc, path: &str, op: &str, value: &str) -> Result<()> {
    let segs = parse_path(path)?;
    let Some((table, row, col)) = locate_table_cell(&mut doc.blocks, &segs) else {
        return err("표 칸을 먼저 골라 주세요.");
    };
    let (row_span, col_span) = table
        .cell(row, col)
        .map(|c| (c.row_span, c.col_span))
        .ok_or_else(|| crate::Error::new("표 칸을 찾지 못했어요."))?;
    match op {
        "addRowBelow" => insert_row(table, row + row_span),
        "addRowAbove" => insert_row(table, row),
        "deleteRow" => delete_row(table, row)?,
        "addColRight" => insert_col(table, col + col_span),
        "addColLeft" => insert_col(table, col),
        "deleteCol" => delete_col(table, col)?,
        "mergeRight" => merge_cells(table, row, col, true)?,
        "mergeDown" => merge_cells(table, row, col, false)?,
        "splitCell" => split_cell(table, row, col)?,
        "cellFill" => {
            let cell = table.cell_mut(row, col).unwrap();
            if value.trim().is_empty() || value.eq_ignore_ascii_case("none") {
                cell.style.fill = None;
            } else {
                match style::parse_hex(value) {
                    Some(color) => cell.style.fill = Some(color),
                    None => return err(format!("색을 알아보지 못했어요: {value}")),
                }
            }
        }
        "cellBorder" => {
            let cell = table.cell_mut(row, col).unwrap();
            let shown = cell.style.borders.iter().any(|b| b.shown());
            let want = match value.trim() {
                "all" => true,
                "none" => false,
                _ => !shown,
            };
            for border in &mut cell.style.borders {
                border.kind = if want { 1 } else { 0 };
                if want && border.width <= 0.0 {
                    border.width = 0.12;
                }
            }
        }
        "cellValign" => {
            let cell = table.cell_mut(row, col).unwrap();
            cell.style.valign = match cell.style.valign {
                VAlign::Top => VAlign::Center,
                VAlign::Center => VAlign::Bottom,
                VAlign::Bottom => VAlign::Top,
            };
        }
        other => return err(format!("모르는 표 작업이에요: {other}")),
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with_two_paras() -> Doc {
        let mut doc = Doc::new_empty();
        if let Block::P(p) = &mut doc.blocks[0] {
            p.runs = vec![Run::new("첫 문단", CharStyle::plain(11.0))];
        }
        let mut second = Para::new(ParaStyle::default());
        second.runs.push(Run::new("둘째", CharStyle::plain(11.0)));
        doc.blocks.push(Block::P(second));
        doc
    }

    #[test]
    fn set_and_add_text() {
        let mut doc = doc_with_two_paras();
        set_text(&mut doc, "b0", "고친 글").unwrap();
        assert_eq!(doc.plain_text().lines().next().unwrap(), "고친 글");
        add_paragraph(&mut doc, "b0").unwrap();
        assert_eq!(doc.blocks.len(), 3);
        set_text(&mut doc, "b1", "새 문단").unwrap();
        assert!(doc.plain_text().contains("새 문단"));
        delete_paragraph(&mut doc, "b1").unwrap();
        assert_eq!(doc.blocks.len(), 2);
    }

    #[test]
    fn formatting_changes_runs() {
        let mut doc = doc_with_two_paras();
        format(&mut doc, "b0", "bold", "").unwrap();
        format(&mut doc, "b0", "color", "#ff0000").unwrap();
        format(&mut doc, "b0", "size", "16").unwrap();
        format(&mut doc, "b0", "align", "center").unwrap();
        let Block::P(p) = &doc.blocks[0] else { panic!() };
        assert!(p.runs[0].style.bold);
        assert_eq!(p.runs[0].style.color, 0xFF0000);
        assert!((p.runs[0].style.size - 16.0).abs() < 0.01);
        assert_eq!(p.style.align, Align::Center);
        // 한 번 더 누르면 풀립니다.
        format(&mut doc, "b0", "bold", "").unwrap();
        let Block::P(p) = &doc.blocks[0] else { panic!() };
        assert!(!p.runs[0].style.bold);
    }

    #[test]
    fn cell_text_and_format() {
        let mut doc = Doc::new_empty();
        let mut table = crate::Table { rows: 1, cols: 2, ..Default::default() };
        let mut cell = Cell::new(0, 0, 1, 1, 5000);
        let mut para = Para::new(ParaStyle::default());
        para.runs.push(Run::new("칸", CharStyle::plain(10.0)));
        cell.blocks.push(Block::P(para));
        table.cells.push(cell);
        let mut cell2 = Cell::new(0, 1, 1, 1, 5000);
        cell2.blocks.push(Block::P(Para::default()));
        table.cells.push(cell2);
        doc.blocks.push(Block::Table(table));

        set_text(&mut doc, "b1:c0,0:b0", "고친 칸").unwrap();
        format(&mut doc, "b1:c0,0", "underline", "1").unwrap();
        let Block::Table(t) = &doc.blocks[1] else { panic!() };
        assert_eq!(t.cells[0].text(), "고친 칸");
        let Block::P(p) = &t.cells[0].blocks[0] else { panic!() };
        assert!(p.runs[0].style.underline);
        assert!(set_text(&mut doc, "b1:c9,9", "x").is_err());
    }

    fn doc_with_table() -> Doc {
        let mut doc = Doc::new_empty();
        insert_table(&mut doc, "b0", 2, 3).unwrap();
        doc
    }

    fn table_of(doc: &Doc) -> &Table {
        doc.blocks
            .iter()
            .find_map(|b| match b {
                Block::Table(t) => Some(t),
                _ => None,
            })
            .expect("표가 있어야 합니다")
    }

    #[test]
    fn char_and_para_format_fields() {
        let mut doc = doc_with_two_paras();
        format(&mut doc, "b0", "strike", "").unwrap();
        format(&mut doc, "b0", "superscript", "").unwrap();
        format(&mut doc, "b0", "subscript", "").unwrap();
        format(&mut doc, "b0", "spacingDelta", "5").unwrap();
        format(&mut doc, "b0", "ratioDelta", "-10").unwrap();
        format(&mut doc, "b0", "sans", "1").unwrap();
        format(&mut doc, "b0", "shade", "#ffff00").unwrap();
        format(&mut doc, "b0", "indentDelta", "10").unwrap();
        format(&mut doc, "b0", "marginLeftDelta", "5").unwrap();
        format(&mut doc, "b0", "spaceBeforeDelta", "6").unwrap();
        format(&mut doc, "b0", "spaceAfterDelta", "3").unwrap();
        format(&mut doc, "b0", "lineSpacing", "200").unwrap();
        let Block::P(p) = &doc.blocks[0] else { panic!() };
        let style = &p.runs[0].style;
        assert!(style.strike && style.subscript && !style.superscript && style.sans);
        assert_eq!(style.shade, Some(0xFFFF00));
        assert!((style.spacing - 5.0).abs() < 0.01);
        assert!((style.ratio - 90.0).abs() < 0.01);
        assert!((p.style.indent - 1000.0).abs() < 0.01);
        assert!((p.style.margin_left - 500.0).abs() < 0.01);
        assert!((p.style.space_before - 600.0).abs() < 0.01);
        assert!((p.style.space_after - 300.0).abs() < 0.01);
        assert!((p.style.line_spacing - 200.0).abs() < 0.01);
    }

    #[test]
    fn bullet_and_number_lists() {
        let mut doc = doc_with_two_paras();
        format(&mut doc, "b0", "bullet", "").unwrap();
        assert!(doc.plain_text().starts_with("• 첫 문단"));
        format(&mut doc, "b0", "bullet", "").unwrap();
        assert!(doc.plain_text().starts_with("첫 문단"));
        format(&mut doc, "b0", "number", "").unwrap();
        format(&mut doc, "b1", "number", "").unwrap();
        let text = doc.plain_text();
        assert!(text.contains("1. 첫 문단"), "{text}");
        assert!(text.contains("2. 둘째"), "{text}");
        // 첫 번호를 빼면 뒤 번호가 당겨집니다.
        format(&mut doc, "b0", "number", "").unwrap();
        let text = doc.plain_text();
        assert!(text.contains("1. 둘째"), "{text}");
    }

    #[test]
    fn replace_all_across_runs_and_cells() {
        let mut doc = doc_with_two_paras();
        if let Block::P(p) = &mut doc.blocks[0] {
            p.runs = vec![
                Run::new("사과", CharStyle::plain(11.0)),
                Run::new("나무 사과", CharStyle { bold: true, ..CharStyle::plain(11.0) }),
            ];
        }
        let count = replace_all(&mut doc, "사과", "배").unwrap();
        assert_eq!(count, 2);
        assert!(doc.plain_text().contains("배나무 배"));
        assert!(replace_all(&mut doc, "", "x").is_err());
    }

    #[test]
    fn table_insert_and_row_col_ops() {
        let mut doc = doc_with_table();
        assert_eq!((table_of(&doc).rows, table_of(&doc).cols), (2, 3));
        set_text(&mut doc, "b1:c0,0:b0", "가").unwrap();
        table_op(&mut doc, "b1:c0,0", "addRowBelow", "").unwrap();
        assert_eq!(table_of(&doc).rows, 3);
        table_op(&mut doc, "b1:c0,0", "addColRight", "").unwrap();
        assert_eq!(table_of(&doc).cols, 4);
        assert_eq!(table_of(&doc).cells.len(), 12);
        table_op(&mut doc, "b1:c1,1", "deleteRow", "").unwrap();
        assert_eq!(table_of(&doc).rows, 2);
        table_op(&mut doc, "b1:c0,1", "deleteCol", "").unwrap();
        assert_eq!(table_of(&doc).cols, 3);
        assert!(doc.plain_text().contains('가'));
    }

    #[test]
    fn table_merge_split_fill_border() {
        let mut doc = doc_with_table();
        set_text(&mut doc, "b1:c0,0:b0", "왼쪽").unwrap();
        set_text(&mut doc, "b1:c0,1:b0", "오른쪽").unwrap();
        table_op(&mut doc, "b1:c0,0", "mergeRight", "").unwrap();
        let table = table_of(&doc);
        assert_eq!(table.cell(0, 0).unwrap().col_span, 2);
        assert!(table.cell(0, 1).is_none());
        assert!(doc.plain_text().contains("왼쪽") && doc.plain_text().contains("오른쪽"));
        table_op(&mut doc, "b1:c0,0", "cellFill", "#ddeeff").unwrap();
        table_op(&mut doc, "b1:c0,0", "cellBorder", "none").unwrap();
        table_op(&mut doc, "b1:c0,0", "cellValign", "").unwrap();
        let cell = table_of(&doc).cell(0, 0).unwrap();
        assert_eq!(cell.style.fill, Some(0xDDEEFF));
        assert!(cell.style.borders.iter().all(|b| !b.shown()));
        assert_eq!(cell.style.valign, VAlign::Center);
        table_op(&mut doc, "b1:c0,0", "splitCell", "").unwrap();
        let table = table_of(&doc);
        assert_eq!(table.cell(0, 0).unwrap().col_span, 1);
        assert!(table.cell(0, 1).is_some());
        table_op(&mut doc, "b1:c0,0", "mergeDown", "").unwrap();
        assert_eq!(table_of(&doc).cell(0, 0).unwrap().row_span, 2);
    }

    #[test]
    fn insert_image_and_text_and_header_footer() {
        let mut doc = doc_with_two_paras();
        // 1x1 PNG
        let png: Vec<u8> = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R',
            0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89,
        ];
        insert_image(&mut doc, "b0", &png).unwrap();
        assert_eq!(doc.images.len(), 1);
        assert!(matches!(doc.blocks[1], Block::Image { .. }));
        assert!(insert_image(&mut doc, "b0", b"not an image").is_err());
        insert_text(&mut doc, "b0", "붙인 첫 줄\n붙인 둘째 줄").unwrap();
        assert!(doc.plain_text().contains("붙인 첫 줄"));
        assert!(doc.plain_text().contains("붙인 둘째 줄"));
        set_header_footer(&mut doc, "header", "머리말 글").unwrap();
        set_header_footer(&mut doc, "footer", "- {쪽} -").unwrap();
        assert_eq!(doc.header.len(), 1);
        let Block::P(p) = &doc.footer[0] else { panic!() };
        assert!(p.runs.iter().any(|r| r.style.page_num));
        set_header_footer(&mut doc, "header", "").unwrap();
        assert!(doc.header.is_empty());
    }

    #[test]
    fn edited_document_roundtrips_hwpx() {
        let mut doc = doc_with_two_paras();
        format(&mut doc, "b0", "bold", "1").unwrap();
        format(&mut doc, "b0", "spacingDelta", "7").unwrap();
        format(&mut doc, "b0", "ratioDelta", "-15").unwrap();
        format(&mut doc, "b0", "superscript", "1").unwrap();
        format(&mut doc, "b1", "bullet", "").unwrap();
        format(&mut doc, "b1", "indentDelta", "10").unwrap();
        insert_table(&mut doc, "b1", 2, 2).unwrap();
        set_text(&mut doc, "b2:c0,0:b0", "칸 글").unwrap();
        table_op(&mut doc, "b2:c0,0", "mergeRight", "").unwrap();
        table_op(&mut doc, "b2:c0,0", "cellFill", "#ffeecc").unwrap();
        set_header_footer(&mut doc, "footer", "- {쪽} -").unwrap();
        let bytes = crate::hwpx_write::write(&doc, None).unwrap();
        let back = crate::open(&bytes).unwrap();
        let text = back.plain_text();
        assert!(text.contains("첫 문단"), "{text}");
        assert!(text.contains("• 둘째"), "{text}");
        assert!(text.contains("칸 글"), "{text}");
        let table = table_of(&back);
        assert_eq!(table.cell(0, 0).unwrap().col_span, 2);
        assert_eq!(table.cell(0, 0).unwrap().style.fill, Some(0xFFEECC));
        assert_eq!(back.footer.len(), 1);
        // 자간·장평·첨자가 저장→다시 열기에서 유지되는지
        let Block::P(p) = &back.blocks[0] else { panic!() };
        let style = &p.runs[0].style;
        assert!(style.bold && style.superscript, "{style:?}");
        assert!((style.spacing - 7.0).abs() < 0.6, "{style:?}");
        assert!((style.ratio - 85.0).abs() < 0.6, "{style:?}");
    }
}
