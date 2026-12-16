//! 순수 Rust HWP·HWPX 파서·서식·편집·저장 코어 (v1.1.3).
//!
//! 두 형식을 같은 구조(`Doc`)로 뽑아 내고, 그 구조를 고쳐 표준 `.hwpx` 로 다시 씁니다.
//!
//! ```text
//!   .hwpx  ── ZIP(zip.rs) ── XML(xml.rs) ──┐
//!   .hwp   ── CFB(cfb.rs) ─ 낱개 레코드 ───┴──▶ Doc { 지면 · 문단 · 표 · 그림 · 머리말/꼬리말 }
//!                                              │
//!                                    edit.rs (편집) ─▶ hwpx_write.rs (표준 .hwpx)
//! ```
//!
//! 화면을 그리는 일은 안드로이드가 하고, 문서를 읽고 고치고 저장하는 일은 여기서 합니다.

pub mod bmp;
pub mod cfb;
pub mod edit;
pub mod hwp;
pub mod hwpx;
pub mod hwpx_write;
pub mod style;
pub mod xml;
pub mod zip;
pub mod zipwrite;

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

    /// HWP PARA_SHAPE 속성 bit 2~4(0=양쪽, 1=왼쪽, 2=오른쪽, 3=가운데, 4=배분, 5=나눔).
    /// 배분·나눔은 양쪽 정렬로 그립니다(예전 2비트 마스크는 5를 왼쪽으로 잘못 읽었습니다).
    pub fn from_hwp(code: u32) -> Align {
        match (code >> 2) & 0x7 {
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

    pub fn to_hwpx(self) -> &'static str {
        match self {
            Align::Left => "LEFT",
            Align::Center => "CENTER",
            Align::Right => "RIGHT",
            Align::Justify => "JUSTIFY",
        }
    }

    pub fn parse(value: &str) -> Align {
        match value {
            "left" => Align::Left,
            "center" => Align::Center,
            "right" => Align::Right,
            _ => Align::Justify,
        }
    }
}

/// 표 칸의 세로 정렬.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign {
    #[default]
    Top,
    Center,
    Bottom,
}

impl VAlign {
    pub fn as_str(self) -> &'static str {
        match self {
            VAlign::Top => "top",
            VAlign::Center => "center",
            VAlign::Bottom => "bottom",
        }
    }

    /// HWP LIST_HEADER 속성 5~6번 비트(0 위, 1 가운데, 2 아래).
    pub fn from_hwp(code: u32) -> VAlign {
        match (code >> 5) & 0x3 {
            1 => VAlign::Center,
            2 => VAlign::Bottom,
            _ => VAlign::Top,
        }
    }

    /// HWPX `<hp:subList vertAlign="...">`.
    pub fn from_hwpx(code: &str) -> VAlign {
        match code {
            "CENTER" => VAlign::Center,
            "BOTTOM" => VAlign::Bottom,
            _ => VAlign::Top,
        }
    }

    pub fn to_hwpx(self) -> &'static str {
        match self {
            VAlign::Top => "TOP",
            VAlign::Center => "CENTER",
            VAlign::Bottom => "BOTTOM",
        }
    }
}

/// 글자 하나하나에 붙는 모양.
#[derive(Debug, Clone, PartialEq)]
pub struct CharStyle {
    /// pt (파일에는 1/100 pt 로 저장됨).
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// 0xRRGGBB.
    pub color: u32,
    /// 글자 배경(음영) 0xRRGGBB. 없으면 None.
    pub shade: Option<u32>,
    /// 고딕 계열이면 true, 명조 계열이면 false.
    pub sans: bool,
    /// 자간 — 글자 크기에 대한 %(음수면 좁아짐). CHAR_SHAPE 21번 자리(한글).
    pub spacing: f32,
    /// 장평 — 글자 폭 비율 %(100 이 기본). CHAR_SHAPE 14번 자리(한글).
    pub ratio: f32,
    /// 위첨자 / 아래첨자 (속성 bit 15 / 16).
    pub superscript: bool,
    pub subscript: bool,
    /// 쪽 번호가 들어가는 자리(자동 번호).
    pub page_num: bool,
}

impl Default for CharStyle {
    fn default() -> CharStyle {
        CharStyle {
            size: 10.0,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            color: 0,
            shade: None,
            sans: false,
            spacing: 0.0,
            ratio: 100.0,
            superscript: false,
            subscript: false,
            page_num: false,
        }
    }
}

