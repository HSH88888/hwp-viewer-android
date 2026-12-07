//! ZIP 읽기 — `.hwpx` 의 그릇. 중앙 디렉토리를 읽어 이름별 바이트를 꺼냅니다.
//!
//! 압축 방식은 `저장(0)` 과 `deflate(8)` 만 씁니다. HWPX 는 이 둘 밖에 쓰지 않습니다.

use crate::{err, Result};
use flate2::read::DeflateDecoder;
use std::collections::HashMap;
use std::io::Read;

pub struct Zip {
    entries: HashMap<String, Vec<u8>>,
    order: Vec<String>,
}

impl Zip {
    pub fn open(data: &[u8]) -> Result<Zip> {
        if data.len() < 22 {
            return err("HWPX(ZIP) 파일이 너무 짧아요.");
        }
        // EOCD 서명(PK\x05\x06)을 파일 끝에서부터 찾습니다(주석 최대 64KB).
        let tail_start = data.len().saturating_sub(66_000);
        let mut eocd = None;
        let mut i = data.len() - 22;
        loop {
            if data[i] == 0x50 && data[i + 1] == 0x4B && data[i + 2] == 0x05 && data[i + 3] == 0x06 {
                eocd = Some(i);
                break;
            }
            if i == tail_start || i == 0 {
                break;
            }
            i -= 1;
        }
        let eocd = match eocd {
            Some(v) => v,
            None => return err("HWPX(ZIP) 목차를 찾지 못했어요(손상된 파일 같아요)."),
        };

        let count = u16::from_le_bytes([data[eocd + 10], data[eocd + 11]]) as usize;
        let dir_offset = u32::from_le_bytes([
            data[eocd + 16],
            data[eocd + 17],
            data[eocd + 18],
            data[eocd + 19],
        ]) as usize;

        let mut entries = HashMap::new();
        let mut order = Vec::new();
        let mut p = dir_offset;
        for _ in 0..count {
            if p + 46 > data.len() {
                break;
            }
            if !(data[p] == 0x50 && data[p + 1] == 0x4B && data[p + 2] == 0x01 && data[p + 3] == 0x02) {
                break;
            }
            let method = u16::from_le_bytes([data[p + 10], data[p + 11]]);
            let compressed = u32::from_le_bytes([data[p + 20], data[p + 21], data[p + 22], data[p + 23]])
                as usize;
            let name_len = u16::from_le_bytes([data[p + 28], data[p + 29]]) as usize;
            let extra_len = u16::from_le_bytes([data[p + 30], data[p + 31]]) as usize;
            let comment_len = u16::from_le_bytes([data[p + 32], data[p + 33]]) as usize;
            let local = u32::from_le_bytes([data[p + 42], data[p + 43], data[p + 44], data[p + 45]])
                as usize;
            let name_bytes = data.get(p + 46..p + 46 + name_len).unwrap_or(&[]);
            let name = String::from_utf8_lossy(name_bytes).to_string();
            p += 46 + name_len + extra_len + comment_len;

            let body = match read_local(data, local, compressed, method) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if !entries.contains_key(&name) {
                order.push(name.clone());
            }
            entries.insert(name, body);
        }
        if entries.is_empty() {
            return err("HWPX(ZIP) 안이 비어 있어요(손상된 파일 같아요).");
        }
        Ok(Zip { entries, order })
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.entries.get(name).map(|v| v.as_slice())
    }

    pub fn get_string(&self, name: &str) -> Option<String> {
        self.get(name).map(|bytes| String::from_utf8_lossy(bytes).to_string())
    }

    pub fn names(&self) -> &[String] {
        &self.order
    }

    /// `Contents/section0.xml` 처럼 앞부분이 같은 이름들.
    pub fn starting_with(&self, prefix: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .order
            .iter()
            .filter(|n| n.starts_with(prefix))
            .cloned()
            .collect();
        out.sort();
        out
    }
}

fn read_local(data: &[u8], local: usize, compressed: usize, method: u16) -> Result<Vec<u8>> {
    if local + 30 > data.len() {
        return err("ZIP 지역 헤더가 파일 끝을 넘어갑니다.");
    }
    if !(data[local] == 0x50 && data[local + 1] == 0x4B && data[local + 2] == 0x03 && data[local + 3] == 0x04)
    {
        return err("ZIP 지역 헤더 서명이 달라요.");
    }
    let name_len = u16::from_le_bytes([data[local + 26], data[local + 27]]) as usize;
    let extra_len = u16::from_le_bytes([data[local + 28], data[local + 29]]) as usize;
    let start = local + 30 + name_len + extra_len;
    let end = start.saturating_add(compressed);
    if end > data.len() {
        return err("ZIP 항목이 파일 끝을 넘어갑니다(잘린 파일 같아요).");
    }
    let raw = &data[start..end];
    match method {
        0 => Ok(raw.to_vec()),
        8 => {
            let mut out = Vec::new();
            let mut decoder = DeflateDecoder::new(raw);
            decoder
                .read_to_end(&mut out)
                .map_err(|e| crate::Error::new(format!("ZIP 압축을 풀지 못했어요: {e}")))?;
            Ok(out)
        }
        other => err(format!("HWPX 안에 지원하지 않는 압축 방식({other})이 있어요.")),
    }
}
