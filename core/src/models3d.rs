//! The extent of a 3D model file of one's own (a console in the Store): read from the file itself,
//! so the interface can scale and centre it whatever its units and however its parts are placed.
//! glTF (.glb, .gltf): each mesh's positions' bounds (the accessors' min / max, which glTF
//! requires) carried through its node's transforms up the scene. OBJ: every vertex.

use serde_json::Value;
use std::path::Path;

type M4 = [f64; 16]; // column-major, as glTF writes it

const ID: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn mul(a: &M4, b: &M4) -> M4 {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    out
}

fn apply(m: &M4, p: [f64; 3]) -> [f64; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

fn nums(v: &Value, n: usize) -> Option<Vec<f64>> {
    let a = v.as_array()?;
    if a.len() != n {
        return None;
    }
    a.iter().map(|x| x.as_f64()).collect()
}

/// A node's own transform: its matrix, else translation × rotation × scale.
fn local(node: &Value) -> M4 {
    if let Some(m) = nums(&node["matrix"], 16) {
        let mut out = [0.0; 16];
        out.copy_from_slice(&m);
        return out;
    }
    let t = nums(&node["translation"], 3).unwrap_or(vec![0.0; 3]);
    let q = nums(&node["rotation"], 4).unwrap_or(vec![0.0, 0.0, 0.0, 1.0]);
    let s = nums(&node["scale"], 3).unwrap_or(vec![1.0; 3]);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        0.0,
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        0.0,
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ];
    let mut sc = ID;
    sc[0] = s[0];
    sc[5] = s[1];
    sc[10] = s[2];
    let mut tr = ID;
    tr[12] = t[0];
    tr[13] = t[1];
    tr[14] = t[2];
    mul(&tr, &mul(&r, &sc))
}

struct Bounds {
    min: [f64; 3],
    max: [f64; 3],
    any: bool,
}

impl Bounds {
    fn new() -> Self {
        Self { min: [f64::MAX; 3], max: [f64::MIN; 3], any: false }
    }
    fn add(&mut self, p: [f64; 3]) {
        if p.iter().any(|v| !v.is_finite()) {
            return;
        }
        for (i, v) in p.iter().enumerate() {
            self.min[i] = self.min[i].min(*v);
            self.max[i] = self.max[i].max(*v);
        }
        self.any = true;
    }
}

fn walk(doc: &Value, node: usize, parent: &M4, out: &mut Bounds, depth: usize) {
    let Some(n) = doc["nodes"].get(node) else { return };
    if depth > 64 {
        return;
    }
    let m = mul(parent, &local(n));
    if let Some(mesh) = n["mesh"].as_u64().and_then(|i| doc["meshes"].get(i as usize)) {
        for prim in mesh["primitives"].as_array().into_iter().flatten() {
            let Some(acc) = prim["attributes"]["POSITION"].as_u64().and_then(|i| doc["accessors"].get(i as usize)) else { continue };
            let (Some(lo), Some(hi)) = (nums(&acc["min"], 3), nums(&acc["max"], 3)) else { continue };
            for c in 0..8 {
                let p = [
                    if c & 1 == 0 { lo[0] } else { hi[0] },
                    if c & 2 == 0 { lo[1] } else { hi[1] },
                    if c & 4 == 0 { lo[2] } else { hi[2] },
                ];
                out.add(apply(&m, p));
            }
        }
    }
    for child in n["children"].as_array().into_iter().flatten().filter_map(|c| c.as_u64()) {
        walk(doc, child as usize, &m, out, depth + 1);
    }
}

/// A .gltf whole; of a .glb, its header and JSON chunk only (not its binary data).
fn head(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut start = [0u8; 20];
    let n = f.read(&mut start).ok()?;
    if n == 20 && start.starts_with(b"glTF") {
        let len = u32::from_le_bytes(start[12..16].try_into().ok()?) as usize;
        if len > 64 * 1024 * 1024 {
            return None;
        }
        let mut json = vec![0u8; len];
        f.read_exact(&mut json).ok()?;
        let mut out = start.to_vec();
        out.extend(json);
        Some(out)
    } else {
        let mut out = start[..n].to_vec();
        f.take(64 * 1024 * 1024).read_to_end(&mut out).ok()?;
        Some(out)
    }
}

fn gltf_json(bytes: &[u8]) -> Option<Value> {
    if bytes.starts_with(b"glTF") {
        // GLB: a 12-byte header, then the JSON chunk (its length, "JSON", the text).
        let len = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
        if bytes.get(16..20)? != b"JSON" {
            return None;
        }
        serde_json::from_slice(bytes.get(20..20 + len)?).ok()
    } else {
        serde_json::from_slice(bytes).ok()
    }
}