impl CharStyle {
    pub fn plain(size: f32) -> CharStyle {
        CharStyle { size, ..CharStyle::default() }
    }

    /// 글자를 이어 붙일 수 있는가(같은 모양인가).
    pub fn same_look(&self, other: &CharStyle) -> bool {
        (self.size - other.size).abs() < 0.01
            && self.bold == other.bold
            && self.italic == other.italic
            && self.underline == other.underline
            && self.strike == other.strike
            && self.color == other.color
            && self.shade == other.shade
            && self.sans == other.sans
            && (self.spacing - other.spacing).abs() < 0.01
            && (self.ratio - other.ratio).abs() < 0.01
            && self.superscript == other.superscript
            && self.subscript == other.subscript
    }
}

/// 문단에 붙는 모양.
#[derive(Debug, Clone, PartialEq)]
pub struct ParaStyle {
    pub align: Align,
    /// 첫 줄 들여쓰기(음수면 내어쓰기). HWPUNIT.
    pub indent: f32,
    pub margin_left: f32,
    pub margin_right: f32,
    pub space_before: f32,
    pub space_after: f32,
    /// 줄 간격 % (100 = 글자 크기만큼). `line_fixed` 면 HWPUNIT 고정값입니다.
    pub line_spacing: f32,
    /// 줄 간격이 고정값(HWPUNIT)인지. false 면 백분율입니다.
    pub line_fixed: bool,
}

impl Default for ParaStyle {
    fn default() -> ParaStyle {
        ParaStyle {
            align: Align::Justify,
            indent: 0.0,
            margin_left: 0.0,
            margin_right: 0.0,
            space_before: 0.0,
            space_after: 0.0,
            line_spacing: 160.0,
            line_fixed: false,
        }
    }
}

/// 테두리 한 줄.
#[derive(Debug, Clone, PartialEq)]
pub struct Border {
    /// 0 없음, 1 실선, 2 긴 점선, 3 점선, 4 일점쇄선, 5 이점쇄선, 6 이중선.
    pub kind: u8,
    /// mm.
    pub width: f32,
    /// 0xRRGGBB.
    pub color: u32,
}

impl Default for Border {
    fn default() -> Border {
        Border { kind: 0, width: 0.12, color: 0 }
    }
}

impl Border {
    pub fn solid(width: f32) -> Border {
        Border { kind: 1, width, color: 0 }
    }

    pub fn shown(&self) -> bool {
        self.kind != 0 && self.width > 0.0
    }
}

/// 표 칸에 붙는 모양.
#[derive(Debug, Clone, PartialEq)]
pub struct CellStyle {
    /// 배경(음영) 0xRRGGBB. 없으면 None.
    pub fill: Option<u32>,
    /// 왼쪽, 오른쪽, 위, 아래.
    pub borders: [Border; 4],
    /// 왼쪽, 오른쪽, 위, 아래 (HWPUNIT).
    pub padding: [f32; 4],
    pub valign: VAlign,
}

impl Default for CellStyle {
    fn default() -> CellStyle {
        CellStyle {
            fill: None,
            borders: [
                Border { kind: 0, width: 0.12, color: 0 },
                Border { kind: 0, width: 0.12, color: 0 },
                Border { kind: 0, width: 0.12, color: 0 },
                Border { kind: 0, width: 0.12, color: 0 },
            ],
            padding: [141.0, 141.0, 0.0, 0.0],
            valign: VAlign::Top,
        }
    }
}

impl CellStyle {
    pub fn boxed(width: f32) -> CellStyle {
        CellStyle {
            fill: None,
            borders: [
                Border::solid(width),
                Border::solid(width),
                Border::solid(width),
                Border::solid(width),
            ],
            padding: [141.0, 141.0, 0.0, 0.0],
            valign: VAlign::Top,
        }
    }
}

/// 한 문단. 글자 모양이 바뀌는 자리마다 `Run` 이 하나씩 붙습니다.
#[derive(Debug, Clone, Default)]
pub struct Para {
    pub runs: Vec<Run>,
    pub style: ParaStyle,
    /// 이 문단 앞에서 쪽을 나눕니다(한글의 `쪽 나누기`).
    pub page_break: bool,
}

