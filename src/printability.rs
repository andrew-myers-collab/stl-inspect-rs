//! Printability reports: overhang, build volume, self-intersections, and the unit size table.

use crate::analyze::{is_degenerate, Report, Welder};
use crate::geom::{cross, dot, sub, Vec3};
use crate::mesh::{Mesh, Triangle};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq)]
pub struct Printability {
    pub has_overhang: bool,
    pub overhang_deg: f64,
    pub overhang_area: f64,
    pub overhang_faces: usize,
    pub has_build: bool,
    pub build: Vec3,
    /// Fits with the mesh as placed.
    pub fits: bool,
    /// Fits after the axes are swapped in 90 degree steps.
    pub fits_rotated: bool,
    pub has_self_intersect: bool,
    /// The mesh has more triangles than the cap.
    pub self_intersect_skipped: bool,
    pub self_intersect_cap: usize,
    pub self_intersections: usize,
    /// Print the size table rows; the fit marks use `build` when `has_build` is set.
    pub has_size_table: bool,
}

impl Printability {
    pub fn new() -> Printability {
        Printability {
            has_overhang: false,
            overhang_deg: 45.0,
            overhang_area: 0.0,
            overhang_faces: 0,
            has_build: false,
            build: [0.0; 3],
            fits: false,
            fits_rotated: false,
            has_self_intersect: false,
            self_intersect_skipped: false,
            self_intersect_cap: 0,
            self_intersections: 0,
            has_size_table: false,
        }
    }

    fn too_big(&self) -> bool {
        self.has_build && !self.fits
    }

    fn self_crossing(&self) -> bool {
        self.has_self_intersect && !self.self_intersect_skipped && self.self_intersections > 0
    }

    /// Defects that the printability checks add after the mesh defects.
    pub fn defects(&self) -> Vec<String> {
        let mut d = Vec::new();
        if self.too_big() {
            d.push("exceeds build volume".to_string());
        }
        if self.self_crossing() {
            d.push("self-intersections".to_string());
        }
        d
    }
}

impl Default for Printability {
    fn default() -> Printability {
        Printability::new()
    }
}

/// True when the mesh does not fit the build volume, or has self-intersections (when checked).
pub fn extra_defect(print: Option<&Printability>) -> bool {
    match print {
        Some(p) => !p.defects().is_empty(),
        None => false,
    }
}

/// Area of faces that face down more steeply than `max_angle_deg` from vertical
/// (unit normal z below -sin(angle)). Faces that touch only the lowest z (the bed) do not count.
pub fn overhang(mesh: &Mesh, max_angle_deg: f64, p: &mut Printability) {
    p.has_overhang = true;
    p.overhang_deg = max_angle_deg;
    p.overhang_area = 0.0;
    p.overhang_faces = 0;
    if mesh.tris.is_empty() {
        return;
    }
    let mut zmin = mesh.tris[0].v[0][2];
    let mut zmax = zmin;
    for t in mesh.tris.iter() {
        for v in t.v.iter() {
            zmin = zmin.min(v[2]);
            zmax = zmax.max(v[2]);
        }
    }
    let bed = zmin + 1e-6 * (1.0 + (zmax - zmin));
    let limit = -(max_angle_deg * std::f64::consts::PI / 180.0).sin();
    for t in mesh.tris.iter() {
        let n = cross(&sub(&t.v[1], &t.v[0]), &sub(&t.v[2], &t.v[0]));
        let len = dot(&n, &n).sqrt();
        if len == 0.0 {
            continue;
        }
        let top = t.v[0][2].max(t.v[1][2].max(t.v[2][2]));
        if top <= bed {
            continue; // the face sits on the bed
        }
        if n[2] / len < limit {
            p.overhang_area += 0.5 * len;
            p.overhang_faces += 1;
        }
    }
}

fn sorted3(v: &Vec3) -> Vec3 {
    let mut s = *v;
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    s
}

/// The bounding box must fit in `build` as placed; also report a fit after 90 degree turns.
pub fn build_fit(r: &Report, build: &Vec3, p: &mut Printability) {
    p.has_build = true;
    p.build = *build;
    let size = sub(&r.bbox_max, &r.bbox_min);
    p.fits = size[0] <= build[0] && size[1] <= build[1] && size[2] <= build[2];
    let s = sorted3(&size);
    let b = sorted3(build);
    p.fits_rotated = s[0] <= b[0] && s[1] <= b[1] && s[2] <= b[2];
}

// ---------- self-intersection ----------

