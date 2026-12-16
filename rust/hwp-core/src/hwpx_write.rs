//! `.hwpx` 쓰기 — 편집한 구조를 표준 OWPML(HWPX) 로 다시 묶습니다.
//!
//! 문서 하나를 `Contents/header.xml`(글자·문단·테두리 모양표) + `Contents/section0.xml`(본문) +
//! `Contents/content.hpf`(목차) + `BinData/*`(그림) 로 만들고, `mimetype` 을 첫 항목으로 하는
//! ZIP 에 담습니다. 원본이 `.hwpx` 였다면 우리가 다시 쓰지 않는 항목(미리보기 등)은 그대로
//! 옮겨 구조를 지킵니다.

use crate::bmp;
use crate::style;
use crate::{
    err, Align, Block, CellStyle, CharStyle, Doc, ImageKind, ParaStyle, Result,
};
use std::collections::HashMap;
use std::fmt::Write as _;

const NAMESPACES: &str = concat!(
    " xmlns:ha=\"http://www.hancom.co.kr/hwpml/2011/app\"",
    " xmlns:hp=\"http://www.hancom.co.kr/hwpml/2011/paragraph\"",
    " xmlns:hp10=\"http://www.hancom.co.kr/hwpml/2016/paragraph\"",
    " xmlns:hs=\"http://www.hancom.co.kr/hwpml/2011/section\"",
    " xmlns:hc=\"http://www.hancom.co.kr/hwpml/2011/core\"",
    " xmlns:hh=\"http://www.hancom.co.kr/hwpml/2011/head\"",
    " xmlns:hhs=\"http://www.hancom.co.kr/hwpml/2011/history\"",
    " xmlns:hm=\"http://www.hancom.co.kr/hwpml/2011/master-page\"",
    " xmlns:hpf=\"http://www.hancom.co.kr/schema/2011/hpf\"",
    " xmlns:dc=\"http://purl.org/dc/elements/1.1/\"",
    " xmlns:opf=\"http://www.idpf.org/2007/opf/\"",
    " xmlns:ooxmlchart=\"http://www.hancom.co.kr/hwpml/2016/ooxmlchart\"",
    " xmlns:epub=\"http://www.idpf.org/2007/ops\"",
    " xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\""
);

const VERSION_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?>",
    "<hv:HCFVersion xmlns:hv=\"http://www.hancom.co.kr/hwpml/2011/version\" ",
    "tagetApplication=\"WORDPROCESSOR\" major=\"5\" minor=\"1\" micro=\"0\" buildNumber=\"1\" ",
    "os=\"11\" xmlVersion=\"1.2\" application=\"Hancom Office Hangul\" ",
    "appVersion=\"11, 0, 0, 2129 WIN32LEWindows_8\"/>"
);

const SETTINGS_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?>",
    "<ha:HWPApplicationSetting xmlns:ha=\"http://www.hancom.co.kr/hwpml/2011/app\" ",
    "xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\">",
    "<ha:CaretPosition listIDRef=\"0\" paraIDRef=\"0\" pos=\"0\"/>",
    "<config:config-item-set name=\"PrintInfo\">",
    "<config:config-item name=\"PrintAutoFootNote\" type=\"boolean\">false</config:config-item>",
    "<config:config-item name=\"PrintAutoHeadNote\" type=\"boolean\">false</config:config-item>",
    "<config:config-item name=\"PrintMethod\" type=\"short\">0</config:config-item>",
    "<config:config-item name=\"OverlapSize\" type=\"short\">0</config:config-item>",
    "<config:config-item name=\"PrintCropMark\" type=\"short\">0</config:config-item>",
    "<config:config-item name=\"BinderHoleType\" type=\"short\">0</config:config-item>",
    "<config:config-item name=\"ZoomX\" type=\"short\">100</config:config-item>",
    "<config:config-item name=\"ZoomY\" type=\"short\">100</config:config-item>",
    "</config:config-item-set></ha:HWPApplicationSetting>"
);

const CONTAINER_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?>",
    "<ocf:container xmlns:ocf=\"urn:oasis:names:tc:opendocument:xmlns:container\" ",
    "xmlns:hpf=\"http://www.hancom.co.kr/schema/2011/hpf\"><ocf:rootfiles>",
    "<ocf:rootfile full-path=\"Contents/content.hpf\" media-type=\"application/hwpml-package+xml\"/>",
    "</ocf:rootfiles></ocf:container>"
);

const MANIFEST_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?>",
    "<odf:manifest xmlns:odf=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"/>"
);

fn char_key(style: &CharStyle) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{:?}|{}|{}|{}|{}|{}",
        style.size,
        style.bold,
        style.italic,
        style.underline,
        style.strike,
        style.color,
        style.shade,
        style.sans,
        style.spacing,
        style.ratio,
        style.superscript,
        style.subscript
    )
}

fn para_key(style: &ParaStyle) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        style.align.as_str(),
        style.indent,
        style.margin_left,
        style.margin_right,
        style.space_before,
        style.space_after,
        style.line_spacing,
        style.line_fixed
    )
}

fn cell_key(style: &CellStyle) -> String {
    let mut key = String::new();
    for border in &style.borders {
        let _ = write!(key, "{}:{}:{:06x};", border.kind, border.width, border.color);
    }
    let _ = write!(key, "|{:?}", style.fill);
    key
}

