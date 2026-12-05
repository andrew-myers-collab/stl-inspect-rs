//! Triangle mesh, STL reading and writing, and the synthetic test meshes.

use crate::geom::{cross, dot, is_finite3, sub, Vec3};
use crate::numfmt::num;
use std::fs;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    /// Normal as stored in the file (can be zero).
    pub normal: Vec3,
    /// Vertices in file order.
    pub v: [Vec3; 3],
}

impl Triangle {
    /// A triangle whose stored normal follows the vertex winding.
    pub fn new(a: Vec3, b: Vec3, c: Vec3) -> Triangle {
        let mut t = Triangle { normal: [0.0; 3], v: [a, b, c] };
        t.normal = t.winding_normal();
        t
    }

    /// Unit normal from the vertex winding (zero for a degenerate triangle).
    pub fn winding_normal(&self) -> Vec3 {
        let c = cross(&sub(&self.v[1], &self.v[0]), &sub(&self.v[2], &self.v[0]));
        let len = dot(&c, &c).sqrt();
        if len == 0.0 {
            return [0.0; 3];
        }
        [c[0] / len, c[1] / len, c[2] / len]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub tris: Vec<Triangle>,
    /// "binary", "ascii", "obj" or "memory".
    pub format: String,
}

impl Mesh {
    pub fn new() -> Mesh {
        Mesh { tris: Vec::new(), format: "memory".to_string() }
    }
}

impl Default for Mesh {
    fn default() -> Mesh {
        Mesh::new()
    }
}

// ---------- reading ----------

fn rd_u32(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn rd_f32(data: &[u8], at: usize) -> f64 {
    f32::from_bits(rd_u32(data, at)) as f64
}

fn parse_binary(data: &[u8], n: usize) -> Result<Mesh, String> {
    let mut mesh = Mesh::new();
    for i in 0..n {
        let rec = 84 + 50 * i;
        let mut t = Triangle { normal: [0.0; 3], v: [[0.0; 3]; 3] };
        for k in 0..3 {
            t.normal[k] = rd_f32(data, rec + 4 * k);
        }
        for j in 0..3 {
            for k in 0..3 {
                t.v[j][k] = rd_f32(data, rec + 12 + 12 * j + 4 * k);
            }
        }
        if !(is_finite3(&t.v[0]) && is_finite3(&t.v[1]) && is_finite3(&t.v[2])) {
            return Err(format!("triangle {} has a non-finite vertex", i));
        }
        if !is_finite3(&t.normal) {
            t.normal = [0.0; 3];
        }
        mesh.tris.push(t);
    }
    mesh.format = "binary".to_string();
    Ok(mesh)
}

/// Three numbers that start at token `at`, or None.
fn read3(toks: &[&str], at: usize) -> Option<Vec3> {
    if at + 3 > toks.len() {
        return None;
    }
    let mut p = [0.0; 3];
    for k in 0..3 {
        match toks[at + k].parse::<f64>() {
            Ok(x) => p[k] = x,
            Err(_) => return None,
        }
    }
    Some(p)
}

fn parse_ascii(text: &str) -> Result<Mesh, String> {
    let toks: Vec<&str> = text.split_whitespace().collect();
    let mut mesh = Mesh::new();
    let mut t = Triangle { normal: [0.0; 3], v: [[0.0; 3]; 3] };
    let mut nv = 0;
    let mut in_facet = false;
    let mut i = 0;
    while i < toks.len() {
        let key = toks[i].to_ascii_lowercase();
        i += 1;
        let place = format!("facet {}", mesh.tris.len());
        match key.as_str() {
            "facet" => {
                if in_facet {
                    return Err(format!("{}: 'facet' before 'endfacet'", place));
                }
                t = Triangle { normal: [0.0; 3], v: [[0.0; 3]; 3] };
                nv = 0;
                in_facet = true;
            }
            "normal" => {
                let n = if in_facet { read3(&toks, i) } else { None };
                match n {
                    Some(n) => {
                        t.normal = if is_finite3(&n) { n } else { [0.0; 3] };
                        i += 3;
                    }
                    None => return Err(format!("{}: bad 'normal' line", place)),
                }
            }
            "vertex" => {
                if !in_facet || nv >= 3 {
                    return Err(format!("{}: unexpected 'vertex'", place));
                }
                match read3(&toks, i) {
                    Some(p) if is_finite3(&p) => {
                        t.v[nv] = p;
                        nv += 1;
                        i += 3;
                    }
                    _ => return Err(format!("{}: bad 'vertex' line", place)),
                }
            }
            "endfacet" => {
                if !in_facet || nv != 3 {
                    return Err(format!("{}: facet does not have 3 vertices", place));
                }
                mesh.tris.push(t);
                in_facet = false;
            }
            // "solid", "outer", "loop", "endloop", "endsolid" and solid names need no action.
            _ => {}
        }
    }
    if in_facet {
        return Err("file ends inside a facet".to_string());
    }
    mesh.format = "ascii".to_string();
    Ok(mesh)
}

/// Parse STL bytes. Binary wins when the size is exactly 84 + 50 * count, even when the
/// header starts with "solid". Else the text must start with "solid" (any case).
pub fn parse_stl(data: &[u8]) -> Result<Mesh, String> {
    if data.len() >= 84 {
        let n = rd_u32(data, 80) as u64;
        if 84 + 50 * n == data.len() as u64 {
            return parse_binary(data, n as usize);
        }
    }
    let start = data.iter().position(|&c| c != b' ' && c != b'\t' && c != b'\r' && c != b'\n');
    if let Some(i) = start {
        if data.len() - i >= 5 && data[i..i + 5].eq_ignore_ascii_case(b"solid") {
            let text = String::from_utf8_lossy(data);
            return parse_ascii(&text);
        }
    }
    Err("not an STL file (binary size check failed and no 'solid' keyword)".to_string())
}

pub fn read_stl(path: &str) -> Result<Mesh, String> {
    match fs::read(path) {
        Ok(data) => parse_stl(&data),
        Err(_) => Err("cannot open file".to_string()),
    }
}

/// Read OBJ when the path ends in ".obj" (any case), else STL.
pub fn read_mesh(path: &str) -> Result<Mesh, String> {
    let b = path.as_bytes();
    let is_obj = b.len() >= 4 && b[b.len() - 4..].eq_ignore_ascii_case(b".obj");
    if !is_obj {
        return read_stl(path);
    }
    match fs::read(path) {
        Ok(data) => crate::obj::parse_obj(&String::from_utf8_lossy(&data)),
        Err(_) => Err("cannot open file".to_string()),
    }
}

// ---------- writing ----------

pub fn to_binary_stl(mesh: &Mesh) -> Vec<u8> {
    let tag = b"binary STL written by stl-inspect (synthetic)";
    let mut out = vec![b' '; 80];
    out[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&(mesh.tris.len() as u32).to_le_bytes());
    for t in mesh.tris.iter() {
        for k in 0..3 {
            out.extend_from_slice(&(t.normal[k] as f32).to_le_bytes());
        }
        for p in t.v.iter() {
            for k in 0..3 {
                out.extend_from_slice(&(p[k] as f32).to_le_bytes());
            }
        }
        out.push(0); // 2-byte attribute count = 0
        out.push(0);
    }
    out
}

pub fn to_ascii_stl(mesh: &Mesh, name: &str) -> String {
    let mut o = format!("solid {}\n", name);
    for t in mesh.tris.iter() {
        o.push_str(&format!("  facet normal {} {} {}\n", num(t.normal[0]), num(t.normal[1]), num(t.normal[2])));
        o.push_str("    outer loop\n");
        for p in t.v.iter() {
            o.push_str(&format!("      vertex {} {} {}\n", num(p[0]), num(p[1]), num(p[2])));
        }
        o.push_str("    endloop\n  endfacet\n");
    }
    o.push_str(&format!("endsolid {}\n", name));
    o
}

pub fn write_stl(path: &str, mesh: &Mesh, ascii: bool) -> Result<(), String> {
    let data = if ascii {
        to_ascii_stl(mesh, "stl_inspect_synthetic").into_bytes()
    } else {
        to_binary_stl(mesh)
    };
    fs::write(path, data).map_err(|_| "cannot create file".to_string())
}

// ---------- synthetic meshes ----------

/// Cube faces: 4 corners each, counter-clockwise as seen from outside.
const QUADS: [[[f64; 3]; 4]; 6] = [
    [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 0.0, 0.0]], // bottom (-z)
    [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]], // top (+z)
    [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]], // front (-y)
    [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]], // back (+y)
    [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]], // left (-x)
    [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0]], // right (+x)
];

