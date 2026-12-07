//! BMP 풀기 — `.hwp` 의 `BinData/BIN0001.bmp` 는 압축하지 않은 BMP 가 많습니다.
//!
//! 안드로이드 `BitmapFactory` 가 BMP 를 못 읽어서, 여기서 RGBA 로 풀어 넘깁니다.

use crate::{err, Result};

pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    /// RGBA8888, 왼쪽 위부터.
    pub pixels: Vec<u8>,
}

const MAX_PIXELS: u32 = 40_000_000;

fn u16_at(data: &[u8], at: usize) -> u32 {
    if at + 2 > data.len() {
        return 0;
    }
    u16::from_le_bytes([data[at], data[at + 1]]) as u32
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    if at + 4 > data.len() {
        return 0;
    }
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

pub fn is_bmp(data: &[u8]) -> bool {
    data.len() >= 26 && data[0] == b'B' && data[1] == b'M'
}

pub fn decode(data: &[u8]) -> Result<Bitmap> {
    if !is_bmp(data) {
        return err("BMP 파일이 아니에요.");
    }
    let pixel_offset = u32_at(data, 10) as usize;
    let info_size = u32_at(data, 14) as usize;
    if info_size < 12 {
        return err("BMP 정보 머리를 읽지 못했어요.");
    }
    let width = u32_at(data, 18) as i32;
    let raw_height = u32_at(data, 22) as i32;
    let bits = u16_at(data, 28);
    let compression = u32_at(data, 30);
    let top_down = raw_height < 0;
    let height = raw_height.unsigned_abs();
    let width_px = width.unsigned_abs();
    if width_px == 0 || height == 0 {
        return err("BMP 크기가 0 이에요.");
    }
    if width_px.saturating_mul(height) > MAX_PIXELS {
        return err("BMP 그림이 너무 커요(4000만 화소 초과).");
    }
    if compression != 0 && compression != 3 {
        return err("압축된 BMP(RLE)는 아직 읽지 못해요.");
    }

    // 색 표
    let mut palette: Vec<[u8; 4]> = Vec::new();
    if bits <= 8 {
        let start = 14 + info_size;
        let count = if info_size >= 40 {
            let used = u32_at(data, 46) as usize;
            if used == 0 {
                1usize << bits
            } else {
                used
            }
        } else {
            1usize << bits
        };
        let count = count.min(256);
        for i in 0..count {
            let at = start + i * 4;
            if at + 4 > data.len() {
                break;
            }
            palette.push([data[at + 2], data[at + 1], data[at], 255]);
        }
        if palette.is_empty() {
            palette.push([0, 0, 0, 255]);
        }
    }

    // 16/32bit BITFIELDS 마스크
    let (mut mask_r, mut mask_g, mut mask_b) = (0u32, 0u32, 0u32);
    if compression == 3 {
        let at = 14 + info_size;
        mask_r = u32_at(data, at);
        mask_g = u32_at(data, at + 4);
        mask_b = u32_at(data, at + 8);
    } else {
        match bits {
            16 => {
                mask_r = 0x7C00;
                mask_g = 0x03E0;
                mask_b = 0x001F;
            }
            32 => {
                mask_r = 0x00FF_0000;
                mask_g = 0x0000_FF00;
                mask_b = 0x0000_00FF;
            }
            _ => {}
        }
    }

    let stride = ((width_px as usize * bits as usize + 31) / 32) * 4;
    let mut pixels = vec![0u8; width_px as usize * height as usize * 4];

    for row in 0..height as usize {
        let source_row = if top_down { row } else { height as usize - 1 - row };
        let base = pixel_offset + source_row * stride;
        if base + stride > data.len() {
            // 잘린 파일 — 남은 줄은 흰색으로 둡니다.
            continue;
        }
        let line = &data[base..base + stride];
        let out_base = row * width_px as usize * 4;
        for column in 0..width_px as usize {
            let pixel = match bits {
                1 | 2 | 4 | 8 => {
                    let per_byte = 8 / bits as usize;
                    let byte = line[column / per_byte];
                    let shift = 8 - bits as usize * (column % per_byte + 1);
                    let index = ((byte >> shift) & ((1 << bits) - 1) as u8) as usize;
                    palette.get(index).copied().unwrap_or([0, 0, 0, 255])
                }
                16 => {
                    let at = column * 2;
                    let value = u16::from_le_bytes([line[at], line[at + 1]]) as u32;
                    [
                        scale(value, mask_r),
                        scale(value, mask_g),
                        scale(value, mask_b),
                        255,
                    ]
                }
                24 => {
                    let at = column * 3;
                    [line[at + 2], line[at + 1], line[at], 255]
                }
                32 => {
                    let at = column * 4;
                    let value = u32::from_le_bytes([line[at], line[at + 1], line[at + 2], line[at + 3]]);
                    let alpha = if compression == 3 && mask_alpha_unused() {
                        line[at + 3]
                    } else {
                        255
                    };
                    [
                        scale(value, mask_r),
                        scale(value, mask_g),
                        scale(value, mask_b),
                        alpha,
                    ]
                }
                _ => [0, 0, 0, 255],
            };
            let at = out_base + column * 4;
            pixels[at..at + 4].copy_from_slice(&pixel);
        }
    }

    Ok(Bitmap { width: width_px, height, pixels })
}

fn mask_alpha_unused() -> bool {
    true
}

fn scale(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    if max == 0 {
        return 0;
    }
    let raw = (value & mask) >> shift;
    ((raw as u64 * 255) / max as u64).min(255) as u8
}

/// RGBA(왼쪽 위부터) 를 24비트 BMP 로 묶습니다 — 저장(.hwpx)할 때 씁니다.
///
/// 32비트 BMP 는 프로그램마다 알파를 다루는 방식이 달라, 알파를 버리고 24비트로 씁니다.
pub fn encode_rgba(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let w = width.min(20000);
    let h = height.min(20000);
    let stride = ((w * 3 + 3) / 4 * 4) as usize;
    let size = stride * h as usize;
    let mut out = Vec::with_capacity(54 + size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + size) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    // BMP 는 아래 줄부터, BGR 순서로 저장합니다.
    let mut row = vec![0u8; stride];
    for y in (0..h as usize).rev() {
        row.iter_mut().for_each(|b| *b = 0);
        for x in 0..w as usize {
            let at = (y * w as usize + x) * 4;
            if at + 3 >= pixels.len() {
                continue;
            }
            row[x * 3] = pixels[at + 2];
            row[x * 3 + 1] = pixels[at + 1];
            row[x * 3 + 2] = pixels[at];
        }
        out.extend_from_slice(&row);
    }
    out
}