#[derive(Default)]
struct Tables {
    chars: Vec<CharStyle>,
    char_ids: HashMap<String, u32>,
    paras: Vec<ParaStyle>,
    para_ids: HashMap<String, u32>,
    fills: Vec<CellStyle>,
    fill_ids: HashMap<String, u32>,
}

impl Tables {
    fn new(doc: &Doc) -> Tables {
        let mut tables = Tables::default();
        let mut first = doc
            .blocks
            .iter()
            .find_map(|b| b.as_para().and_then(|p| p.runs.first()).map(|r| r.style.clone()))
            .unwrap_or_else(|| CharStyle::plain(11.0));
        first.page_num = false;
        tables.char_id(&first);
        tables.para_id(&ParaStyle::default());
        tables.fill_id(&CellStyle::default());
        tables
    }

    fn char_id(&mut self, style: &CharStyle) -> u32 {
        let mut plain = style.clone();
        plain.page_num = false;
        let key = char_key(&plain);
        if let Some(id) = self.char_ids.get(&key) {
            return *id;
        }
        let id = self.chars.len() as u32;
        self.chars.push(plain);
        self.char_ids.insert(key, id);
        id
    }

    fn para_id(&mut self, style: &ParaStyle) -> u32 {
        let key = para_key(style);
        if let Some(id) = self.para_ids.get(&key) {
            return *id;
        }
        let id = self.paras.len() as u32;
        self.paras.push(style.clone());
        self.para_ids.insert(key, id);
        id
    }

    fn fill_id(&mut self, style: &CellStyle) -> u32 {
        let key = cell_key(style);
        if let Some(id) = self.fill_ids.get(&key) {
            return *id;
        }
        let id = self.fills.len() as u32 + 1;
        self.fills.push(style.clone());
        self.fill_ids.insert(key, id);
        id
    }

    fn char_of(&self, style: &CharStyle) -> u32 {
        let mut plain = style.clone();
        plain.page_num = false;
        self.char_ids.get(&char_key(&plain)).copied().unwrap_or(0)
    }

    fn para_of(&self, style: &ParaStyle) -> u32 {
        self.para_ids.get(&para_key(style)).copied().unwrap_or(0)
    }

    fn fill_of(&self, style: &CellStyle) -> u32 {
        self.fill_ids.get(&cell_key(style)).copied().unwrap_or(1)
    }
}

fn walk_blocks(blocks: &[Block], tables: &mut Tables) {
    for block in blocks {
        match block {
            Block::P(p) => {
                tables.para_id(&p.style);
                for run in &p.runs {
                    tables.char_id(&run.style);
                }
            }
            Block::Table(table) => {
                for cell in &table.cells {
                    tables.fill_id(&cell.style);
                    walk_blocks(&cell.blocks, tables);
                }
            }
            Block::Frame { blocks, .. } => walk_blocks(blocks, tables),
            Block::Image { .. } => {}
        }
    }
}

/// 문서 하나를 `.hwpx` 바이트로. `original` 이 있으면 다시 쓰지 않는 항목을 그대로 옮깁니다.
pub fn write(doc: &Doc, original: Option<&[u8]>) -> Result<Vec<u8>> {
    let mut tables = Tables::new(doc);
    walk_blocks(&doc.blocks, &mut tables);
    walk_blocks(&doc.header, &mut tables);
    walk_blocks(&doc.footer, &mut tables);

    // 그림 — BinData 항목과 아이다를 정합니다.
    let mut bin_entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut bin_ids: Vec<String> = Vec::new();
    for (index, image) in doc.images.iter().enumerate() {
        let name = format!("image{}", index + 1);
        let data = match image.kind {
            ImageKind::Rgba => bmp::encode_rgba(image.w, image.h, &image.data),
            _ => image.data.clone(),
        };
        let ext = if image.kind == ImageKind::Rgba { "bmp" } else { image.kind.extension() };
        bin_entries.push((format!("BinData/{name}.{ext}"), data));
        bin_ids.push(name);
    }

    let header = build_header(&tables);
    let section = build_section(doc, &tables, &bin_ids);
    let content = build_content(doc, &bin_ids);

    let mut entries: Vec<(String, Vec<u8>, bool)> = Vec::new();
    entries.push(("mimetype".to_string(), b"application/hwp+zip".to_vec(), true));
    entries.push(("version.xml".to_string(), VERSION_XML.as_bytes().to_vec(), false));
    entries.push(("settings.xml".to_string(), SETTINGS_XML.as_bytes().to_vec(), false));
    entries.push(("META-INF/container.xml".to_string(), CONTAINER_XML.as_bytes().to_vec(), false));
    entries.push(("META-INF/manifest.xml".to_string(), MANIFEST_XML.as_bytes().to_vec(), false));
    entries.push(("Contents/content.hpf".to_string(), content.into_bytes(), false));
    entries.push(("Contents/header.xml".to_string(), header.into_bytes(), false));
    entries.push(("Contents/section0.xml".to_string(), section.into_bytes(), false));
    for (name, data) in bin_entries {
        entries.push((name, data, false));
    }

    // 원본에서 그대로 살릴 항목(미리보기 등)
    if let Some(bytes) = original {
        if let Ok(zip) = crate::zip::Zip::open(bytes) {
            for name in zip.names() {
                let lower = name.to_ascii_lowercase();
                let skip = lower == "mimetype"
                    || lower == "version.xml"
                    || lower == "settings.xml"
                    || lower.starts_with("meta-inf/")
                    || lower == "contents/content.hpf"
                    || lower == "contents/header.xml"
                    || lower.starts_with("contents/section")
                    || lower.starts_with("bindata/");
                if skip {
                    continue;
                }
                if let Some(data) = zip.get(name) {
                    entries.push((name.clone(), data.to_vec(), false));
                }
            }
        }
    }

    Ok(crate::zipwrite::build(&entries))
}

