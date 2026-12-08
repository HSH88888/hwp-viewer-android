//! 문서 편집 — 문단 글자 고치기, 문단 넣고 빼기, 글자·문단 서식 바꾸기.
//!
//! 화면(안드로이드)은 블록마다 받은 길(`b3`, `b5:c0,0:b1`)로 무엇을 고칠지 가리킵니다.
//! 실행 취소는 부르는 쪽(JNI)이 문서를 통째로 복사해 두는 방식으로 합니다.

use crate::style;
use crate::{err, Align, Block, Cell, CharStyle, Doc, Para, ParaStyle, Result, Run, VAlign};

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
}
