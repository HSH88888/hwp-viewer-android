//! OLE2 복합문서(Compound File Binary) 읽기 — `.hwp` 의 그릇.
//!
//! 섹터 크기(512/4096), FAT · MiniFAT · DIFAT, 디렉토리 나무를 직접 따라가며
//! `BodyText/Section0` 같은 스트림을 꺼냅니다.

use crate::{err, Error, Result};

const SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const NOSTREAM: u32 = 0xFFFF_FFFF;
const MAXREGSECT: u32 = 0xFFFF_FFFA;

pub struct CompoundFile<'a> {
    data: &'a [u8],
    sector_size: usize,
    mini_size: usize,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    mini_stream: Vec<u8>,
    entries: Vec<Entry>,
}

#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub kind: u8,
    pub start: u32,
    pub size: u64,
    pub left: u32,
    pub right: u32,
    pub child: u32,
}

fn u16_at(data: &[u8], offset: usize) -> u16 {
    if offset + 2 > data.len() {
        return 0;
    }
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn u32_at(data: &[u8], offset: usize) -> u32 {
    if offset + 4 > data.len() {
        return 0;
    }
    u32::from_le_bytes([data[offset], data[offset + 1], data[offset + 2], data[offset + 3]])
}

impl<'a> CompoundFile<'a> {
    pub fn open(data: &'a [u8]) -> Result<CompoundFile<'a>> {
        if data.len() < 512 || data[..8] != SIGNATURE {
            return err("한글 문서의 OLE2 머리를 찾지 못했어요.");
        }
        let shift = u16_at(data, 30) as usize;
        let mini_shift = u16_at(data, 32) as usize;
        if !(7..=14).contains(&shift) || !(4..=shift).contains(&mini_shift) {
            return err("OLE2 섹터 크기를 읽지 못했어요(손상된 파일 같아요).");
        }
        let sector_size = 1usize << shift;
        let mini_size = 1usize << mini_shift;
        let num_fat = u32_at(data, 44) as usize;
        let dir_start = u32_at(data, 48);
        let mini_cutoff = u32_at(data, 56) as u64;
        let minifat_start = u32_at(data, 60);
        let num_minifat = u32_at(data, 64) as usize;
        let difat_start = u32_at(data, 68);
        let num_difat = u32_at(data, 72) as usize;

        let mut file = CompoundFile {
            data,
            sector_size,
            mini_size,
            fat: Vec::new(),
            mini_fat: Vec::new(),
            mini_stream: Vec::new(),
            entries: Vec::new(),
        };

        // DIFAT — FAT 섹터 번호 목록. 헤더에 109개, 넘치면 DIFAT 섹터를 따라갑니다.
        let mut difat: Vec<u32> = (0..109).map(|i| u32_at(data, 76 + i * 4)).collect();
        let mut sector = difat_start;
        let mut guard = 0;
        while sector < MAXREGSECT && guard < num_difat.min(1_000_000) {
            let raw = file.sector(sector)?;
            let count = sector_size / 4 - 1;
            for i in 0..count {
                difat.push(u32_at(raw, i * 4));
            }
            sector = u32_at(raw, count * 4);
            guard += 1;
        }

        let mut fat = Vec::with_capacity(num_fat * (sector_size / 4));
        for i in 0..num_fat {
            let index = match difat.get(i) {
                Some(v) => *v,
                None => break,
            };
            if index >= MAXREGSECT {
                continue;
            }
            let raw = file.sector(index)?;
            for j in 0..sector_size / 4 {
                fat.push(u32_at(raw, j * 4));
            }
        }
        if fat.is_empty() {
            return err("OLE2 FAT 가 비어 있어요(손상된 파일 같아요).");
        }
        file.fat = fat;

        // 디렉토리
        let dir_bytes = file.read_chain(dir_start, usize::MAX, false)?;
        let mut entries = Vec::new();
        let mut offset = 0;
        while offset + 128 <= dir_bytes.len() {
            let raw = &dir_bytes[offset..offset + 128];
            let name_len = u16::from_le_bytes([raw[64], raw[65]]) as usize;
            let name_len = name_len.clamp(0, 64);
            let name = decode_utf16(&raw[..name_len]);
            entries.push(Entry {
                name,
                kind: raw[66],
                left: u32_at(raw, 68),
                right: u32_at(raw, 72),
                child: u32_at(raw, 76),
                start: u32_at(raw, 116),
                size: u32::from_le_bytes([raw[120], raw[121], raw[122], raw[123]]) as u64,
            });
            offset += 128;
        }
        if entries.is_empty() {
            return err("OLE2 디렉토리가 비어 있어요(손상된 파일 같아요).");
        }
        file.entries = entries;

        // 루트 엔트리의 스트림이 MiniFAT 이 가리키는 작은 스트림들의 저장소입니다.
        let root = file.entries[0].clone();
        let mini_stream = if root.size > 0 {
            file.read_chain(root.start, root.size as usize, false)?
        } else {
            Vec::new()
        };
        file.mini_stream = mini_stream;

        if num_minifat > 0 {
            let raw = file.read_chain(minifat_start, num_minifat * sector_size, false)?;
            let mut mini_fat = Vec::with_capacity(raw.len() / 4);
            let mut i = 0;
            while i + 4 <= raw.len() {
                mini_fat.push(u32_at(&raw, i));
                i += 4;
            }
            file.mini_fat = mini_fat;
        }
        let _ = mini_cutoff;
        Ok(file)
    }

    fn sector(&self, index: u32) -> Result<&[u8]> {
        let size = self.sector_size;
        let start = if size == 512 {
            (index as usize + 1) * 512
        } else {
            (index as usize + 1) * size
        };
        let end = start.saturating_add(size);
        if end > self.data.len() {
            return err("OLE2 섹터가 파일 끝을 넘어갑니다(잘린 파일 같아요).");
        }
        Ok(&self.data[start..end])
    }

    fn mini_sector(&self, index: u32) -> Result<&[u8]> {
        let size = self.mini_size;
        let start = index as usize * size;
        let end = start.saturating_add(size);
        if end > self.mini_stream.len() {
            return err("OLE2 작은 섹터가 범위를 벗어났어요(손상된 파일 같아요).");
        }
        Ok(&self.mini_stream[start..end])
    }

    fn read_chain(&self, start: u32, limit: usize, mini: bool) -> Result<Vec<u8>> {
        let table = if mini { &self.mini_fat } else { &self.fat };
        let chunk = if mini { self.mini_size } else { self.sector_size };
        let mut out: Vec<u8> = Vec::new();
        let mut sector = start;
        let mut guard = 0usize;
        let max_sectors = table.len().max(1) + 16;
        while sector < MAXREGSECT {
            if guard > max_sectors {
                return err("OLE2 섹터 사슬이 끊기지 않아요(손상된 파일 같아요).");
            }
            let raw = if mini {
                self.mini_sector(sector)?
            } else {
                self.sector(sector)?
            };
            let want = limit.saturating_sub(out.len()).min(chunk);
            out.extend_from_slice(&raw[..want]);
            if out.len() >= limit {
                break;
            }
            sector = match table.get(sector as usize) {
                Some(next) => *next,
                None => break,
            };
            guard += 1;
        }
        Ok(out)
    }

    /// `BodyText/Section0` 처럼 경로로 스트림을 꺼냅니다.
    pub fn stream(&self, path: &str) -> Option<Vec<u8>> {
        let mut parts = path.split('/').peekable();
        let mut current = {
            let root = self.entries.first()?;
            root.child
        };
        let mut node_name = String::new();
        loop {
            let wanted = parts.next()?;
            let found = self.find_sibling(current, wanted)?;
            let _ = &node_name;
            node_name = found.name.clone();
            if parts.peek().is_none() {
                return self.read_entry(&found).ok();
            }
            current = found.child;
        }
    }

    /// 디렉토리 나무에서 같은 이름의 형제를 찾습니다.
    fn find_sibling(&self, start: u32, wanted: &str) -> Option<Entry> {
        let mut stack = vec![start];
        let mut guard = 0usize;
        while let Some(index) = stack.pop() {
            if index == NOSTREAM || index as usize >= self.entries.len() {
                continue;
            }
            guard += 1;
            if guard > 4096 {
                return None;
            }
            let entry = &self.entries[index as usize];
            if entry.name.eq_ignore_ascii_case(wanted) {
                return Some(entry.clone());
            }
            stack.push(entry.left);
            stack.push(entry.right);
        }
        None
    }

    fn read_entry(&self, entry: &Entry) -> Result<Vec<u8>> {
        let size = entry.size as usize;
        if size == 0 {
            return Ok(Vec::new());
        }
        // 4096 바이트 미만은 MiniFAT 구역에 들어 있습니다.
        if size < 4096 {
            let data = self.read_chain(entry.start, size, true)?;
            if data.len() >= size {
                return Ok(data);
            }
        }
        self.read_chain(entry.start, size, false)
    }

    /// 바로 아래 자식 이름들(디버깅·시험용).
    pub fn children_of(&self, path: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let mut node = self.entries.first().map(|e| e.child).unwrap_or(NOSTREAM);
        for part in parts.drain(..) {
            match self.find_sibling(node, part) {
                Some(entry) => node = entry.child,
                None => return out,
            }
        }
        let mut stack = vec![node];
        while let Some(index) = stack.pop() {
            if index == NOSTREAM || index as usize >= self.entries.len() {
                continue;
            }
            let entry = &self.entries[index as usize];
            out.push(entry.name.clone());
            stack.push(entry.left);
            stack.push(entry.right);
        }
        out
    }

    /// 루트 아래 모든 스트림 경로.
    pub fn paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.collect(self.entries.first().map(|e| e.child).unwrap_or(NOSTREAM), "", &mut out, 0);
        out
    }

    fn collect(&self, index: u32, prefix: &str, out: &mut Vec<String>, depth: usize) {
        if index == NOSTREAM || index as usize >= self.entries.len() || depth > 32 {
            return;
        }
        let entry = &self.entries[index as usize];
        self.collect(entry.left, prefix, out, depth + 1);
        self.collect(entry.right, prefix, out, depth + 1);
        if entry.kind == 2 {
            out.push(format!("{prefix}{}", entry.name));
        } else if entry.kind == 1 {
            let next = format!("{prefix}{}/", entry.name);
            self.collect(entry.child, &next, out, depth + 1);
        }
    }
}

fn decode_utf16(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        units.push(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
        i += 2;
    }
    while units.last() == Some(&0) {
        units.pop();
    }
    String::from_utf16_lossy(&units)
}

/// 앞머리가 OLE2 인지.
pub fn looks_like(data: &[u8]) -> bool {
    data.len() >= 8 && data[..8] == SIGNATURE
}

pub fn fail(message: &str) -> Error {
    Error::new(message)
}