fn build_header(tables: &Tables) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?>");
    out.push_str("<hh:head");
    out.push_str(NAMESPACES);
    out.push_str(" version=\"1.2\" secCnt=\"1\">");
    out.push_str("<hh:beginNum page=\"1\" footnote=\"1\" endnote=\"1\" pic=\"1\" tbl=\"1\" equation=\"1\"/>");
    out.push_str("<hh:refList>");

    const LANGS: [&str; 7] = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];
    out.push_str("<hh:fontfaces itemCnt=\"7\">");
    for lang in LANGS {
        let _ = write!(out, "<hh:fontface lang=\"{lang}\" fontCnt=\"2\">");
        out.push_str(concat!(
            "<hh:font id=\"0\" face=\"바탕\" type=\"TTF\" isEmbedded=\"0\">",
            "<hh:typeInfo familyType=\"FCAT_MYUNGJO\" weight=\"6\" proportion=\"0\" contrast=\"0\" ",
            "strokeVariation=\"1\" armStyle=\"1\" letterform=\"1\" midline=\"1\" xHeight=\"1\"/>",
            "</hh:font>"
        ));
        out.push_str(concat!(
            "<hh:font id=\"1\" face=\"맑은 고딕\" type=\"TTF\" isEmbedded=\"0\">",
            "<hh:typeInfo familyType=\"FCAT_GOTHIC\" weight=\"6\" proportion=\"0\" contrast=\"0\" ",
            "strokeVariation=\"1\" armStyle=\"1\" letterform=\"1\" midline=\"1\" xHeight=\"1\"/>",
            "</hh:font>"
        ));
        out.push_str("</hh:fontface>");
    }
    out.push_str("</hh:fontfaces>");

    let _ = write!(out, "<hh:borderFills itemCnt=\"{}\">", tables.fills.len());
    for (index, style) in tables.fills.iter().enumerate() {
        let id = index as u32 + 1;
        let _ = write!(
            out,
            "<hh:borderFill id=\"{id}\" threeD=\"0\" shadow=\"0\" centerLine=\"NONE\" breakCellSeparateLine=\"0\">"
        );
        out.push_str("<hh:slash type=\"NONE\" Crooked=\"0\" isCounter=\"0\"/>");
        out.push_str("<hh:backSlash type=\"NONE\" Crooked=\"0\" isCounter=\"0\"/>");
        const SIDES: [&str; 4] = ["leftBorder", "rightBorder", "topBorder", "bottomBorder"];
        for (side, name) in SIDES.iter().enumerate() {
            let border = &style.borders[side];
            let kind = style::border_kind_to_hwpx(border.kind);
            let width = if border.width > 0.0 { border.width } else { 0.12 };
            let _ = write!(
                out,
                "<hh:{name} type=\"{kind}\" width=\"{width:.2} mm\" color=\"{}\"/>",
                style::hex(border.color)
            );
        }
        out.push_str("<hh:diagonal type=\"SOLID\" width=\"0.1 mm\" color=\"#000000\"/>");
        if let Some(fill) = style.fill {
            let _ = write!(
                out,
                "<hc:fillBrush><hc:winBrush faceColor=\"{}\" hatchColor=\"#FF000000\" alpha=\"0\"/></hc:fillBrush>",
                style::hex(fill)
            );
        }
        out.push_str("</hh:borderFill>");
    }
    out.push_str("</hh:borderFills>");

    let _ = write!(out, "<hh:charProperties itemCnt=\"{}\">", tables.chars.len());
    for (index, style) in tables.chars.iter().enumerate() {
        let font = if style.sans { 1 } else { 0 };
        let underline = if style.underline { "BOTTOM" } else { "NONE" };
        let strike = if style.strike { "SOLID" } else { "NONE" };
        let shade = match style.shade {
            Some(shade) => style::hex(shade),
            None => "none".to_string(),
        };
        let _ = write!(
            out,
            "<hh:charPr id=\"{index}\" height=\"{}\" textColor=\"{}\" shadeColor=\"{shade}\" useFontSpace=\"0\" useKerning=\"0\" symMark=\"NONE\" borderFillIDRef=\"1\" underline=\"{underline}\" strikeout=\"{strike}\">",
            (style.size * 100.0).round() as i64,
            style::hex(style.color)
        );
        let _ = write!(
            out,
            "<hh:fontRef hangul=\"{font}\" latin=\"{font}\" hanja=\"{font}\" japanese=\"{font}\" other=\"{font}\" symbol=\"{font}\" user=\"{font}\"/>"
        );
        let ratio = style.ratio.round() as i64;
        let _ = write!(out, "<hh:ratio hangul=\"{ratio}\" latin=\"{ratio}\" hanja=\"{ratio}\" japanese=\"{ratio}\" other=\"{ratio}\" symbol=\"{ratio}\" user=\"{ratio}\"/>");
        let spacing = style.spacing.round() as i64;
        let _ = write!(out, "<hh:spacing hangul=\"{spacing}\" latin=\"{spacing}\" hanja=\"{spacing}\" japanese=\"{spacing}\" other=\"{spacing}\" symbol=\"{spacing}\" user=\"{spacing}\"/>");
        out.push_str("<hh:relSz hangul=\"100\" latin=\"100\" hanja=\"100\" japanese=\"100\" other=\"100\" symbol=\"100\" user=\"100\"/>");
        out.push_str("<hh:offset hangul=\"0\" latin=\"0\" hanja=\"0\" japanese=\"0\" other=\"0\" symbol=\"0\" user=\"0\"/>");
        if style.bold {
            out.push_str("<hh:bold/>");
        }
        if style.italic {
            out.push_str("<hh:italic/>");
        }
        if style.underline {
            out.push_str("<hh:underline type=\"BOTTOM\" shape=\"SOLID\" color=\"#000000\"/>");
        }
        if style.strike {
            out.push_str("<hh:strikeout shape=\"SOLID\" color=\"#000000\"/>");
        }
        if style.superscript {
            out.push_str("<hh:supscript/>");
        }
        if style.subscript {
            out.push_str("<hh:subscript/>");
        }
        out.push_str("</hh:charPr>");
    }
    out.push_str("</hh:charProperties>");

    let _ = write!(out, "<hh:paraProperties itemCnt=\"{}\">", tables.paras.len());
    for (index, style) in tables.paras.iter().enumerate() {
        let _ = write!(
            out,
            "<hh:paraPr id=\"{index}\" tabPrIDRef=\"0\" condense=\"0\" fontLineHeight=\"0\" snapToGrid=\"1\" suppressLineNumbers=\"0\" checked=\"0\">"
        );
        let _ = write!(out, "<hh:align horizontal=\"{}\" vertical=\"BASELINE\"/>", style.align.to_hwpx());
        out.push_str("<hh:heading type=\"NONE\" idRef=\"0\" level=\"0\"/>");
        out.push_str("<hh:breakSetting breakLatinWord=\"KEEP_WORD\" breakNonLatinWord=\"KEEP_WORD\" widowOrphan=\"0\" keepWithNext=\"0\" keepLines=\"0\" pageBreakBefore=\"0\" lineWrap=\"BREAK\"/>");
        out.push_str("<hh:autoSpacing eAsianEng=\"0\" eAsianNum=\"0\"/>");
        let _ = write!(
            out,
            "<hh:margin><hc:intent value=\"{}\" unit=\"HWPUNIT\"/><hc:left value=\"{}\" unit=\"HWPUNIT\"/><hc:right value=\"{}\" unit=\"HWPUNIT\"/><hc:prev value=\"{}\" unit=\"HWPUNIT\"/><hc:next value=\"{}\" unit=\"HWPUNIT\"/></hh:margin>",
            style.indent.round() as i64,
            style.margin_left.round() as i64,
            style.margin_right.round() as i64,
            style.space_before.round() as i64,
            style.space_after.round() as i64
        );
        let _ = write!(
            out,
            "<hh:lineSpacing type=\"{}\" value=\"{}\" unit=\"HWPUNIT\"/>",
            if style.line_fixed { "FIXED" } else { "PERCENT" },
            style.line_spacing.round() as i64
        );
        out.push_str("<hh:border borderFillIDRef=\"1\" offsetLeft=\"0\" offsetRight=\"0\" offsetTop=\"0\" offsetBottom=\"0\" connect=\"0\" ignoreMargin=\"0\"/>");
        out.push_str("</hh:paraPr>");
    }
    out.push_str("</hh:paraProperties>");

    out.push_str("<hh:styles itemCnt=\"1\"><hh:style id=\"0\" type=\"PARA\" name=\"바탕글\" engName=\"Normal\" paraPrIDRef=\"0\" charPrIDRef=\"0\" nextStyleIDRef=\"0\" langID=\"1042\" lockForm=\"0\"/></hh:styles>");
    out.push_str("</hh:refList>");
    out.push_str("<hh:compatibleDocument targetProgram=\"HWP201X\"><hh:layoutCompatibility/></hh:compatibleDocument>");
    out.push_str("<hh:docOption><hh:linkinfo path=\"\" pageInherit=\"0\" footnoteInherit=\"0\"/></hh:docOption>");
    out.push_str("<hh:trackchageConfig flags=\"56\"/>");
    out.push_str("</hh:head>");
    out
}

