//! The files the thumbnail tests make: an image bomb and a stored model.

use archviz_core::parse_model_text;
use archviz_export::write_model_glb;

/// A PNG that declares `width` x `height` and holds no such pixels.
pub fn bomb(width: u32, height: u32) -> Vec<u8> {
    fn crc(bytes: &[u8]) -> u32 {
        let mut c = u32::MAX;
        for b in bytes {
            c ^= u32::from(*b);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        !c
    }
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    let mut chunk = |tag: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = tag.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
    chunk(b"IEND", &[]);
    out
}

/// A stored box of `size` millimeters.
pub fn glb(size: [i64; 3]) -> Vec<u8> {
    let parsed = parse_model_text(glb_text(size).as_bytes()).unwrap();
    write_model_glb(&parsed.store(None, &[]).unwrap().0).unwrap()
}

/// That box as the converter writes it.
pub fn glb_text(size: [i64; 3]) -> String {
    let [x, y, z] = size;
    let p = |i: usize| {
        format!(
            "{} {} {}",
            if i & 1 == 0 { 0 } else { x },
            if i & 2 == 0 { 0 } else { y },
            if i & 4 == 0 { 0 } else { z }
        )
    };
    let mut text = String::from("m 0.6 0.4 0.2 0.1 0.6\n");
    for (t, n) in [
        ([0, 2, 3], "0 0 -1"),
        ([0, 3, 1], "0 0 -1"),
        ([4, 5, 7], "0 0 1"),
        ([4, 7, 6], "0 0 1"),
        ([0, 1, 5], "0 -1 0"),
        ([0, 5, 4], "0 -1 0"),
        ([2, 6, 7], "0 1 0"),
        ([2, 7, 3], "0 1 0"),
        ([0, 4, 6], "-1 0 0"),
        ([0, 6, 2], "-1 0 0"),
        ([1, 3, 7], "1 0 0"),
        ([1, 7, 5], "1 0 0"),
    ] {
        for i in t {
            text.push_str(&format!("v {} {n} 0 0\n", p(i)));
        }
    }
    text
}
