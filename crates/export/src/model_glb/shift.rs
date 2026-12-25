//! A stored model moved within its item's box (DEC-396): a smaller model of a
//! wall or ceiling item goes to the wall or the ceiling. The host takes no
//! node transform, so the vertices themselves are moved.

use archviz_core::Length;
use serde_json::{Value, json};

use super::{BIN_CHUNK, GLB_MAGIC, JSON_CHUNK, NM_PER_M, container};

/// `bytes` with every position moved by `by`, in local axes (x width, y
/// depth, z height); None when the bytes are not a stored model.
pub fn shift_model_glb(bytes: &[u8], by: [Length; 3]) -> Option<Vec<u8>> {
    let word = |at: usize| {
        let b = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(b.try_into().ok()?))
    };
    if bytes.get(..4)? != GLB_MAGIC || word(16)? != JSON_CHUNK {
        return None;
    }
    let json_end = 20usize.checked_add(word(12)? as usize)?;
    let mut root: Value = serde_json::from_slice(bytes.get(20..json_end)?).ok()?;
    if word(json_end.checked_add(4)?)? != BIN_CHUNK {
        return None;
    }
    let start = json_end.checked_add(8)?;
    let mut bin = bytes
        .get(start..start.checked_add(word(json_end)? as usize)?)?
        .to_vec();
    // Local (x, y, z) is glTF (x, z, -y).
    let [x, y, z] = by.map(|l| l.nanometers() as f64 / NM_PER_M);
    let delta = [x, z, -y];
    let number = |v: &Value| usize::try_from(v.as_u64()?).ok();
    let positions: Vec<usize> = root
        .get("meshes")?
        .as_array()?
        .iter()
        .filter_map(|m| m.get("primitives")?.as_array())
        .flatten()
        .map(|p| number(p.get("attributes")?.get("POSITION")?))
        .collect::<Option<_>>()?;
    for at in positions {
        let accessor = root.get("accessors")?.get(at)?;
        let count = number(accessor.get("count")?)?;
        let view = root
            .get("bufferViews")?
            .get(number(accessor.get("bufferView")?)?)?;
        let offset = number(view.get("byteOffset")?)?;
        let end = offset.checked_add(count.checked_mul(12)?)?;
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for corner in bin.get_mut(offset..end)?.as_chunks_mut::<12>().0 {
            for (i, value) in corner.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let moved = (f64::from(f32::from_le_bytes(*value)) + delta.get(i)?) as f32;
                *value = moved.to_le_bytes();
                let (low, high) = (min.get_mut(i)?, max.get_mut(i)?);
                *low = low.min(moved);
                *high = high.max(moved);
            }
        }
        let accessor = root.get_mut("accessors")?.get_mut(at)?;
        accessor["min"] = json!(min);
        accessor["max"] = json!(max);
    }
    container(&root, bin).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_glb::{read_model_glb, write_model_glb};
    use archviz_core::parse_model_text;

    #[test]
    fn every_position_moves_and_the_size_stays() {
        let text = "m 1 1 1 0 0\nv 0 0 0 0 0 1\nv 100 0 0 0 0 1\nv 0 200 300 0 0 1\n";
        let parsed = parse_model_text(text.as_bytes()).unwrap();
        let glb = write_model_glb(&parsed.store(None, &[]).unwrap().0).unwrap();
        let nm = |v: i64| Length::from_nanometers(v * 1_000_000);
        let moved = shift_model_glb(&glb, [nm(0), nm(50), nm(400)]).unwrap();
        assert_ne!(moved, glb);
        assert_eq!(shift_model_glb(&glb, [nm(0); 3]).unwrap(), glb);
        let (was, is) = (
            read_model_glb(&glb).unwrap(),
            read_model_glb(&moved).unwrap(),
        );
        for (a, b) in was.extents.iter().zip(is.extents) {
            assert!((a - b).abs() < 1e-6);
        }
        let mesh = crate::read_model_mesh(&moved).unwrap();
        // glTF (x, up, -depth): up by 0.4 m, back by 0.05 m.
        let lowest = mesh[0]
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::MAX, f32::min);
        let back = mesh[0]
            .positions
            .iter()
            .map(|p| -p[2])
            .fold(f32::MIN, f32::max);
        assert!((lowest - 0.4).abs() < 1e-6, "{lowest}");
        assert!((back - 0.15).abs() < 1e-6, "{back}");
    }

    #[test]
    fn bytes_that_are_no_model_are_refused() {
        assert_eq!(
            shift_model_glb(b"glTF", [Length::from_nanometers(1); 3]),
            None
        );
    }
}