struct Writer<'a> {
    tables: &'a Tables,
    out: String,
    next_id: u32,
    bin_ids: &'a [String],
}

impl<'a> Writer<'a> {
    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn open_p(&mut self, style: &ParaStyle) {
        self.open_p_page(style, false);
    }

    /// 문단을 엽니다 — 문서가 쪽 나누기를 걸어 둔 문단은 `pageBreak="1"` 로 적어 둡니다.
    fn open_p_page(&mut self, style: &ParaStyle, page_break: bool) {
        let para_id = self.tables.para_of(style);
        let id = self.id();
        let _ = write!(
            self.out,
            "<hp:p id=\"{id}\" paraPrIDRef=\"{para_id}\" styleIDRef=\"0\" pageBreak=\"{}\" columnBreak=\"0\" merged=\"0\">",
            if page_break { 1 } else { 0 }
        );
    }

    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            match block {
                Block::P(para) => {
                    self.open_p_page(&para.style, para.page_break);
                    if para.runs.is_empty() {
                        let char_id = self.tables.char_of(&CharStyle::plain(para.size()));
                        let _ = write!(self.out, "<hp:run charPrIDRef=\"{char_id}\"><hp:t/></hp:run>");
                    }
                    for run in &para.runs {
                        let char_id = self.tables.char_of(&run.style);
                        let _ = write!(self.out, "<hp:run charPrIDRef=\"{char_id}\">");
                        if run.style.page_num {
                            self.out.push_str("<hp:ctrl><hp:autoNum num=\"1\" numType=\"PAGE\" userChar=\"\" prefixChar=\"\" suffixChar=\"\" supscript=\"0\"/></hp:ctrl>");
                        } else {
                            write_text(&mut self.out, &run.text);
                        }
                        self.out.push_str("</hp:run>");
                    }
                    self.out.push_str("</hp:p>");
                }
                Block::Table(table) => {
                    self.open_p(&ParaStyle::default());
                    let char_id = 0;
                    let _ = write!(self.out, "<hp:run charPrIDRef=\"{char_id}\">");
                    self.table(table);
                    self.out.push_str("<hp:t/></hp:run></hp:p>");
                }
                Block::Image { index, width, height } => {
                    self.open_p(&ParaStyle::default());
                    let char_id = 0;
                    let _ = write!(self.out, "<hp:run charPrIDRef=\"{char_id}\">");
                    self.picture(*index, *width, *height);
                    self.out.push_str("<hp:t/></hp:run></hp:p>");
                }
                Block::Frame { blocks, .. } => {
                    // 글상자는 안의 문단을 그대로 흘려 넣습니다(내용을 잃지 않게).
                    self.blocks(blocks);
                }
            }
        }
    }

    fn picture(&mut self, index: usize, width: u32, height: u32) {
        let Some(bin_id) = self.bin_ids.get(index) else {
            return;
        };
        let id = self.id();
        let w = if width > 0 { width } else { 14400 };
        let h = if height > 0 { height } else { 14400 };
        let _ = write!(
            self.out,
            "<hp:pic id=\"{id}\" zOrder=\"1\" numberingType=\"PICTURE\" textWrap=\"TOP_AND_BOTTOM\" textFlow=\"BOTH_SIDES\" lock=\"0\" dropcapstyle=\"None\" href=\"\" groupLevel=\"0\" instid=\"{id}\" reverse=\"0\">"
        );
        self.out.push_str("<hp:offset x=\"0\" y=\"0\"/>");
        let _ = write!(self.out, "<hp:orgSz width=\"{w}\" height=\"{h}\"/><hp:curSz width=\"{w}\" height=\"{h}\"/>");
        self.out.push_str("<hp:flip horizontal=\"0\" vertical=\"0\"/>");
        let _ = write!(
            self.out,
            "<hp:rotationInfo angle=\"0\" centerX=\"{}\" centerY=\"{}\" rotateimage=\"1\"/>",
            w / 2,
            h / 2
        );
        self.out.push_str("<hp:renderingInfo><hc:transMatrix e1=\"1\" e2=\"0\" e3=\"0\" e4=\"0\" e5=\"1\" e6=\"0\"/><hc:scaMatrix e1=\"1\" e2=\"0\" e3=\"0\" e4=\"0\" e5=\"1\" e6=\"0\"/><hc:rotMatrix e1=\"1\" e2=\"0\" e3=\"0\" e4=\"0\" e5=\"1\" e6=\"0\"/></hp:renderingInfo>");
        let _ = write!(
            self.out,
            "<hc:img binaryItemIDRef=\"{bin_id}\" bright=\"0\" contrast=\"0\" effect=\"REAL_PIC\" alpha=\"0\"/>"
        );
        let _ = write!(
            self.out,
            "<hp:imgRect><hc:pt0 x=\"0\" y=\"0\"/><hc:pt1 x=\"{w}\" y=\"0\"/><hc:pt2 x=\"{w}\" y=\"{h}\"/><hc:pt3 x=\"0\" y=\"{h}\"/></hp:imgRect>"
        );
        let _ = write!(
            self.out,
            "<hp:imgClip left=\"0\" right=\"{w}\" top=\"0\" bottom=\"{h}\"/><hp:inMargin left=\"0\" right=\"0\" top=\"0\" bottom=\"0\"/><hp:imgDim dimwidth=\"{w}\" dimheight=\"{h}\"/><hp:effects/>"
        );
        let _ = write!(
            self.out,
            "<hp:sz width=\"{w}\" widthRelTo=\"ABSOLUTE\" height=\"{h}\" heightRelTo=\"ABSOLUTE\" protect=\"0\"/>"
        );
        self.out.push_str("<hp:pos treatAsChar=\"1\" affectLSpacing=\"0\" flowWithText=\"1\" allowOverlap=\"0\" holdAnchorAndSO=\"0\" vertRelTo=\"PARA\" horzRelTo=\"COLUMN\" vertAlign=\"TOP\" horzAlign=\"LEFT\" vertOffset=\"0\" horzOffset=\"0\"/>");
        self.out.push_str("<hp:outMargin left=\"0\" right=\"0\" top=\"0\" bottom=\"0\"/>");
        self.out.push_str("</hp:pic>");
    }

    fn table(&mut self, table: &crate::Table) {
        let id = self.id();
        let rows = table.rows.max(1);
        let cols = table.cols.max(1);
        let mut widths: Vec<u32> = table.col_widths.clone();
        widths.resize(cols as usize, 0);
        if widths.iter().all(|w| *w == 0) {
            for (index, w) in widths.iter_mut().enumerate() {
                if let Some(cell) = table.cells.iter().find(|c| c.col as usize == index) {
                    *w = cell.width / cell.col_span.max(1) as u32;
                }
            }
        }
        for w in widths.iter_mut() {
            if *w == 0 {
                *w = 4000;
            }
        }
        let total: u32 = widths.iter().sum();
        let mut heights = vec![0u32; rows as usize];
        for cell in &table.cells {
            let h = if cell.height > 0 { cell.height } else { 1200 };
            let span = cell.row_span.max(1) as usize;
            let share = h / span.max(1) as u32;
            for row in cell.row as usize..(cell.row as usize + span).min(rows as usize) {
                heights[row] = heights[row].max(share);
            }
        }
        for h in heights.iter_mut() {
            if *h == 0 {
                *h = 1200;
            }
        }
        let total_height: u32 = heights.iter().sum();
        let table_fill = table.cells.first().map(|c| self.tables.fill_of(&c.style)).unwrap_or(1);
        let _ = write!(
            self.out,
            "<hp:tbl id=\"{id}\" zOrder=\"0\" numberingType=\"TABLE\" textWrap=\"TOP_AND_BOTTOM\" textFlow=\"BOTH_SIDES\" lock=\"0\" dropcapstyle=\"None\" pageBreak=\"CELL\" repeatHeader=\"0\" rowCnt=\"{rows}\" colCnt=\"{cols}\" cellSpacing=\"{}\" borderFillIDRef=\"{table_fill}\" noAdjust=\"0\">",
            table.cell_spacing.round() as i64
        );
        let _ = write!(
            self.out,
            "<hp:sz width=\"{total}\" widthRelTo=\"ABSOLUTE\" height=\"{total_height}\" heightRelTo=\"ABSOLUTE\" protect=\"0\"/>"
        );
        self.out.push_str("<hp:pos treatAsChar=\"1\" affectLSpacing=\"0\" flowWithText=\"1\" allowOverlap=\"0\" holdAnchorAndSO=\"0\" vertRelTo=\"PARA\" horzRelTo=\"PARA\" vertAlign=\"TOP\" horzAlign=\"LEFT\" vertOffset=\"0\" horzOffset=\"0\"/>");
        self.out.push_str("<hp:outMargin left=\"0\" right=\"0\" top=\"0\" bottom=\"0\"/>");
        let pad = table.cells.first().map(|c| c.style.padding).unwrap_or([141.0, 141.0, 0.0, 0.0]);
        let _ = write!(
            self.out,
            "<hp:inMargin left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\"/>",
            pad[0].round() as i64,
            pad[1].round() as i64,
            pad[2].round() as i64,
            pad[3].round() as i64
        );

        // 빈 칸이 있는 행은 자리만 채우는 칸을 하나 만듭니다.
        let mut dummy = crate::Cell::new(0, 0, 1, 1, 0);
        dummy.style = CellStyle::boxed(0.12);
        for row in 0..rows {
            self.out.push_str("<hp:tr>");
            let mut cells: Vec<&crate::Cell> = table.cells.iter().filter(|c| c.row == row).collect();
            cells.sort_by_key(|c| c.col);
            if cells.is_empty() {
                dummy.row = row;
                self.cell(&dummy, &widths, &heights);
            } else {
                for cell in cells {
                    self.cell(cell, &widths, &heights);
                }
            }
            self.out.push_str("</hp:tr>");
        }
        self.out.push_str("</hp:tbl>");
    }

    fn cell(&mut self, cell: &crate::Cell, widths: &[u32], heights: &[u32]) {
        let fill_id = self.tables.fill_of(&cell.style);
        let span = cell.col_span.max(1) as usize;
        let mut width = 0u32;
        for offset in 0..span {
            let col = cell.col as usize + offset;
            width += widths.get(col).copied().unwrap_or(4000);
        }
        if width == 0 {
            width = cell.width.max(4000);
        }
        let row_span = cell.row_span.max(1) as usize;
        let mut height = 0u32;
        for offset in 0..row_span {
            let row = cell.row as usize + offset;
            height += heights.get(row).copied().unwrap_or(1200);
        }
        if height == 0 {
            height = cell.height.max(1200);
        }
        let _ = write!(
            self.out,
            "<hp:tc name=\"\" header=\"{}\" hasMargin=\"0\" protect=\"0\" editable=\"0\" dirty=\"0\" borderFillIDRef=\"{fill_id}\">",
            if cell.header { 1 } else { 0 }
        );
        let _ = write!(
            self.out,
            "<hp:subList id=\"\" textDirection=\"HORIZONTAL\" lineWrap=\"BREAK\" vertAlign=\"{}\" linkListIDRef=\"0\" linkListNextIDRef=\"0\" textWidth=\"0\" textHeight=\"0\" hasTextRef=\"0\" hasNumRef=\"0\">",
            cell.style.valign.to_hwpx()
        );
        if cell.blocks.is_empty() {
            self.open_p(&ParaStyle::default());
            self.out.push_str("<hp:run charPrIDRef=\"0\"><hp:t/></hp:run></hp:p>");
        } else {
            self.blocks(&cell.blocks);
        }
        self.out.push_str("</hp:subList>");
        let _ = write!(self.out, "<hp:cellAddr colAddr=\"{}\" rowAddr=\"{}\"/>", cell.col, cell.row);
        let _ = write!(
            self.out,
            "<hp:cellSpan colSpan=\"{}\" rowSpan=\"{}\"/>",
            cell.col_span.max(1),
            cell.row_span.max(1)
        );
        let _ = write!(self.out, "<hp:cellSz width=\"{width}\" height=\"{height}\"/>");
        let _ = write!(
            self.out,
            "<hp:cellMargin left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\"/>",
            cell.style.padding[0].round() as i64,
            cell.style.padding[1].round() as i64,
            cell.style.padding[2].round() as i64,
            cell.style.padding[3].round() as i64
        );
        self.out.push_str("</hp:tc>");
    }
}

