//! Wavefront OBJ reader: "v" and "f" lines only.
//!
//! All "v" lines are read first, so a face can use a vertex that comes later in the file.
//! A trailing "\" joins the next line. A negative index counts back from the last vertex
//! before the face line. Polygons become a triangle fan.

use crate::geom::{is_finite3, Vec3};
use crate::mesh::{Mesh, Triangle};

struct FaceLine {
    line: usize,       // first physical line of the face
    before: usize,     // vertices read before this face line
    toks: Vec<String>, // vertex tokens such as "7", "7/2", "7//3"
}

/// 0-based vertex index of a face token, or None when it is not valid.
fn vertex_index(tok: &str, nverts: usize, nbefore: usize) -> Option<usize> {
    let head = match tok.find('/') {
        Some(p) => &tok[..p],
        None => tok,
    };
    let i: i64 = head.parse().ok()?;
    if i == 0 {
        return None;
    }
    let idx = if i > 0 { i - 1 } else { nbefore as i64 + i };
    if idx < 0 || idx >= nverts as i64 {
        return None;
    }
    Some(idx as usize)
}

fn strip_cr(s: &str) -> &str {
    s.strip_suffix('\r').unwrap_or(s)
}

pub fn parse_obj(data: &str) -> Result<Mesh, String> {
    let mut lines: Vec<&str> = data.split('\n').collect();
    if data.ends_with('\n') {
        lines.pop(); // the empty piece after the last line end is not a line
    }
    let mut verts: Vec<Vec3> = Vec::new();
    let mut faces: Vec<FaceLine> = Vec::new();

    // Pass 1: read all "v" lines and keep the "f" lines.
    let mut i = 0;
    while i < lines.len() {
        let first = i + 1;
        let mut line = strip_cr(lines[i]).to_string();
        i += 1;
        while line.ends_with('\\') {
            line.pop();
            if i >= lines.len() {
                break;
            }
            line.push(' ');
            line.push_str(strip_cr(lines[i]));
            i += 1;
        }
        if let Some(hash) = line.find('#') {
            line.truncate(hash);
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.is_empty() {
            continue;
        }
        if toks[0] == "v" {
            let mut p = [0.0; 3];
            let mut ok = toks.len() >= 4;
            for k in 0..3 {
                if !ok {
                    break;
                }
                match toks[k + 1].parse::<f64>() {
                    Ok(x) => p[k] = x,
                    Err(_) => ok = false,
                }
            }
            if !ok || !is_finite3(&p) {
                return Err(format!("line {}: bad 'v' line", first));
            }
            verts.push(p);
        } else if toks[0] == "f" {
            let rest: Vec<String> = toks[1..].iter().map(|s| s.to_string()).collect();
            faces.push(FaceLine { line: first, before: verts.len(), toks: rest });
        }
        // vt, vn, o, g, s, usemtl, mtllib and other lines need no action.
    }

    // Pass 2: resolve the face indices against all vertices.
    let mut mesh = Mesh::new();
    for face in faces.iter() {
        let mut idx: Vec<usize> = Vec::new();
        for tok in face.toks.iter() {
            match vertex_index(tok, verts.len(), face.before) {
                Some(k) => idx.push(k),
                None => return Err(format!("line {}: bad face index '{}'", face.line, tok)),
            }
        }
        if idx.len() < 3 {
            return Err(format!("line {}: face needs 3 or more vertices", face.line));
        }
        for k in 1..idx.len() - 1 {
            mesh.tris.push(Triangle::new(verts[idx[0]], verts[idx[k]], verts[idx[k + 1]]));
        }
    }
    mesh.format = "obj".to_string();
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_indices_comments_and_crlf() {
        let m = parse_obj("# comment\r\nv 0 0 0\r\nv 1 0 0\r\nv 1 1 0\r\nv 0 1 0 # corner\r\nf -4 -3 -2 -1\r\n").unwrap();
        assert_eq!(m.tris.len(), 2);
        assert!((m.tris[0].normal[2] - 1.0).abs() < 1e-12);
        assert_eq!(m.format, "obj");
    }

    #[test]
    fn bad_faces_are_errors_with_the_line_number() {
        let e = parse_obj("v 0 0 0\nv 1 0 0\nf 1 2\n").unwrap_err();
        assert!(e.contains("line 3"), "{}", e);
        assert!(parse_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 4\n").is_err());
        assert!(parse_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 0 1 2\n").is_err());
        assert!(parse_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 -4\n").is_err());
        assert!(parse_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 x\n").is_err());
        assert!(parse_obj("v 0 zero 0\n").is_err());
    }

    #[test]
    fn forward_references_and_continuation_lines() {
        assert_eq!(parse_obj("f 1 2 3\nv 0 0 0\nv 1 0 0\nv 0 1 0\n").unwrap().tris.len(), 1);
        assert_eq!(parse_obj("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 \\\n 3 4\n").unwrap().tris.len(), 2);
        assert_eq!(parse_obj("v 0 0 0\r\nv 1 0 0\r\nv 0 1 0\r\nf 1 \\\r\n2 \\\r\n3\r\n").unwrap().tris.len(), 1);
        assert_eq!(parse_obj("v 0 \\\n0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap().tris.len(), 1);
        let e = parse_obj("f 1 2 4\nv 0 0 0\nv 1 0 0\nv 0 1 0\n").unwrap_err();
        assert!(e.contains("line 1"), "{}", e);
        let e = parse_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 \\\n2 9\n").unwrap_err();
        assert!(e.contains("line 4"), "{}", e);
        let m = parse_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\nv 5 5 5\n").unwrap();
        assert_eq!(m.tris[0].v[2][1], 1.0);
        assert!(parse_obj("f -1 -2 -3\nv 0 0 0\nv 1 0 0\nv 0 1 0\n").is_err());
    }
}
