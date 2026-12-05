//! Text, JSON and table output. The field order and labels follow the original exactly.

use crate::analyze::Report;
use crate::geom::{sub, Vec3};
use crate::numfmt::{jnum, num};
use crate::printability::{size_table, Printability};
use crate::props::Props;
use crate::quality::Quality;

pub fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn vec3(v: &Vec3, sep: &str) -> String {
    format!("{}{}{}{}{}", num(v[0]), sep, num(v[1]), sep, num(v[2]))
}

fn jvec(v: &Vec3) -> String {
    format!("[{}, {}, {}]", jnum(v[0]), jnum(v[1]), jnum(v[2]))
}

fn yes_no(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}

/// "  label:" padded with spaces to the value column (25 characters), then the value.
fn line(o: &mut String, label: &str, value: &str) {
    let mut s = format!("  {}:", label);
    if s.len() < 25 {
        while s.len() < 25 {
            s.push(' ');
        }
    } else {
        s.push(' ');
    }
    o.push_str(&s);
    o.push_str(value);
    o.push('\n');
}

/// Mesh defects first, then the printability defects.
fn all_defects(r: &Report, print: Option<&Printability>) -> Vec<String> {
    let mut d = r.defects();
    if let Some(p) = print {
        d.extend(p.defects());
    }
    d
}

pub fn format_text(
    r: &Report,
    name: &str,
    format: &str,
    props: Option<&Props>,
    print: Option<&Printability>,
    quality: Option<&Quality>,
) -> String {
    let size = sub(&r.bbox_max, &r.bbox_min);
    let mut o = format!("File: {} ({})\n", name, format);
    line(&mut o, "Triangles", &r.triangles.to_string());
    line(&mut o, "Unique vertices", &r.unique_vertices.to_string());
    line(&mut o, "Edges", &r.edges.to_string());
    line(&mut o, "Bounding box min", &vec3(&r.bbox_min, " "));
    line(&mut o, "Bounding box max", &vec3(&r.bbox_max, " "));
    line(&mut o, "Size", &vec3(&size, " x "));
    line(&mut o, "Surface area", &num(r.surface_area));
    line(&mut o, "Signed volume", &num(r.signed_volume));
    line(&mut o, "Degenerate triangles", &r.degenerate.to_string());
    line(&mut o, "Duplicate triangles", &r.duplicate.to_string());
    line(&mut o, "Open edges", &r.open_edges.to_string());
    line(&mut o, "Non-manifold edges", &r.nonmanifold_edges.to_string());
    line(&mut o, "Watertight", yes_no(r.watertight));
    line(&mut o, "Orientation conflicts", &r.orientation_conflicts.to_string());
    let inside = if r.inside_out { " (mesh is inside out)" } else { "" };
    line(&mut o, "Inverted faces", &format!("{}{}", r.inverted_faces, inside));
    line(&mut o, "Normal mismatches", &r.normal_mismatch.to_string());
    if let Some(p) = props {
        line(&mut o, "Shells", &p.shells.to_string());
        line(&mut o, "Center of mass", &format!("{} ({})", vec3(&p.center_of_mass, " "), p.com_basis));
        line(&mut o, "Principal dims", &vec3(&p.principal_dims, " x "));
        if p.clean {
            line(&mut o, "Props clean", "yes");
        }
    }
    if let Some(pt) = print {
        if pt.has_overhang {
            let v = format!("{} ({} faces past {} deg)", num(pt.overhang_area), pt.overhang_faces, num(pt.overhang_deg));
            line(&mut o, "Overhang area", &v);
        }
        if pt.has_build {
            let verdict = if pt.fits {
                "fits"
            } else if pt.fits_rotated {
                "fits only when rotated"
            } else {
                "does not fit"
            };
            line(&mut o, "Build volume", &format!("{}: {}", vec3(&pt.build, " x "), verdict));
        }
        if pt.has_self_intersect {
            let v = if pt.self_intersect_skipped {
                format!("skipped ({} triangles cap)", pt.self_intersect_cap)
            } else {
                pt.self_intersections.to_string()
            };
            line(&mut o, "Self-intersections", &v);
        }
        if pt.has_size_table {
            for row in size_table(r, &pt.build) {
                let mut v = format!("{} mm", vec3(&row.size_mm, " x "));
                if pt.has_build {
                    v.push_str(if row.fits { ": fits" } else { ": too big" });
                }
                line(&mut o, &format!("Size if {}", row.unit), &v);
            }
        }
    }
    if let Some(q) = quality {
        if q.measured == 0 {
            line(&mut o, "Triangle quality", "n/a (no valid triangles)");
        } else {
            line(&mut o, "Edge length min/max", &format!("{} / {}", num(q.min_edge), num(q.max_edge)));
            line(&mut o, "Min angle", &format!("{} deg", num(q.min_angle_deg)));
            let v = format!("{} (min angle below {} deg)", q.slivers, num(q.sliver_deg));
            line(&mut o, "Sliver triangles", &v);
        }
    }
    let d = all_defects(r, print);
    let result = if d.is_empty() { "PASS".to_string() } else { format!("FAIL ({})", d.join(", ")) };
    line(&mut o, "Result", &result);
    o
}