fn build_section(doc: &Doc, tables: &Tables, bin_ids: &[String]) -> String {
    let mut writer = Writer { tables, out: String::with_capacity(8192), next_id: 0, bin_ids };
    writer.out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?>");
    writer.out.push_str("<hs:sec");
    writer.out.push_str(NAMESPACES);
    writer.out.push('>');

    // 첫 문단에 구역 정의(용지·머리말·꼬리말)를 담습니다.
    // 문서가 문단으로 시작하면 그 문단에 실어 보내고, 표·그림으로 시작하면 빈 문단을 하나 둡니다.
    let first_is_para = matches!(doc.blocks.first(), Some(Block::P(_)));
    let first_style = match doc.blocks.first() {
        Some(Block::P(para)) => para.style.clone(),
        _ => ParaStyle::default(),
    };
    writer.open_p(&first_style);
    let char_id = 0;
    let _ = write!(writer.out, "<hp:run charPrIDRef=\"{char_id}\">");
    write_section_pr(&mut writer.out, doc);
    if !doc.header.is_empty() {
        writer.out.push_str("<hp:ctrl><hp:header id=\"0\" applyPageType=\"BOTH\">");
        writer.out.push_str("<hp:subList id=\"\" textDirection=\"HORIZONTAL\" lineWrap=\"BREAK\" vertAlign=\"TOP\" linkListIDRef=\"0\" linkListNextIDRef=\"0\" textWidth=\"0\" textHeight=\"0\" hasTextRef=\"0\" hasNumRef=\"0\">");
        writer.blocks(&doc.header);
        writer.out.push_str("</hp:subList></hp:header></hp:ctrl>");
    }
    if !doc.footer.is_empty() {
        writer.out.push_str("<hp:ctrl><hp:footer id=\"1\" applyPageType=\"BOTH\">");
        writer.out.push_str("<hp:subList id=\"\" textDirection=\"HORIZONTAL\" lineWrap=\"BREAK\" vertAlign=\"TOP\" linkListIDRef=\"0\" linkListNextIDRef=\"0\" textWidth=\"0\" textHeight=\"0\" hasTextRef=\"0\" hasNumRef=\"0\">");
        writer.blocks(&doc.footer);
        writer.out.push_str("</hp:subList></hp:footer></hp:ctrl>");
    }
    writer.out.push_str("</hp:run>");
    // 첫 문단의 글자
    if let Some(Block::P(para)) = doc.blocks.first() {
        for run in &para.runs {
            if run.text.is_empty() {
                continue;
            }
            let id = tables.char_of(&run.style);
            let _ = write!(writer.out, "<hp:run charPrIDRef=\"{id}\">");
            write_text(&mut writer.out, &run.text);
            writer.out.push_str("</hp:run>");
        }
    } else {
        // 표·그림으로 시작하는 문서 — 구역 정의 문단은 글자 없이 둡니다.
        writer.out.push_str("<hp:t/>");
    }
    writer.out.push_str("</hp:p>");

    let skip = if first_is_para { 1 } else { 0 };
    for block in doc.blocks.iter().skip(skip) {
        writer.blocks(std::slice::from_ref(block));
    }
    writer.out.push_str("</hs:sec>");
    writer.out
}