/// Closed axis-aligned cube from 0 to s, 12 triangles.
pub fn make_cube(s: f64) -> Mesh {
    let mut m = Mesh::new();
    for q in QUADS.iter() {
        let p: Vec<Vec3> = q.iter().map(|c| [s * c[0], s * c[1], s * c[2]]).collect();
        m.tris.push(Triangle::new(p[0], p[1], p[2]));
        m.tris.push(Triangle::new(p[0], p[2], p[3]));
    }
    m
}

/// The cube without its top face.
pub fn make_cube_with_hole(s: f64) -> Mesh {
    let mut m = make_cube(s);
    m.tris.drain(2..4);
    m
}

/// The cube with the top face wound the wrong way.
pub fn make_flipped_face(s: f64) -> Mesh {
    let mut m = make_cube(s);
    for i in 2..4 {
        let t = m.tris[i];
        m.tris[i] = Triangle::new(t.v[0], t.v[2], t.v[1]);
    }
    m
}

/// The cube plus a second cube two sizes away along x and z, so it floats.
pub fn make_two_cubes(s: f64) -> Mesh {
    let mut m = make_cube(s);
    let mut top = make_cube(s);
    for t in top.tris.iter_mut() {
        for p in t.v.iter_mut() {
            p[0] += 2.0 * s;
            p[2] += 2.0 * s;
        }
    }
    m.tris.extend(top.tris);
    m
}

