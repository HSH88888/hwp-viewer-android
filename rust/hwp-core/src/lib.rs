//! 순수 Rust HWP·HWPX 파서 코어.
//!
//! 두 형식을 같은 구조(`Doc`)로 뽑아 냅니다.
//!
//! ```text
//!   .hwpx  ── ZIP(zip.rs) ── XML(xml.rs) ──┐
//!   .hwp   ── CFB(cfb.rs) ─ 낱개 레코드 ───┴──▶ Doc { 문단 · 표 · 그림 }
//! ```
//!
//! 화면을 그리는 일은 안드로이드가 하고, 문서를 읽어 구조로 바꾸는 일만 여기서 합니다.

pub mod bmp;
pub mod cfb;
pub mod hwp;
pub mod hwpx;
pub mod xml;
pub mod zip;

use std::fmt;

/// 문서에서 온갖 이유로 실패할 수 있는 지점을 한 가지 오류로 모읍니다.
#[derive(Debug, Clone)]
pub struct Error {
    pub message: String,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Error {
        Error { message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn err<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::new(message))
}

/// 문단 정렬.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Justify,
    Left,
    Center,
    Right,
}

impl Align {
    pub fn as_str(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "justify",
        }
    }

    /// HWP PARA_SHAPE 속성값(0=양쪽, 1=왼쪽, 2=오른쪽, 3=가운데).
    pub fn from_hwp(code: u32) -> Align {
        // PARA_SHAPE 속성의 2~3번 비트가 정렬입니다.
        match (code >> 2) & 0x3 {
            1 => Align::Left,
            2 => Align::Right,
            3 => Align::Center,
            _ => Align::Justify,
        }
    }

    /// HWPX `<hh:align horizontal="...">`.
    pub fn from_hwpx(code: &str) -> Align {
        match code {
            "LEFT" => Align::Left,
            "CENTER" => Align::Center,
            "RIGHT" => Align::Right,
            _ => Align::Justify,
        }
    }
}

/// 한 문단. 글자 모양이 바뀌는 자리마다 `Run` 이 하나씩 붙습니다.
#[derive(Debug, Clone, Default)]
pub struct Para {
    pub runs: Vec<Run>,
    pub align: Align,
    pub indent: f32,
    pub size: f32,
}

impl Para {
    pub fn new(align: Align, size: f32) -> Para {
        Para { runs: Vec::new(), align, indent: 0.0, size }
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for run in &self.runs {
            out.push_str(&run.text);
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.text.trim().is_empty())
    }

    /// 마지막 글자 모양으로 이어 씁니다(같은 모양이면 run 을 늘리지 않음).
    pub fn push_text(&mut self, text: &str, size: f32, bold: bool) {
        if text.is_empty() {
            return;
        }
        if let Some(last) = self.runs.last_mut() {
            if (last.size - size).abs() < 0.01 && last.bold == bold {
                last.text.push_str(text);
                return;
            }
        }
        self.runs.push(Run { text: text.to_string(), size, bold });
    }
}

#[derive(Debug, Clone, Default)]
pub struct Run {
    pub text: String,
    pub size: f32,
    pub bold: bool,
}

#[derive(Debug, Clone)]
pub struct Table {
    pub rows: u16,
    pub cols: u16,
    pub cells: Vec<Cell>,
}

impl Table {
    /// 병합으로 덮인 칸까지 포함한 격자. 값은 `cells` 의 인덱스.
    pub fn grid(&self) -> Vec<Vec<Option<usize>>> {
        let rows = self.rows as usize;
        let cols = self.cols as usize;
        let mut grid = vec![vec![None; cols]; rows];
        for (index, cell) in self.cells.iter().enumerate() {
            let row = cell.row as usize;
            let col = cell.col as usize;
            if row < rows && col < cols {
                grid[row][col] = Some(index);
            }
        }
        grid
    }
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub row: u16,
    pub col: u16,
    pub row_span: u16,
    pub col_span: u16,
    /// HWPUNIT(1/7200 인치).
    pub width: u32,
    pub blocks: Vec<Block>,
}