fn write_section_pr(out: &mut String, doc: &Doc) {
    let page = &doc.page;
    out.push_str("<hp:secPr id=\"\" textDirection=\"HORIZONTAL\" spaceColumns=\"1134\" tabStop=\"8000\" outlineShapeIDRef=\"1\" memoShapeIDRef=\"0\" textVerticalWidthHead=\"0\" masterPageCnt=\"0\">");
    out.push_str("<hp:grid lineGrid=\"0\" charGrid=\"0\" wonggojiFormat=\"0\"/>");
    out.push_str("<hp:startNum pageStartsOn=\"BOTH\" page=\"0\" pic=\"0\" tbl=\"0\" equation=\"0\"/>");
    out.push_str("<hp:visibility hideFirstHeader=\"0\" hideFirstFooter=\"0\" hideFirstMasterPage=\"0\" border=\"SHOW_ALL\" fill=\"SHOW_ALL\" hideFirstPageNum=\"0\" hideFirstEmptyLine=\"0\" showLineNumber=\"0\"/>");
    out.push_str("<hp:lineNumberShape restartType=\"0\" countBy=\"0\" distance=\"0\" startNumber=\"0\"/>");
    let _ = write!(
        out,
        "<hp:pagePr landscape=\"{}\" width=\"{}\" height=\"{}\" gutterType=\"LEFT_ONLY\">",
        if page.landscape { "LANDSCAPE" } else { "PORTRAIT" },
        page.width,
        page.height
    );
    let _ = write!(
        out,
        "<hp:margin header=\"{}\" footer=\"{}\" gutter=\"{}\" left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\"/>",
        page.header, page.footer, page.gutter, page.left, page.right, page.top, page.bottom
    );
    out.push_str("</hp:pagePr>");
    out.push_str("<hp:footNotePr><hp:autoNumFormat type=\"DIGIT\" userChar=\"\" prefixChar=\"\" suffixChar=\")\" supscript=\"0\"/><hp:noteLine length=\"-1\" type=\"SOLID\" width=\"0.12 mm\" color=\"#000000\"/><hp:noteSpacing betweenNotes=\"283\" belowLine=\"567\" aboveLine=\"850\"/><hp:numbering type=\"CONTINUOUS\" newNum=\"1\"/><hp:placement place=\"EACH_COLUMN\" beneathText=\"0\"/></hp:footNotePr>");
    out.push_str("<hp:endNotePr><hp:autoNumFormat type=\"DIGIT\" userChar=\"\" prefixChar=\"\" suffixChar=\")\" supscript=\"0\"/><hp:noteLine length=\"14692344\" type=\"SOLID\" width=\"0.12 mm\" color=\"#000000\"/><hp:noteSpacing betweenNotes=\"0\" belowLine=\"567\" aboveLine=\"850\"/><hp:numbering type=\"CONTINUOUS\" newNum=\"1\"/><hp:placement place=\"END_OF_DOCUMENT\" beneathText=\"0\"/></hp:endNotePr>");
    for kind in ["BOTH", "EVEN", "ODD"] {
        let _ = write!(
            out,
            "<hp:pageBorderFill type=\"{kind}\" borderFillIDRef=\"1\" textBorder=\"PAPER\" headerInside=\"0\" footerInside=\"0\" fillArea=\"PAPER\"><hp:offset left=\"1417\" right=\"1417\" top=\"1417\" bottom=\"1417\"/></hp:pageBorderFill>"
        );
    }
    out.push_str("</hp:secPr>");
}

