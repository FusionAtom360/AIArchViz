use super::*;

fn u32_at(b: &[u8], at: usize) -> usize {
    let mut w = [0u8; 4];
    w.copy_from_slice(&b[at..at + 4]);
    u32::from_le_bytes(w) as usize
}

/// Checks one GLB: every mesh has one vertex per distinct position, no
/// normals, and every edge in exactly two triangles, once each way.
fn welded_and_closed(glb: &[u8], what: &str) -> usize {
    let n = u32_at(glb, 12);
    let json: serde_json::Value =
        serde_json::from_slice(&glb[20..20 + n]).unwrap_or(serde_json::Value::Null);
    let bin = if 20 + n < glb.len() {
        &glb[20 + n + 8..]
    } else {
        &glb[0..0]
    };
    let slice = |accessor: &serde_json::Value| {
        let a = &json["accessors"][accessor.as_u64().unwrap_or(0) as usize];
        let v = &json["bufferViews"][a["bufferView"].as_u64().unwrap_or(0) as usize];
        let off = v["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = v["byteLength"].as_u64().unwrap_or(0) as usize;
        bin[off..off + len].to_vec()
    };
    let mut meshes = 0;
    for m in json["meshes"].as_array().into_iter().flatten() {
        // A wall's faces are a primitive each (T-584): the solid is all of
        // them together, over one vertex list.
        let primitives: Vec<_> = m["primitives"].as_array().into_iter().flatten().collect();
        let shared = &primitives[0]["attributes"]["POSITION"];
        for prim in &primitives {
            assert!(prim["attributes"].get("NORMAL").is_none(), "{what}");
            assert_eq!(&prim["attributes"]["POSITION"], shared, "{what}");
        }
        let positions: Vec<Vec<u8>> = slice(shared).chunks(12).map(<[u8]>::to_vec).collect();
        let distinct: BTreeMap<&Vec<u8>, ()> = positions.iter().map(|p| (p, ())).collect();
        assert_eq!(
            distinct.len(),
            positions.len(),
            "{what} {}: repeated",
            m["name"]
        );
        let mut edges: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for prim in &primitives {
            for t in slice(&prim["indices"]).chunks(12) {
                let t = [u32_at(t, 0), u32_at(t, 4), u32_at(t, 8)];
                for k in 0..3 {
                    *edges.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
                }
            }
        }
        for (&(a, b), &count) in &edges {
            assert_eq!(count, 1, "{what} {}: edge {a}-{b}", m["name"]);
            assert_eq!(
                edges.get(&(b, a)),
                Some(&1),
                "{what} {}: open at {a}-{b}",
                m["name"]
            );
        }
        meshes += 1;
    }
    meshes
}

/// Done when: each GLB element has one vertex per distinct position and
/// is a closed solid, in the whole-model GLB and in every Scene Package
/// element GLB of both fixtures.
#[test]
fn every_fixture_glb_element_is_welded_and_closed() -> Result<(), String> {
    let root = crate::workspace_root();
    for name in FIXTURES {
        let project = temp(&format!("{name}-glb"));
        replay(&script(&root, name)?, &project)?;
        let files = exports(name, &project)?.files;
        let model = files.get(&format!("{name}.glb")).ok_or("no glb")?;
        let meshes = welded_and_closed(model, name);
        let mut elements = 0;
        for (path, bytes) in &files {
            if path.starts_with("scene/assets/") && path.ends_with(".glb") {
                elements += welded_and_closed(bytes, path);
            }
        }
        assert_eq!(meshes, elements, "{name}");
        assert!(meshes > 10, "{name}: {meshes}");
        let _ = std::fs::remove_dir_all(&project);
    }
    Ok(())
}