impl Para {
    pub fn new(style: ParaStyle) -> Para {
        Para { runs: Vec::new(), style, page_break: false }
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for run in &self.runs {
            if run.style.page_num {
                out.push('#');
            } else {
                out.push_str(&run.text);
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.text.trim().is_empty() && !r.style.page_num)
    }

    /// 이 문단의 대표 글자 크기(가장 큰 글자).
    pub fn size(&self) -> f32 {
        let mut size = 0.0f32;
        for run in &self.runs {
            if run.style.size > size {
                size = run.style.size;
            }
        }
        if size <= 0.0 {
            10.0
        } else {
            size
        }
    }

    /// 첫 글자의 모양(없으면 기본).
    pub fn first_style(&self) -> CharStyle {
        self.runs
            .first()
            .map(|r| r.style.clone())
            .unwrap_or_else(|| CharStyle::plain(self.size()))
    }

    /// 마지막 글자 모양으로 이어 씁니다(같은 모양이면 run 을 늘리지 않음).
    pub fn push_text(&mut self, text: &str, style: &CharStyle) {
        if text.is_empty() {
            return;
        }
        if let Some(last) = self.runs.last_mut() {
            if last.style.same_look(style) {
                last.text.push_str(text);
                return;
            }
        }
        self.runs.push(Run { text: text.to_string(), style: style.clone() });
    }

    /// 글자를 통째로 바꿉니다(첫 글자 모양 유지).
    pub fn set_text(&mut self, text: &str) {
        let style = self.first_style();
        self.runs.clear();
        if !text.is_empty() {
            self.runs.push(Run { text: text.to_string(), style });
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Run {
    pub text: String,
    pub style: CharStyle,
}

impl Run {
    pub fn new(text: impl Into<String>, style: CharStyle) -> Run {
        Run { text: text.into(), style }
    }
}

#[derive(Debug, Clone)]
pub struct Table {
    pub rows: u16,
    pub cols: u16,
    pub cells: Vec<Cell>,
    /// 열마다의 폭(HWPUNIT). 비어 있으면 칸 폭으로 계산합니다.
    pub col_widths: Vec<u32>,
    /// 칸 사이 여백(HWPUNIT).
    pub cell_spacing: f32,
}

impl Default for Table {
    fn default() -> Table {
        Table { rows: 0, cols: 0, cells: Vec::new(), col_widths: Vec::new(), cell_spacing: 0.0 }
    }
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

    pub fn cell(&self, row: u16, col: u16) -> Option<&Cell> {
        self.cells.iter().find(|c| c.row == row && c.col == col)
    }

    pub fn cell_mut(&mut self, row: u16, col: u16) -> Option<&mut Cell> {
        self.cells.iter_mut().find(|c| c.row == row && c.col == col)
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
    pub height: u32,
    pub header: bool,
    pub style: CellStyle,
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
            height: 0,
            header: false,
            style: CellStyle::default(),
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

    pub fn first_para_mut(&mut self) -> &mut Para {
        let at = self.blocks.iter().position(|b| matches!(b, Block::P(_)));
        match at {
            Some(index) => match &mut self.blocks[index] {
                Block::P(p) => p,
                _ => unreachable!(),
            },
            None => {
                self.blocks.push(Block::P(Para::new(ParaStyle::default())));
                match self.blocks.last_mut() {
                    Some(Block::P(p)) => p,
                    _ => unreachable!(),
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum Block {
    P(Para),
    Table(Table),
    /// `Doc::images` 의 인덱스. width/height 는 HWPUNIT.
    Image { index: usize, width: u32, height: u32 },
    /// 글상자 — 안에 문단이 듭니다. width/height 는 HWPUNIT.
    Frame { width: u32, height: u32, blocks: Vec<Block> },
}

impl Block {
    pub fn as_para(&self) -> Option<&Para> {
        match self {
            Block::P(p) => Some(p),
            _ => None,
        }
    }

    pub fn as_para_mut(&mut self) -> Option<&mut Para> {
        match self {
            Block::P(p) => Some(p),
            _ => None,
        }
    }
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

    pub fn extension(self) -> &'static str {
        match self {
            ImageKind::Png => "png",
            ImageKind::Jpeg => "jpg",
            ImageKind::Gif => "gif",
            ImageKind::Rgba => "bmp",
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

/// 용지 설정 — 모든 값은 HWPUNIT(1/7200 인치).
#[derive(Debug, Clone, PartialEq)]
pub struct PageSetup {
    pub width: u32,
    pub height: u32,
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
    pub header: u32,
    pub footer: u32,
    pub gutter: u32,
    pub landscape: bool,
}

impl Default for PageSetup {
    fn default() -> PageSetup {
        // A4 세로 (210 x 297 mm).
        PageSetup {
            width: 59528,
            height: 84188,
            left: 4960,
            right: 4960,
            top: 5952,
            bottom: 2267,
            header: 5952,
            footer: 2267,
            gutter: 0,
            landscape: false,
        }
    }
}

impl PageSetup {
    pub fn text_width(&self) -> u32 {
        self.width.saturating_sub(self.left + self.right + self.gutter)
    }

    pub fn text_height(&self) -> u32 {
        self.height.saturating_sub(self.top + self.bottom)
    }
}

#[derive(Debug, Clone)]
pub struct Doc {
    pub format: &'static str,
    pub version: String,
    pub title: Option<String>,
    pub page: PageSetup,
    pub blocks: Vec<Block>,
    pub images: Vec<Image>,
    /// 머리말·꼬리말 (쪽마다 되풀이).
    pub header: Vec<Block>,
    pub footer: Vec<Block>,
    /// 쪽 번호를 아래 가운데에 찍을지.
    pub page_number: bool,
}

impl Doc {
    pub fn new(format: &'static str) -> Doc {
        Doc {
            format,
            version: String::new(),
            title: None,
            page: PageSetup::default(),
            blocks: Vec::new(),
            images: Vec::new(),
            header: Vec::new(),
            footer: Vec::new(),
            page_number: false,
        }
    }

    /// 새 빈 문서 — A4 한 쪽에 빈 문단 하나.
    pub fn new_empty() -> Doc {
        let mut doc = Doc::new("hwpx");
        let mut para = Para::new(ParaStyle::default());
        para.runs.push(Run::new("", CharStyle::plain(11.0)));
        doc.blocks.push(Block::P(para));
        doc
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
                    Block::Frame { blocks, .. } => count(blocks, paras, tables),
                    Block::Image { .. } => {}
                }
            }
        }
        count(&self.blocks, &mut paras, &mut tables);
        (paras, tables, self.images.len())
    }

    pub fn to_json(&self) -> String {
        let mut s = String::with_capacity(8192);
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
        let p = &self.page;
        s.push_str(&format!(
            ",\"page\":{{\"w\":{},\"h\":{},\"left\":{},\"right\":{},\"top\":{},\"bottom\":{},\"header\":{},\"footer\":{},\"gutter\":{},\"landscape\":{}}}",
            p.width, p.height, p.left, p.right, p.top, p.bottom, p.header, p.footer, p.gutter,
            if p.landscape { "true" } else { "false" }
        ));
        s.push_str(&format!(",\"pageNumber\":{}", if self.page_number { "true" } else { "false" }));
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
        s.push_str("],\"header\":");
        blocks_json(&self.header, "", &mut s);
        s.push_str(",\"footer\":");
        blocks_json(&self.footer, "", &mut s);
        s.push_str(",\"blocks\":");
        blocks_json(&self.blocks, "", &mut s);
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
            Block::Frame { blocks, .. } => blocks_text(blocks, out),
            Block::Image { .. } => {}
        }
    }
}

fn blocks_json(blocks: &[Block], prefix: &str, out: &mut String) {
    out.push('[');
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let path = format!("{prefix}b{i}");
        match block {
            Block::P(p) => para_json(p, &path, out),
            Block::Table(t) => {
                out.push_str(&format!(
                    "{{\"type\":\"table\",\"path\":\"{}\",\"rows\":{},\"cols\":{},\"spacing\":{},\"colw\":[",
                    path, t.rows, t.cols, num(t.cell_spacing)
                ));
                for (j, w) in t.col_widths.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    out.push_str(&w.to_string());
                }
                out.push_str("],\"cells\":[");
                for (j, cell) in t.cells.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    let cell_path = format!("{path}:c{},{}", cell.row, cell.col);
                    out.push_str(&format!(
                        "{{\"path\":\"{}\",\"r\":{},\"c\":{},\"rs\":{},\"cs\":{},\"w\":{},\"h\":{},\"header\":{},",
                        cell_path,
                        cell.row,
                        cell.col,
                        cell.row_span,
                        cell.col_span,
                        cell.width,
                        cell.height,
                        if cell.header { "true" } else { "false" }
                    ));
                    out.push_str("\"style\":");
                    cell_style_json(&cell.style, out);
                    out.push_str(",\"blocks\":");
                    blocks_json(&cell.blocks, &format!("{cell_path}:"), out);
                    out.push('}');
                }
                out.push_str("]}");
            }
            Block::Image { index, width, height } => {
                out.push_str(&format!(
                    "{{\"type\":\"image\",\"path\":\"{}\",\"index\":{},\"w\":{},\"h\":{}}}",
                    path, index, width, height
                ));
            }
            Block::Frame { width, height, blocks } => {
                out.push_str(&format!(
                    "{{\"type\":\"frame\",\"path\":\"{}\",\"w\":{},\"h\":{},\"blocks\":",
                    path, width, height
                ));
                blocks_json(blocks, &format!("{path}:"), out);
                out.push('}');
            }
        }
    }
    out.push(']');
}

fn para_json(p: &Para, path: &str, out: &mut String) {
    out.push_str("{\"type\":\"p\",\"path\":\"");
    out.push_str(path);
    out.push_str("\",\"align\":\"");
    out.push_str(p.style.align.as_str());
    out.push('"');
    if p.style.indent != 0.0 {
        out.push_str(&format!(",\"indent\":{}", num(p.style.indent)));
    }
    if p.style.margin_left != 0.0 {
        out.push_str(&format!(",\"ml\":{}", num(p.style.margin_left)));
    }
    if p.style.margin_right != 0.0 {
        out.push_str(&format!(",\"mr\":{}", num(p.style.margin_right)));
    }
    if p.style.space_before != 0.0 {
        out.push_str(&format!(",\"sb\":{}", num(p.style.space_before)));
    }
    if p.style.space_after != 0.0 {
        out.push_str(&format!(",\"sa\":{}", num(p.style.space_after)));
    }
    out.push_str(&format!(",\"ls\":{}", num(p.style.line_spacing)));
    if p.style.line_fixed {
        out.push_str(",\"lsf\":true");
    }
    if p.page_break {
        out.push_str(",\"pb\":true");
    }
    out.push_str(&format!(",\"size\":{},", num(p.size())));
    out.push_str("\"runs\":[");
    for (j, run) in p.runs.iter().enumerate() {
        if j > 0 {
            out.push(',');
        }
        out.push_str("{\"t\":\"");
        push_escaped(out, &run.text);
        out.push_str(&format!(
            "\",\"size\":{},\"bold\":{},\"italic\":{},\"under\":{},\"strike\":{},\"color\":\"#{:06x}\",\"sans\":{},\"pg\":{}",
            num(run.style.size),
            run.style.bold,
            run.style.italic,
            run.style.underline,
            run.style.strike,
            run.style.color,
            run.style.sans,
            run.style.page_num
        ));
        if let Some(shade) = run.style.shade {
            out.push_str(&format!(",\"shade\":\"#{shade:06x}\""));
        }
        if run.style.spacing != 0.0 {
            out.push_str(&format!(",\"sp\":{}", num(run.style.spacing)));
        }
        if (run.style.ratio - 100.0).abs() > 0.01 {
            out.push_str(&format!(",\"ratio\":{}", num(run.style.ratio)));
        }
        if run.style.superscript {
            out.push_str(",\"sup\":true");
        }
        if run.style.subscript {
            out.push_str(",\"sub\":true");
        }
        out.push('}');
    }
    out.push_str("]}");
}

fn cell_style_json(style: &CellStyle, out: &mut String) {
    out.push('{');
    match style.fill {
        Some(fill) => out.push_str(&format!("\"fill\":\"#{fill:06x}\",")),
        None => out.push_str("\"fill\":null,"),
    }
    out.push_str(&format!("\"valign\":\"{}\",", style.valign.as_str()));
    out.push_str(&format!(
        "\"pad\":[{},{},{},{}],",
        num(style.padding[0]),
        num(style.padding[1]),
        num(style.padding[2]),
        num(style.padding[3])
    ));
    out.push_str("\"borders\":[");
    for (i, border) in style.borders.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"k\":{},\"w\":{},\"c\":\"#{:06x}\"}}",
            border.kind,
            num(border.width),
            border.color
        ));
    }
    out.push_str("]}");
}

fn num(value: f32) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 0.001 {
        format!("{}", rounded as i64)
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

/// XML 속성·본문용 이스케이프.
pub fn escape_xml(out: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' => out.push(' '),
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
