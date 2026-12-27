//! STL 내보내기. 좌표는 mm이며 STL 형식 자체에는 단위 정보가 없다.

use crate::Mesh;
use glam::DVec3;
use std::fmt::Write;

fn facet_normal([a, b, c]: [DVec3; 3]) -> DVec3 {
    (b - a).cross(c - a).normalize_or_zero()
}

pub fn to_binary(mesh: &Mesh) -> Vec<u8> {
    let count = mesh.indices.len() / 3;
    let mut out = Vec::with_capacity(84 + count * 50);
    // "solid"로 시작하면 ASCII로 오인되므로 피한다.
    let mut header = [b' '; 80];
    let title = b"dodoCAD binary STL, coordinates in mm";
    header[..title.len()].copy_from_slice(title);
    out.extend(header);
    out.extend((count as u32).to_le_bytes());
    for t in mesh.triangles() {
        for v in [facet_normal(t), t[0], t[1], t[2]] {
            out.extend(v.as_vec3().to_array().into_iter().flat_map(f32::to_le_bytes));
        }
        out.extend([0, 0]);
    }
    out
}

pub fn to_ascii(mesh: &Mesh, name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_ascii_graphic() { c } else { '_' }).collect();
    let mut out = format!("solid {name}\n");
    for t in mesh.triangles() {
        let n = facet_normal(t);
        let _ = writeln!(out, " facet normal {:e} {:e} {:e}\n  outer loop", n.x, n.y, n.z);
        for v in t {
            let _ = writeln!(out, "   vertex {:e} {:e} {:e}", v.x as f32, v.y as f32, v.z as f32);
        }
        out.push_str("  endloop\n endfacet\n");
    }
    let _ = writeln!(out, "endsolid {name}");
    out
}