/// Segment p -> q against triangle (a, b, c), Moller-Trumbore. True only when the segment
/// crosses the inside of the triangle: 0 < t < 1 and strict barycentric bounds.
/// The tolerance is relative to the edge lengths. Parallel and coplanar segments do not count.
fn segment_crosses(p: &Vec3, q: &Vec3, a: &Vec3, b: &Vec3, c: &Vec3) -> bool {
    let eps = 1e-9;
    let d = sub(q, p);
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let h = cross(&d, &e2);
    let det = dot(&e1, &h);
    let scale = (dot(&d, &d) * dot(&e1, &e1) * dot(&e2, &e2)).sqrt();
    if det.abs() <= eps * scale {
        return false;
    }
    let inv = 1.0 / det;
    let s = sub(p, a);
    let u = inv * dot(&s, &h);
    if u <= eps || u >= 1.0 - eps {
        return false;
    }
    let qv = cross(&s, &e1);
    let v = inv * dot(&d, &qv);
    if v <= eps || u + v >= 1.0 - eps {
        return false;
    }
    let t = inv * dot(&e2, &qv);
    t > eps && t < 1.0 - eps
}

/// True when an edge of triangle x crosses the inside of triangle y.
fn edge_crosses(x: &Triangle, y: &Triangle) -> bool {
    (0..3).any(|k| segment_crosses(&x.v[k], &x.v[(k + 1) % 3], &y.v[0], &y.v[1], &y.v[2]))
}