/// KIND: cube | cube-hole | flipped-face | two-cubes.
pub fn make_named(kind: &str, size: f64) -> Option<Mesh> {
    match kind {
        "cube" => Some(make_cube(size)),
        "cube-hole" => Some(make_cube_with_hole(size)),
        "flipped-face" => Some(make_flipped_face(size)),
        "two-cubes" => Some(make_two_cubes(size)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_round_trip_and_size() {
        let bin = to_binary_stl(&make_flipped_face(10.0));
        assert_eq!(bin.len(), 84 + 50 * 12);
        let back = parse_stl(&bin).unwrap();
        assert_eq!(back.format, "binary");
        assert_eq!(back.tris.len(), 12);
    }

    #[test]
    fn binary_header_that_starts_with_solid_is_still_binary() {
        let mut bin = to_binary_stl(&make_cube(1.0));
        bin[..5].copy_from_slice(b"solid");
        let back = parse_stl(&bin).unwrap();
        assert_eq!(back.format, "binary");
        assert_eq!(back.tris.len(), 12);
    }

    #[test]
    fn ascii_round_trip_and_uppercase_keywords() {
        let text = to_ascii_stl(&make_cube_with_hole(2.5), "demo");
        let back = parse_stl(text.as_bytes()).unwrap();
        assert_eq!(back.format, "ascii");
        assert_eq!(back.tris.len(), 10);
        let upper = "SOLID upper\nFACET NORMAL 0 0 1\nOUTER LOOP\nVERTEX 0 0 0\nVERTEX 1 0 0\nVERTEX 0 1 0\nENDLOOP\nENDFACET\nENDSOLID upper\n";
        assert_eq!(parse_stl(upper.as_bytes()).unwrap().tris.len(), 1);
    }

    #[test]
    fn bad_stl_input_is_an_error() {
        assert!(parse_stl(b"hello world").is_err());
        let mut bin = to_binary_stl(&make_cube(1.0));
        bin.truncate(bin.len() - 7);
        assert!(parse_stl(&bin).is_err());
        let two = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nendloop\nendfacet\n";
        assert_eq!(parse_stl(two.as_bytes()).unwrap_err(), "facet 0: facet does not have 3 vertices");
        let open = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\n";
        assert_eq!(parse_stl(open.as_bytes()).unwrap_err(), "file ends inside a facet");
        assert_eq!(read_stl("this/file/does/not/exist.stl").unwrap_err(), "cannot open file");
    }

    #[test]
    fn empty_binary_mesh_round_trips() {
        let bin = to_binary_stl(&Mesh::new());
        assert_eq!(bin.len(), 84);
        let back = parse_stl(&bin).unwrap();
        assert!(back.tris.is_empty());
        assert_eq!(back.format, "binary");
    }

    #[test]
    fn generators_have_the_documented_counts() {
        assert_eq!(make_cube(10.0).tris.len(), 12);
        assert_eq!(make_cube_with_hole(10.0).tris.len(), 10);
        assert_eq!(make_two_cubes(10.0).tris.len(), 24);
        assert!(make_named("sphere", 1.0).is_none());
    }
}