type Extent = ([f64; 3], [f64; 3]);
/// A file read: its path, size and time, and what was found.
type Seen = (std::path::PathBuf, u64, std::time::SystemTime, Option<Extent>);
static SEEN: std::sync::Mutex<Vec<Seen>> = std::sync::Mutex::new(Vec::new());

/// The model's bounds ([min], [max]) in its own units and axes (glTF: Y up), or None; read once
/// per version of the file (its size and time).
pub fn bounds(path: &Path) -> Option<Extent> {
    let meta = std::fs::metadata(path).ok()?;
    let (len, time) = (meta.len(), meta.modified().ok()?);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hit) = seen.iter().find(|(p, l, t, _)| p == path && *l == len && *t == time) {
        return hit.3;
    }
    let b = read_bounds(path);
    seen.retain(|(p, ..)| p != path);
    seen.push((path.to_path_buf(), len, time, b));
    b
}

fn read_bounds(path: &Path) -> Option<Extent> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mut b = Bounds::new();
    if ext == "obj" {
        let text = std::fs::read_to_string(path).ok()?;
        for line in text.lines() {
            let mut it = line.split_whitespace();
            if it.next() != Some("v") {
                continue;
            }
            let v: Vec<f64> = it.take(3).filter_map(|x| x.parse().ok()).collect();
            if v.len() == 3 {
                b.add([v[0], v[1], v[2]]);
            }
        }
    } else {
        let doc = gltf_json(&head(path)?)?;
        let scene = doc["scene"].as_u64().unwrap_or(0) as usize;
        let roots: Vec<usize> = match doc["scenes"].get(scene).and_then(|s| s["nodes"].as_array()) {
            Some(r) => r.iter().filter_map(|x| x.as_u64().map(|v| v as usize)).collect(),
            // No scene: every node no other one holds.
            None => {
                let n = doc["nodes"].as_array().map(|a| a.len()).unwrap_or(0);
                let held: Vec<u64> = doc["nodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|x| x["children"].as_array().cloned().unwrap_or_default())
                    .filter_map(|c| c.as_u64())
                    .collect();
                (0..n).filter(|i| !held.contains(&(*i as u64))).collect()
            }
        };
        for r in roots {
            walk(&doc, r, &ID, &mut b, 0);
        }
    }
    b.any.then_some((b.min, b.max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_scene_through_its_transforms() {
        // A unit cube's mesh, under a node scaled by 2 and moved, under a node turned 90° about X.
        let doc = serde_json::json!({
            "scene": 0, "scenes": [{ "nodes": [0] }],
            "nodes": [{ "rotation": [std::f64::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f64::consts::FRAC_1_SQRT_2], "children": [1] },
                      { "translation": [10.0, 0.0, 0.0], "scale": [2.0, 2.0, 2.0], "mesh": 0 }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
            "accessors": [{ "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 3.0] }]
        });
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("m.gltf");
        std::fs::write(&p, doc.to_string()).unwrap();
        let (lo, hi) = bounds(&p).unwrap();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-4;
        // x: 10..12; y (the old −z): −6..0; z (the old y): 0..2.
        assert!(near(lo[0], 10.0) && near(hi[0], 12.0), "{lo:?} {hi:?}");
        assert!(near(lo[1], -6.0) && near(hi[1], 0.0), "{lo:?} {hi:?}");
        assert!(near(lo[2], 0.0) && near(hi[2], 2.0), "{lo:?} {hi:?}");
        // The same as a GLB.
        let json = doc.to_string().into_bytes();
        let mut glb = b"glTF".to_vec();
        glb.extend(2u32.to_le_bytes());
        glb.extend(((20 + json.len()) as u32).to_le_bytes());
        glb.extend((json.len() as u32).to_le_bytes());
        glb.extend(b"JSON");
        glb.extend(&json);
        let g = dir.path().join("m.glb");
        std::fs::write(&g, glb).unwrap();
        assert!(near(bounds(&g).unwrap().1[0], 12.0));
        // OBJ: its vertices.
        let o = dir.path().join("m.obj");
        std::fs::write(&o, "v 1 2 3\nv -1 0 5\nf 1 2 1\n").unwrap();
        assert_eq!(bounds(&o).unwrap(), ([-1.0, 0.0, 3.0], [1.0, 2.0, 5.0]));
    }
}