/// Count triangle pairs (i < j) with overlapping boxes and no shared welded vertex where an edge
/// of one crosses the inside of the other. Returns None (skipped) above `max_tris` triangles.
pub fn count_self_intersections(mesh: &Mesh, weld_tol: f64, max_tris: usize) -> Option<usize> {
    if mesh.tris.len() > max_tris {
        return None;
    }
    let mut weld = Welder::new(weld_tol);
    let mut keep: Vec<(Triangle, [usize; 3], Vec3, Vec3)> = Vec::new();
    for t in mesh.tris.iter() {
        let f = weld.face(t);
        if is_degenerate(t, &f) {
            continue;
        }
        let mut lo = t.v[0];
        let mut hi = t.v[0];
        for p in t.v.iter() {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        keep.push((*t, f, lo, hi));
    }
    let mut count = 0;
    for i in 0..keep.len() {
        for j in (i + 1)..keep.len() {
            let (x, fx, lox, hix) = &keep[i];
            let (y, fy, loy, hiy) = &keep[j];
            if (0..3).any(|k| hix[k] < loy[k] || hiy[k] < lox[k]) {
                continue; // boxes apart
            }
            if fx.iter().any(|a| fy.contains(a)) {
                continue; // neighbors and duplicates share a vertex
            }
            if edge_crosses(x, y) || edge_crosses(y, x) {
                count += 1; // count the pair once
            }
        }
    }
    Some(count)
}

pub fn self_intersect(mesh: &Mesh, weld_tol: f64, max_tris: usize, p: &mut Printability) {
    p.has_self_intersect = true;
    p.self_intersect_cap = max_tris;
    match count_self_intersections(mesh, weld_tol, max_tris) {
        Some(n) => {
            p.self_intersect_skipped = false;
            p.self_intersections = n;
        }
        None => {
            p.self_intersect_skipped = true;
            p.self_intersections = 0;
        }
    }
}

// ---------- units ----------

fn unit_mm(u: &str) -> Option<f64> {
    match u {
        "mm" => Some(1.0),
        "cm" => Some(10.0),
        "m" => Some(1000.0),
        "in" => Some(25.4),
        "ft" => Some(304.8),
        _ => None,
    }
}

/// Scale factor from one unit to another. Units: mm, cm, m, in, ft.
pub fn unit_factor(from: &str, to: &str) -> Option<f64> {
    Some(unit_mm(from)? / unit_mm(to)?)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SizeRow {
    /// The unit the file is assumed to use.
    pub unit: String,
    pub factor: f64,
    pub size_mm: Vec3,
    pub fits: bool,
}

/// Bounding box size in mm if the file unit is mm, cm, m, in or ft (in that order).
pub fn size_table(r: &Report, build: &Vec3) -> Vec<SizeRow> {
    let size = sub(&r.bbox_max, &r.bbox_min);
    ["mm", "cm", "m", "in", "ft"]
        .iter()
        .map(|u| {
            let factor = unit_factor(u, "mm").unwrap_or(1.0);
            let size_mm = [size[0] * factor, size[1] * factor, size[2] * factor];
            let fits = size_mm[0] <= build[0] && size_mm[1] <= build[1] && size_mm[2] <= build[2];
            SizeRow { unit: u.to_string(), factor, size_mm, fits }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze::analyze;
    use crate::mesh::{make_cube, make_two_cubes, read_mesh};

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-6 * (1.0 + b.abs())
    }

    fn moved(mut m: Mesh, dx: f64, dy: f64, dz: f64) -> Mesh {
        for t in m.tris.iter_mut() {
            for p in t.v.iter_mut() {
                *p = [p[0] + dx, p[1] + dy, p[2] + dz];
            }
        }
        m
    }

    fn joined(mut a: Mesh, b: Mesh) -> Mesh {
        a.tris.extend(b.tris);
        a
    }

    #[test]
    fn overhang_counts_only_faces_off_the_bed() {
        let mut p = Printability::new();
        overhang(&make_cube(10.0), 45.0, &mut p);
        assert_eq!(p.overhang_faces, 0);
        overhang(&make_two_cubes(10.0), 45.0, &mut p);
        assert_eq!(p.overhang_faces, 2);
        assert!(approx(p.overhang_area, 100.0));
        overhang(&make_two_cubes(10.0), 90.0, &mut p);
        assert_eq!(p.overhang_faces, 0);

        // Unit normal (0.8, 0, -0.6): 53.13 deg from vertical, area 2.5.
        let mut slope = Mesh::new();
        slope.tris.push(Triangle::new([0.0, 0.0, 5.0], [0.0, 1.0, 5.0], [3.0, 0.0, 9.0]));
        overhang(&slope, 45.0, &mut p);
        assert_eq!(p.overhang_faces, 0);
        overhang(&slope, 30.0, &mut p);
        assert_eq!(p.overhang_faces, 1);
        assert!(approx(p.overhang_area, 2.5));
    }

    #[test]
    fn build_volume_fits_as_placed_or_rotated() {
        let cube = analyze(&make_cube(10.0), 1e-6, false);
        let mut p = Printability::new();
        build_fit(&cube, &[10.0, 10.0, 10.0], &mut p);
        assert!(p.fits && p.fits_rotated && !extra_defect(Some(&p)));
        build_fit(&cube, &[9.0, 20.0, 20.0], &mut p);
        assert!(!p.fits && !p.fits_rotated && extra_defect(Some(&p)));

        let mut slab = make_cube(1.0);
        for t in slab.tris.iter_mut() {
            for v in t.v.iter_mut() {
                *v = [v[0] * 20.0, v[1] * 10.0, v[2] * 4.0];
            }
        }
        build_fit(&analyze(&slab, 1e-6, false), &[5.0, 25.0, 15.0], &mut p);
        assert!(!p.fits && p.fits_rotated);
        assert!(!extra_defect(None));
    }

    #[test]
    fn self_intersections_fire_only_on_crossing_shells() {
        assert_eq!(count_self_intersections(&make_cube(10.0), 1e-6, 5000), Some(0));
        assert_eq!(count_self_intersections(&make_two_cubes(10.0), 1e-6, 5000), Some(0));
        let ov = joined(make_cube(10.0), moved(make_cube(10.0), 4.0, 3.0, 5.0));
        assert!(analyze(&ov, 1e-6, false).pass());
        assert!(count_self_intersections(&ov, 1e-6, 5000).unwrap_or(0) >= 1);
        assert_eq!(count_self_intersections(&ov, 1e-6, 23), None);
        assert!(count_self_intersections(&ov, 1e-6, 24).unwrap_or(0) >= 1);

        let touch = joined(make_cube(10.0), moved(make_cube(10.0), 10.0, 3.0, 0.0));
        assert_eq!(count_self_intersections(&touch, 1e-6, 5000), Some(0));

        let path = format!("{}/samples/overlap_cubes.obj", env!("CARGO_MANIFEST_DIR"));
        let obj = read_mesh(&path).unwrap();
        assert_eq!(obj.tris.len(), 24);
        assert!(count_self_intersections(&obj, 1e-6, 5000).unwrap_or(0) >= 1);
    }

    #[test]
    fn units_and_size_table() {
        assert!(approx(unit_factor("in", "mm").unwrap(), 25.4));
        assert!(approx(unit_factor("ft", "in").unwrap(), 12.0));
        assert!(unit_factor("in", "furlong").is_none());
        let rows = size_table(&analyze(&make_cube(10.0), 1e-6, false), &[300.0, 300.0, 300.0]);
        let units: Vec<&str> = rows.iter().map(|r| r.unit.as_str()).collect();
        assert_eq!(units, vec!["mm", "cm", "m", "in", "ft"]);
        let fits: Vec<bool> = rows.iter().map(|r| r.fits).collect();
        assert_eq!(fits, vec![true, true, false, true, false]);
        assert!(approx(rows[3].size_mm[0], 254.0));
    }
}