impl Cell {
    pub fn new(row: u16, col: u16, row_span: u16, col_span: u16, width: u32) -> Cell {
        Cell {
            row,
            col,
            row_span: row_span.max(1),
            col_span: col_span.max(1),
            width,
            blocks: Vec::new(),
        }
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for block in &self.blocks {
            if let Block::P(p) = block {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&p.text());
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
pub enum Block {
    P(Para),
    Table(Table),
    /// `Doc::images` 의 인덱스. width/height 는 HWPUNIT.
    Image { index: usize, width: u32, height: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Gif,
    /// BMP 는 앱에서 바로 쓸 수 있게 RGBA 로 풀어 둡니다.
    Rgba,
}

impl ImageKind {
    pub fn mime(self) -> &'static str {
        match self {
            ImageKind::Png => "image/png",
            ImageKind::Jpeg => "image/jpeg",
            ImageKind::Gif => "image/gif",
            ImageKind::Rgba => "image/raw",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ImageKind::Png => "png",
            ImageKind::Jpeg => "jpg",
            ImageKind::Gif => "gif",
            ImageKind::Rgba => "rgba",
        }
    }

    pub fn sniff(data: &[u8]) -> Option<ImageKind> {
        if data.len() < 8 {
            return None;
        }
        if data.starts_with(&[0x89, b'P', b'N', b'G']) {
            return Some(ImageKind::Png);
        }
        if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Some(ImageKind::Jpeg);
        }
        if data.starts_with(b"GIF8") {
            return Some(ImageKind::Gif);
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct Image {
    pub id: String,
    pub kind: ImageKind,
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Doc {
    pub format: &'static str,
    pub version: String,
    pub title: Option<String>,
    pub blocks: Vec<Block>,
    pub images: Vec<Image>,
}

impl Doc {
    pub fn new(format: &'static str) -> Doc {
        Doc { format, version: String::new(), title: None, blocks: Vec::new(), images: Vec::new() }
    }

    pub fn image(&self, id: &str) -> Option<&Image> {
        self.images.iter().find(|i| i.id == id)
    }

    /// 지면에 흐르는 순서대로 읽은 전체 글. 표는 칸마다 줄을 바꿔 넣습니다.
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        blocks_text(&self.blocks, &mut out);
        out
    }

    pub fn stats(&self) -> (usize, usize, usize) {
        let mut paras = 0;
        let mut tables = 0;
        fn count(blocks: &[Block], paras: &mut usize, tables: &mut usize) {
            for block in blocks {
                match block {
                    Block::P(_) => *paras += 1,
                    Block::Table(t) => {
                        *tables += 1;
                        for cell in &t.cells {
                            count(&cell.blocks, paras, tables);
                        }
                    }
                    Block::Image { .. } => {}
                }
            }
        }
        count(&self.blocks, &mut paras, &mut tables);
        (paras, tables, self.images.len())
    }

    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(4096);
        s.push_str("{\"ok\":true,\"format\":\"");
        s.push_str(self.format);
        s.push_str("\",\"version\":\"");
        push_escaped(&mut s, &self.version);
        s.push('"');
        if let Some(title) = &self.title {
            s.push_str(",\"title\":\"");
            push_escaped(&mut s, title);
            s.push('"');
        }
        let (paras, tables, images) = self.stats();
        s.push_str(&format!(
            ",\"stats\":{{\"paras\":{paras},\"tables\":{tables},\"images\":{images}}}"
        ));
        s.push_str(",\"images\":[");
        for (i, image) in self.images.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!(
                "{{\"id\":\"{}\",\"kind\":\"{}\",\"w\":{},\"h\":{},\"bytes\":{}}}",
                escape_str(&image.id),
                image.kind.as_str(),
                image.w,
                image.h,
                image.data.len()
            ));
        }
        s.push_str("],\"blocks\":");
        blocks_json(&self.blocks, &mut s);
        s.push('}');
        s
    }
}

fn blocks_text(blocks: &[Block], out: &mut String) {
    for block in blocks {
        match block {
            Block::P(p) => {
                out.push_str(&p.text());
                out.push('\n');
            }
            Block::Table(t) => {
                for cell in &t.cells {
                    blocks_text(&cell.blocks, out);
                }
            }
            Block::Image { .. } => {}
        }
    }
}

fn blocks_json(blocks: &[Block], out: &mut String) {
    out.push('[');
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        match block {
            Block::P(p) => {
                out.push_str("{\"type\":\"p\",\"align\":\"");
                out.push_str(p.align.as_str());
                out.push('"');
                if p.indent > 0.0 {
                    out.push_str(&format!(",\"indent\":{}", num(p.indent)));
                }
                out.push_str(",\"runs\":[");
                for (j, run) in p.runs.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    out.push_str("{\"t\":\"");
                    push_escaped(out, &run.text);
                    out.push_str(&format!("\",\"size\":{},\"bold\":{}", num(run.size), run.bold));
                    out.push('}');
                }
                out.push_str("]}");
            }
            Block::Table(t) => {
                out.push_str(&format!("{{\"type\":\"table\",\"rows\":{},\"cols\":{},\"cells\":[", t.rows, t.cols));
                for (j, cell) in t.cells.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    out.push_str(&format!(
                        "{{\"r\":{},\"c\":{},\"rs\":{},\"cs\":{},\"w\":{},\"blocks\":",
                        cell.row, cell.col, cell.row_span, cell.col_span, cell.width
                    ));
                    blocks_json(&cell.blocks, out);
                    out.push('}');
                }
                out.push_str("]}");
            }
            Block::Image { index, width, height } => {
                out.push_str(&format!(
                    "{{\"type\":\"image\",\"index\":{},\"w\":{},\"h\":{}}}",
                    index, width, height
                ));
            }
        }
    }
    out.push(']');
}

fn num(value: f32) -> String {
    if !value.is_finite() {
        return "10.0".to_string();
    }
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 0.05 {
        format!("{:.1}", rounded)
    } else {
        format!("{:.1}", rounded)
    }
}

fn escape_str(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    push_escaped(&mut out, value);
    out
}

/// JSON 문자열 본문용 이스케이프. 제어문자는 `\u00XX` 로, 나머지는 그대로(UTF-8).
pub fn push_escaped(out: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
}

/// 형식을 가리지 않고 열어 줍니다. 확장자가 아니라 파일 앞머리로 판단합니다.
pub fn open(data: &[u8]) -> Result<Doc> {
    if data.is_empty() {
        return err("빈 파일이에요.");
    }
    if data.starts_with(b"PK\x03\x04") || data.starts_with(b"PK\x05\x06") {
        return hwpx::parse(data);
    }
    if data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return hwp::parse(data);
    }
    if data.starts_with(b"<") {
        return err("HTML 로 저장된 파일 같아요. 한글 문서(.hwp · .hwpx)가 아니에요.");
    }
    if data.len() >= 2 && data[0] == b'P' && data[1] == b'K' {
        return hwpx::parse(data);
    }
    err("한글 문서가 아니에요. .hwp 또는 .hwpx 파일을 열어 주세요.")
}