/// One JSON object (one line) per file. Optional blocks go in before "pass".
pub fn format_json(
    r: &Report,
    name: &str,
    format: &str,
    props: Option<&Props>,
    print: Option<&Printability>,
    quality: Option<&Quality>,
) -> String {
    let tf = |b: bool| if b { "true" } else { "false" };
    let mut f: Vec<String> = vec![
        format!("\"file\": \"{}\"", json_escape(name)),
        format!("\"format\": \"{}\"", json_escape(format)),
        format!("\"triangles\": {}", r.triangles),
        format!("\"unique_vertices\": {}", r.unique_vertices),
        format!("\"edges\": {}", r.edges),
        format!("\"bbox_min\": {}", jvec(&r.bbox_min)),
        format!("\"bbox_max\": {}", jvec(&r.bbox_max)),
        format!("\"surface_area\": {}", jnum(r.surface_area)),
        format!("\"signed_volume\": {}", jnum(r.signed_volume)),
        format!("\"degenerate_triangles\": {}", r.degenerate),
        format!("\"duplicate_triangles\": {}", r.duplicate),
        format!("\"open_edges\": {}", r.open_edges),
        format!("\"nonmanifold_edges\": {}", r.nonmanifold_edges),
        format!("\"watertight\": {}", tf(r.watertight)),
        format!("\"orientation_conflicts\": {}", r.orientation_conflicts),
        format!("\"inverted_faces\": {}", r.inverted_faces),
        format!("\"inside_out\": {}", tf(r.inside_out)),
        format!("\"normal_mismatches\": {}", r.normal_mismatch),
    ];
    if let Some(p) = props {
        f.push(format!("\"shells\": {}", p.shells));
        f.push(format!("\"center_of_mass\": {}", jvec(&p.center_of_mass)));
        f.push(format!("\"center_of_mass_basis\": \"{}\"", json_escape(&p.com_basis)));
        f.push(format!("\"principal_dims\": {}", jvec(&p.principal_dims)));
        if p.clean {
            f.push("\"props_clean\": true".to_string());
        }
    }
    if let Some(pt) = print {
        if pt.has_overhang {
            f.push(format!("\"overhang_deg\": {}", jnum(pt.overhang_deg)));
            f.push(format!("\"overhang_area\": {}", jnum(pt.overhang_area)));
            f.push(format!("\"overhang_faces\": {}", pt.overhang_faces));
        }
        if pt.has_build {
            f.push(format!("\"build_volume\": {}", jvec(&pt.build)));
            f.push(format!("\"fits_build_volume\": {}", tf(pt.fits)));
            f.push(format!("\"fits_build_volume_rotated\": {}", tf(pt.fits_rotated)));
        }
        if pt.has_self_intersect {
            // null when the triangle cap was reached
            let v = if pt.self_intersect_skipped { "null".to_string() } else { pt.self_intersections.to_string() };
            f.push(format!("\"self_intersections\": {}", v));
        }
        if pt.has_size_table {
            let rows: Vec<String> = size_table(r, &pt.build)
                .iter()
                .map(|row| {
                    let mut s = format!(
                        "{{\"unit\": \"{}\", \"factor\": {}, \"size_mm\": {}",
                        json_escape(&row.unit),
                        jnum(row.factor),
                        jvec(&row.size_mm)
                    );
                    if pt.has_build {
                        s.push_str(&format!(", \"fits\": {}", tf(row.fits)));
                    }
                    s.push('}');
                    s
                })
                .collect();
            f.push(format!("\"size_table\": [{}]", rows.join(", ")));
        }
    }
    if let Some(q) = quality {
        if q.measured == 0 {
            f.push("\"quality\": null".to_string()); // no triangle to measure
        } else {
            f.push(format!(
                "\"quality\": {{\"triangles\": {}, \"min_edge\": {}, \"max_edge\": {}, \"min_angle_deg\": {}, \"sliver_deg\": {}, \"slivers\": {}}}",
                q.measured,
                jnum(q.min_edge),
                jnum(q.max_edge),
                jnum(q.min_angle_deg),
                jnum(q.sliver_deg),
                q.slivers
            ));
        }
    }
    let d = all_defects(r, print);
    let quoted: Vec<String> = d.iter().map(|s| format!("\"{}\"", json_escape(s))).collect();
    f.push(format!("\"pass\": {}", tf(d.is_empty())));
    f.push(format!("\"defects\": [{}]", quoted.join(", ")));
    format!("{{{}}}", f.join(", "))
}