fn write_text(out: &mut String, text: &str) {
    let mut buffer = String::new();
    for ch in text.chars() {
        match ch {
            '\n' => {
                flush_text(out, &mut buffer);
                out.push_str("<hp:lineBreak/>");
            }
            '\t' => buffer.push_str("    "),
            c => buffer.push(c),
        }
    }
    flush_text(out, &mut buffer);
}

fn flush_text(out: &mut String, buffer: &mut String) {
    if buffer.is_empty() {
        return;
    }
    out.push_str("<hp:t>");
    crate::escape_xml(out, buffer);
    out.push_str("</hp:t>");
    buffer.clear();
}

fn build_content(doc: &Doc, bin_ids: &[String]) -> String {
    let mut out = String::with_capacity(1024);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?>");
    out.push_str("<opf:package");
    out.push_str(NAMESPACES);
    out.push_str(" version=\"\" unique-identifier=\"\" id=\"\">");
    out.push_str("<opf:metadata><opf:title>");
    match &doc.title {
        Some(title) => crate::escape_xml(&mut out, title),
        None => out.push_str("무제 문서"),
    }
    out.push_str("</opf:title><opf:language>ko</opf:language></opf:metadata>");
    out.push_str("<opf:manifest>");
    out.push_str("<opf:item id=\"header\" href=\"Contents/header.xml\" media-type=\"application/xml\"/>");
    for (index, name) in bin_ids.iter().enumerate() {
        let kind = doc.images.get(index).map(|i| i.kind).unwrap_or(ImageKind::Png);
        let (ext, mime) = if kind == ImageKind::Rgba {
            ("bmp", "image/bmp")
        } else {
            (kind.extension(), kind.mime())
        };
        let _ = write!(
            out,
            "<opf:item id=\"{name}\" href=\"BinData/{name}.{ext}\" media-type=\"{mime}\" isEmbeded=\"1\"/>"
        );
    }
    out.push_str("<opf:item id=\"section0\" href=\"Contents/section0.xml\" media-type=\"application/xml\"/>");
    out.push_str("<opf:item id=\"settings\" href=\"settings.xml\" media-type=\"application/xml\"/>");
    out.push_str("</opf:manifest><opf:spine>");
    out.push_str("<opf:itemref idref=\"header\" linear=\"yes\"/><opf:itemref idref=\"section0\" linear=\"yes\"/>");
    out.push_str("</opf:spine></opf:package>");
    out
}

/// 새 빈 문서를 `.hwpx` 로.
pub fn write_empty() -> Result<Vec<u8>> {
    write(&Doc::new_empty(), None)
}

/// 정렬 이름을 확인합니다(잘못된 값은 오류).
pub fn check_align(value: &str) -> Result<Align> {
    match value {
        "left" | "center" | "right" | "justify" => Ok(Align::parse(value)),
        other => err(format!("정렬 값이 이상해요: {other}")),
    }
}
