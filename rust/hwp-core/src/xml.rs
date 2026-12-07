//! 아주 작은 XML 파서 — HWPX 의 `Contents/*.xml` 을 읽는 만큼만.
//!
//! 트리를 배열 하나(`Vec<Node>`)에 담고 자식은 인덱스로 가리킵니다.
//! 네임스페이스 접두사는 떼고 비교합니다(`hp:t` → `t`).

use crate::{err, Result};

#[derive(Debug, Default)]
pub struct Node {
    /// 접두사를 뗀 이름 (`sec`, `p`, `run`, `t`, `tbl`, `tc`, `img` ...).
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<usize>,
    /// 바로 아래 글자(자식 요소 사이사이의 텍스트를 이어 붙인 것).
    pub text: String,
}

impl Node {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn attr_or(&self, key: &str, fallback: &str) -> String {
        self.attr(key).unwrap_or(fallback).to_string()
    }

    pub fn attr_u32(&self, key: &str) -> Option<u32> {
        self.attr(key).and_then(|v| v.trim().parse::<u32>().ok())
    }

    pub fn attr_i32(&self, key: &str) -> Option<i32> {
        self.attr(key).and_then(|v| v.trim().parse::<i32>().ok())
    }
}

pub struct Tree {
    pub nodes: Vec<Node>,
    pub root: usize,
}

impl Tree {
    pub fn node(&self, index: usize) -> &Node {
        &self.nodes[index]
    }
}

struct Builder {
    nodes: Vec<Node>,
    stack: Vec<usize>,
}

pub fn parse(source: &str) -> Result<Tree> {
    let bytes = source.as_bytes();
    let mut builder = Builder { nodes: vec![Node::default()], stack: vec![0] };
    let mut i = 0usize;
    let mut guard = 0usize;

    while i < bytes.len() {
        guard += 1;
        if guard > 20_000_000 {
            return err("XML 이 너무 커요.");
        }
        let byte = bytes[i];
        if byte != b'<' {
            // 텍스트
            let start = i;
            while i < bytes.len() && bytes[i] != b'<' {
                i += 1;
            }
            if let Some(&current) = builder.stack.last() {
                let raw = &source[start..i];
                let decoded = decode_entities(raw);
                if !decoded.is_empty() {
                    builder.nodes[current].text.push_str(&decoded);
                }
            }
            continue;
        }

        if source[i..].starts_with("<!--") {
            match source[i..].find("-->") {
                Some(end) => i += end + 3,
                None => break,
            }
            continue;
        }
        if source[i..].starts_with("<![CDATA[") {
            match source[i..].find("]]>") {
                Some(end) => {
                    let text = &source[i + 9..i + end];
                    if let Some(&current) = builder.stack.last() {
                        builder.nodes[current].text.push_str(text);
                    }
                    i += end + 3;
                }
                None => break,
            }
            continue;
        }
        if source[i..].starts_with("<?") {
            match source[i..].find("?>") {
                Some(end) => i += end + 2,
                None => break,
            }
            continue;
        }
        if source[i..].starts_with("<!") {
            match source[i..].find('>') {
                Some(end) => i += end + 1,
                None => break,
            }
            continue;
        }
        if source[i..].starts_with("</") {
            match source[i..].find('>') {
                Some(end) => {
                    if builder.stack.len() > 1 {
                        builder.stack.pop();
                    }
                    i += end + 1;
                }
                None => break,
            }
            continue;
        }

        // 시작 태그
        let mut j = i + 1;
        while j < bytes.len() && !is_name_end(bytes[j]) {
            j += 1;
        }
        let raw_name = source[i + 1..j].trim().to_string();
        if raw_name.is_empty() {
            i += 1;
            continue;
        }
        let mut node = Node {
            name: local_name(&raw_name).to_string(),
            ..Default::default()
        };

        // 속성
        let mut self_closing = false;
        loop {
            while j < bytes.len() && (bytes[j] as char).is_whitespace() {
                j += 1;
            }
            if j >= bytes.len() {
                break;
            }
            if bytes[j] == b'>' {
                j += 1;
                break;
            }
            if bytes[j] == b'/' {
                self_closing = true;
                j += 1;
                continue;
            }
            let key_start = j;
            while j < bytes.len() && bytes[j] != b'=' && bytes[j] != b'>' && bytes[j] != b'/' {
                j += 1;
            }
            let key = source[key_start..j].trim().to_string();
            while j < bytes.len() && bytes[j] != b'=' && bytes[j] != b'>' {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && (bytes[j] as char).is_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    j += 1;
                    let value_start = j;
                    while j < bytes.len() && bytes[j] != quote {
                        j += 1;
                    }
                    let value = decode_entities(&source[value_start..j]);
                    j += 1;
                    if !key.is_empty() {
                        node.attrs.push((key, value));
                    }
                }
            }
        }
        i = j;

        let parent = *builder.stack.last().unwrap_or(&0);
        let index = builder.nodes.len();
        builder.nodes.push(node);
        builder.nodes[parent].children.push(index);
        if !self_closing {
            builder.stack.push(index);
        }
    }

    // 문서 최상위 요소를 찾습니다(보통 `<hs:sec ...>`).
    let root = builder.nodes[0]
        .children
        .first()
        .copied()
        .unwrap_or(0);
    Ok(Tree { nodes: builder.nodes, root })
}

fn is_name_end(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/')
}

fn local_name(name: &str) -> &str {
    match name.rfind(':') {
        Some(pos) => &name[pos + 1..],
        None => name,
    }
}

pub fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let window = match rest.char_indices().nth(12) {
            Some((end, _)) => &rest[..end],
            None => rest,
        };
        let end = match window.find(';') {
            Some(end) => end,
            None => {
                out.push_str(rest);
                return out;
            }
        };
        let entity = &rest[1..end];
        let ch = match entity {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{00A0}'),
            _ => {
                if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                } else if let Some(dec) = entity.strip_prefix('#') {
                    dec.parse::<u32>().ok().and_then(char::from_u32)
                } else {
                    None
                }
            }
        };
        match ch {
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}