/// One row of `--table`. A row with an error shows it in the last column.
#[derive(Clone, Debug)]
pub struct TableRow {
    pub name: String,
    pub format: String,
    pub result: Result<Report, String>,
}

/// Header line, one aligned line per row, then "N files: P pass, F fail, U unreadable".
pub fn format_table(rows: &[TableRow]) -> String {
    let mut cells: Vec<Vec<String>> = vec![["name", "format", "triangles", "shells", "watertight", "defects"]
        .iter()
        .map(|s| s.to_string())
        .collect()];
    let (mut pass, mut fail, mut unreadable) = (0, 0, 0);
    for row in rows {
        match &row.result {
            Err(e) => {
                unreadable += 1;
                let mut c = vec![row.name.clone()];
                c.extend(["-", "-", "-", "-"].iter().map(|s| s.to_string()));
                c.push(format!("error: {}", e));
                cells.push(c);
            }
            Ok(r) => {
                let d = r.defects();
                if d.is_empty() {
                    pass += 1;
                } else {
                    fail += 1;
                }
                cells.push(vec![
                    row.name.clone(),
                    row.format.clone(),
                    r.triangles.to_string(),
                    r.shells.to_string(),
                    yes_no(r.watertight).to_string(),
                    if d.is_empty() { "none".to_string() } else { d.join(", ") },
                ]);
            }
        }
    }
    // Each column takes the width of its longest cell, plus two spaces.
    let mut width = [0usize; 6];
    for c in cells.iter() {
        for (k, cell) in c.iter().enumerate() {
            width[k] = width[k].max(cell.len());
        }
    }
    let mut out = String::new();
    for c in cells.iter() {
        for k in 0..5 {
            // Pad by bytes, as the original does.
            let mut cell = c[k].clone();
            while cell.len() < width[k] + 2 {
                cell.push(' ');
            }
            out.push_str(&cell);
        }
        out.push_str(&c[5]);
        out.push('\n');
    }
    out.push_str(&format!("{} files: {} pass, {} fail, {} unreadable\n", rows.len(), pass, fail, unreadable));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze::analyze;
    use crate::mesh::{make_cube, make_cube_with_hole, make_two_cubes};
    use crate::printability::{build_fit, overhang};
    use crate::props::properties;
    use crate::quality::triangle_quality;

    #[test]
    fn json_escapes_quotes_backslashes_and_controls() {
        let r = analyze(&make_cube_with_hole(10.0), 1e-6, false);
        let j = format_json(&r, "C:\\models\\say \"hi\".stl", "binary", None, None, None);
        assert!(j.contains("\"file\": \"C:\\\\models\\\\say \\\"hi\\\".stl\""));
        assert!(j.contains("\"open_edges\": 4"));
        assert!(j.contains("\"pass\": false"));
        assert!(j.contains("\"defects\": [\"open edges\"]"));
        assert!(j.starts_with('{') && j.ends_with('}'));
        assert_eq!(json_escape("a\tb\u{1}"), "a\\tb\\u0001");
    }

    #[test]
    fn text_report_of_a_clean_cube() {
        let t = format_text(&analyze(&make_cube(10.0), 1e-6, false), "cube.stl", "memory", None, None, None);
        assert!(t.contains("Watertight:            yes"));
        assert!(t.contains("Result:                PASS"));
        assert!(t.contains("Size:                  10 x 10 x 10"));
    }

    #[test]
    fn extra_blocks_in_text_and_json() {
        let m = make_two_cubes(10.0);
        let r = analyze(&m, 1e-6, false);
        assert!(!format_text(&r, "a.stl", "binary", None, None, None).contains("Shells"));
        let p = properties(&m, &r);
        let mut pt = Printability::new();
        overhang(&m, 45.0, &mut pt);
        build_fit(&r, &[25.0, 25.0, 25.0], &mut pt);
        let j = format_json(&r, "a.stl", "binary", Some(&p), Some(&pt), None);
        assert!(j.contains("\"shells\": 2, "));
        assert!(j.contains("\"center_of_mass\": [15, 5, 15], \"center_of_mass_basis\": \"volume\""));
        assert!(j.contains("\"overhang_area\": 100, \"overhang_faces\": 2"));
        assert!(j.contains("\"fits_build_volume\": false, \"fits_build_volume_rotated\": false"));
        assert!(j.contains("\"defects\": [\"exceeds build volume\"]"));
    }

    #[test]
    fn size_table_and_quality_json() {
        let cube = make_cube(10.0);
        let r = analyze(&cube, 1e-6, false);
        let mut p = Printability::new();
        p.has_size_table = true;
        let j = format_json(&r, "c.stl", "memory", None, Some(&p), None);
        assert!(j.contains("{\"unit\": \"in\", \"factor\": 25.4, \"size_mm\": [254, 254, 254]}"));
        assert!(!j.contains("\"fits\""));
        build_fit(&r, &[300.0, 300.0, 300.0], &mut p);
        let j = format_json(&r, "c.stl", "memory", None, Some(&p), None);
        assert!(j.contains("\"size_mm\": [10000, 10000, 10000], \"fits\": false}"));

        let q = triangle_quality(&cube, 1e-6, 1.0);
        let j = format_json(&r, "c.stl", "memory", None, None, Some(&q));
        assert!(j.contains("\"quality\": {\"triangles\": 12, \"min_edge\": 10, \"max_edge\": 14.1421356, \"min_angle_deg\": 45, \"sliver_deg\": 1, \"slivers\": 0}, "));
        let t = format_text(&r, "c.stl", "memory", None, None, Some(&q));
        assert!(t.contains("  Edge length min/max:   10 / 14.1421356\n"));
    }

    #[test]
    fn empty_table_has_header_and_summary() {
        assert_eq!(
            format_table(&[]),
            "name  format  triangles  shells  watertight  defects\n0 files: 0 pass, 0 fail, 0 unreadable\n"
        );
    }
}
