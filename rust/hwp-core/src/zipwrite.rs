//! ZIP 쓰기 — `.hwpx` 를 다시 묶을 때 씁니다.
//!
//! 압축은 `deflate`(8) 만, `mimetype` 은 반드시 `저장(0)` 으로 첫 항목에 둡니다.

use flate2::write::DeflateEncoder;
use flate2::Compression;
use std::io::Write;

/// CRC32 (ZIP 표준).
fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut value = i as u32;
        for _ in 0..8 {
            value = if value & 1 != 0 { 0xEDB8_8320 ^ (value >> 1) } else { value >> 1 };
        }
        *slot = value;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc = table[((crc ^ *byte as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    if encoder.write_all(data).is_err() {
        return data.to_vec();
    }
    encoder.finish().unwrap_or_else(|_| data.to_vec())
}

struct Entry {
    name: String,
    method: u16,
    crc: u32,
    payload_len: usize,
    size: usize,
    offset: u32,
}

/// 항목 목록을 ZIP 바이트로. `stored` 가 true 면 압축하지 않습니다.
pub fn build(entries: &[(String, Vec<u8>, bool)]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut written: Vec<Entry> = Vec::new();
    // DOS 시각 (2026-12-08) — 고정해 두어 같은 문서는 같은 바이트가 됩니다.
    let dos_time: u16 = 0;
    let dos_date: u16 = ((2026 - 1980) << 9) | (12 << 5) | 8;

    for (name, data, stored) in entries {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let method = if *stored { 0u16 } else { 8u16 };
        let payload = if *stored { data.clone() } else { deflate(data) };
        let name_bytes = name.as_bytes();

        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // 필요한 버전
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 이름
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&dos_time.to_le_bytes());
        out.extend_from_slice(&dos_date.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&payload);

        written.push(Entry {
            name: name.clone(),
            method,
            crc,
            payload_len: payload.len(),
            size: data.len(),
            offset,
        });
    }

    let directory_offset = out.len() as u32;
    for entry in &written {
        let name_bytes = entry.name.as_bytes();
        out.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes());
        out.extend_from_slice(&entry.method.to_le_bytes());
        out.extend_from_slice(&dos_time.to_le_bytes());
        out.extend_from_slice(&dos_date.to_le_bytes());
        out.extend_from_slice(&entry.crc.to_le_bytes());
        out.extend_from_slice(&(entry.payload_len as u32).to_le_bytes());
        out.extend_from_slice(&(entry.size as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&entry.offset.to_le_bytes());
        out.extend_from_slice(name_bytes);
    }
    let directory_size = out.len() as u32 - directory_offset;

    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(written.len() as u16).to_le_bytes());
    out.extend_from_slice(&(written.len() as u16).to_le_bytes());
    out.extend_from_slice(&directory_size.to_le_bytes());
    out.extend_from_slice(&directory_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::Zip;

    #[test]
    fn roundtrip_zip() {
        let entries = vec![
            ("mimetype".to_string(), b"application/hwp+zip".to_vec(), true),
            ("Contents/section0.xml".to_string(), "<x>가</x>".repeat(50).into_bytes(), false),
        ];
        let data = build(&entries);
        let zip = Zip::open(&data).expect("zip");
        assert_eq!(zip.get("mimetype").unwrap(), b"application/hwp+zip");
        assert_eq!(
            zip.get_string("Contents/section0.xml").unwrap(),
            "<x>가</x>".repeat(50)
        );
    }

    #[test]
    fn crc_matches_known() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
