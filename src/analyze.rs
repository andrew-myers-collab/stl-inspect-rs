//! The mesh checks: vertex weld, geometry sums, and the topology defects.

use crate::geom::{cross, dot, sub, Vec3};
use crate::mesh::{Mesh, Triangle};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const DEFAULT_WELD: f64 = 1e-6;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub triangles: usize,
    pub unique_vertices: usize,
    pub edges: usize,
    pub bbox_min: Vec3,
    pub bbox_max: Vec3,
    pub surface_area: f64,
    pub signed_volume: f64,
    pub degenerate: usize,
    pub duplicate: usize,
    pub open_edges: usize,
    pub nonmanifold_edges: usize,
    /// Shared edges that both faces walk in the same direction.
    pub orientation_conflicts: usize,
    pub inverted_faces: usize,
    pub inside_out: bool,
    /// Stored normals that point against the winding normal.
    pub normal_mismatch: usize,
    pub watertight: bool,
    /// Groups of kept faces joined by shared edges.
    pub shells: usize,
}

impl Report {
    /// Defect names in the fixed report order. Empty means the mesh passes.
    pub fn defects(&self) -> Vec<String> {
        let checks = [
            (self.triangles == 0, "empty mesh"),
            (self.degenerate > 0, "degenerate triangles"),
            (self.duplicate > 0, "duplicate triangles"),
            (self.open_edges > 0, "open edges"),
            (self.nonmanifold_edges > 0, "non-manifold edges"),
            (self.orientation_conflicts > 0, "orientation conflicts"),
            (self.inverted_faces > 0, "inverted faces"),
            (self.inside_out, "mesh inside out"),
            (self.normal_mismatch > 0, "stored normals disagree with winding"),
        ];
        checks.iter().filter(|c| c.0).map(|c| c.1.to_string()).collect()
    }

    pub fn pass(&self) -> bool {
        self.defects().is_empty()
    }
}

fn cell_key(p: &Vec3, tol: f64) -> [i64; 3] {
    // f64::round rounds half away from zero, as llround does.
    [(p[0] / tol).round() as i64, (p[1] / tol).round() as i64, (p[2] / tol).round() as i64]
}

/// Snaps points to a grid of size `tol` and gives each grid cell one id, in first-use order.
pub struct Welder {
    pub tol: f64,
    pub ids: BTreeMap<[i64; 3], usize>,
}

impl Welder {
    pub fn new(tol: f64) -> Welder {
        Welder { tol: if tol > 0.0 { tol } else { DEFAULT_WELD }, ids: BTreeMap::new() }
    }

    pub fn id(&mut self, p: &Vec3) -> usize {
        let key = cell_key(p, self.tol);
        let next = self.ids.len();
        *self.ids.entry(key).or_insert(next)
    }

    pub fn count(&self) -> usize {
        self.ids.len()
    }

    pub fn face(&mut self, t: &Triangle) -> [usize; 3] {
        let a = self.id(&t.v[0]);
        let b = self.id(&t.v[1]);
        let c = self.id(&t.v[2]);
        [a, b, c]
    }
}

/// Same rule in every check: two corners weld together, or the area is almost zero.
pub fn is_degenerate(t: &Triangle, f: &[usize; 3]) -> bool {
    let e1 = sub(&t.v[1], &t.v[0]);
    let e2 = sub(&t.v[2], &t.v[0]);
    let e3 = sub(&t.v[2], &t.v[1]);
    let c = cross(&e1, &e2);
    let len = dot(&c, &c).sqrt();
    let max_edge_sq = dot(&e1, &e1).max(dot(&e2, &e2).max(dot(&e3, &e3)));
    f[0] == f[1] || f[1] == f[2] || f[0] == f[2] || len <= 1e-12 * max_edge_sq
}

pub fn tet_volume(t: &Triangle) -> f64 {
    dot(&t.v[0], &cross(&t.v[1], &t.v[2])) / 6.0
}

/// Union-find root with path halving.
fn root(parent: &mut Vec<usize>, start: usize) -> usize {
    let mut x = start;
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// True when every coordinate divided by the weld size is below 1e18, so a cell key and its
/// neighbor keys fit in 64 bits.
pub fn weld_grid_ok(mesh: &Mesh, weld_tol: f64) -> bool {
    let tol = if weld_tol > 0.0 { weld_tol } else { DEFAULT_WELD };
    mesh.tris
        .iter()
        .all(|t| t.v.iter().all(|p| p.iter().all(|x| (x / tol).abs() < 1e18)))
}

/// Fill the welder with every cell in first-use order, then join two cells (the same or one of
/// the 26 neighbors) when their first points are at most `tol` apart. Returns cell id -> merged
/// vertex id (numbered in first-use order) and the merged vertex count.
fn near_merge(mesh: &Mesh, weld: &mut Welder) -> (Vec<usize>, usize) {
    let mut pos: Vec<Vec3> = Vec::new(); // first point of each cell
    for t in mesh.tris.iter() {
        for p in t.v.iter() {
            let before = weld.count();
            if weld.id(p) == before {
                pos.push(*p);
            }
        }
    }
    let n = pos.len();
    let mut parent: Vec<usize> = (0..n).collect();
    let tol_sq = weld.tol * weld.tol;
    for (key, &a) in weld.ids.iter() {
        for dx in -1i64..=1 {
            for dy in -1i64..=1 {
                for dz in -1i64..=1 {
                    let k = [key[0] + dx, key[1] + dy, key[2] + dz];
                    let b = match weld.ids.get(&k) {
                        Some(&b) if b > a => b, // look at each pair once
                        _ => continue,
                    };
                    let d = sub(&pos[a], &pos[b]);
                    if dot(&d, &d) <= tol_sq {
                        let ra = root(&mut parent, a);
                        let rb = root(&mut parent, b);
                        parent[rb] = ra;
                    }
                }
            }
        }
    }
    let mut number = vec![n; n]; // n marks a root without a number
    let mut out = vec![0usize; n];
    let mut count = 0;
    for i in 0..n {
        let rt = root(&mut parent, i);
        if number[rt] == n {
            number[rt] = count;
            count += 1;
        }
        out[i] = number[rt];
    }
    (out, count)
}

/// Check a mesh. `weld_near` also merges close points across grid lines (skipped when
/// `weld_grid_ok` is false).
pub fn analyze(mesh: &Mesh, weld_tol: f64, weld_near: bool) -> Report {
    let mut r = Report { triangles: mesh.tris.len(), ..Report::default() };
    if mesh.tris.is_empty() {
        return r;
    }
    let mut weld = Welder::new(weld_tol);
    r.bbox_min = mesh.tris[0].v[0];
    r.bbox_max = mesh.tris[0].v[0];

    let mut merged: Vec<usize> = Vec::new(); // cell id -> merged vertex id (weld_near only)
    let mut merged_count = 0;
    if weld_near && weld_grid_ok(mesh, weld.tol) {
        let (m, c) = near_merge(mesh, &mut weld);
        merged = m;
        merged_count = c;
    }

    let mut seen: BTreeSet<[usize; 3]> = BTreeSet::new(); // sorted vertex ids of kept faces
    let mut faces: Vec<[usize; 3]> = Vec::new(); // oriented vertex ids of kept faces
    for t in mesh.tris.iter() {
        for p in t.v.iter() {
            for k in 0..3 {
                r.bbox_min[k] = r.bbox_min[k].min(p[k]);
                r.bbox_max[k] = r.bbox_max[k].max(p[k]);
            }
        }
        let c = cross(&sub(&t.v[1], &t.v[0]), &sub(&t.v[2], &t.v[0]));
        r.surface_area += 0.5 * dot(&c, &c).sqrt();
        r.signed_volume += tet_volume(t);

        let mut f = weld.face(t);
        if !merged.is_empty() {
            f = [merged[f[0]], merged[f[1]], merged[f[2]]];
        }
        if is_degenerate(t, &f) {
            r.degenerate += 1; // degenerate faces stay out of the topology checks
            continue;
        }
        if dot(&t.normal, &t.normal) > 0.0 && dot(&t.normal, &c) < 0.0 {
            r.normal_mismatch += 1;
        }
        let mut key = f;
        key.sort();
        if !seen.insert(key) {
            r.duplicate += 1; // only the first copy goes into the topology checks
            continue;
        }
        faces.push(f);
    }
    r.unique_vertices = if merged.is_empty() { weld.count() } else { merged_count };

    // Each undirected edge with its uses: (face, the face walks it from the lower id).
    let mut edges: BTreeMap<(usize, usize), Vec<(usize, bool)>> = BTreeMap::new();
    for (fi, f) in faces.iter().enumerate() {
        for j in 0..3 {
            let a = f[j];
            let b = f[(j + 1) % 3];
            edges.entry((a.min(b), a.max(b))).or_insert_with(Vec::new).push((fi, a < b));
        }
    }
    r.edges = edges.len();

    // Shells: join the faces on each edge, then count the roots.
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    for uses in edges.values() {
        for k in 1..uses.len() {
            let ra = root(&mut parent, uses[0].0);
            let rb = root(&mut parent, uses[k].0);
            parent[rb] = ra;
        }
    }
    for i in 0..faces.len() {
        if root(&mut parent, i) == i {
            r.shells += 1;
        }
    }

    // Neighbors across 2-face edges; `same` means both faces walk the edge the same way.
    let mut adj: Vec<Vec<(usize, bool)>> = vec![Vec::new(); faces.len()];
    for uses in edges.values() {
        if uses.len() == 1 {
            r.open_edges += 1;
        } else if uses.len() > 2 {
            r.nonmanifold_edges += 1;
        } else {
            let same = uses[0].1 == uses[1].1;
            if same {
                r.orientation_conflicts += 1;
            }
            adj[uses[0].0].push((uses[1].0, same));
            adj[uses[1].0].push((uses[0].0, same));
        }
    }

    // Walk each patch breadth first and flag each face against the first face.
    // The smaller group in each patch counts as inverted.
    let mut flip: Vec<Option<usize>> = vec![None; faces.len()];
    for s in 0..faces.len() {
        if flip[s].is_some() {
            continue;
        }
        let mut count = [1usize, 0usize];
        flip[s] = Some(0);
        let mut queue: VecDeque<usize> = VecDeque::new();
        queue.push_back(s);
        while let Some(f) = queue.pop_front() {
            let ff = flip[f].unwrap_or(0);
            for &(nb, same) in adj[f].iter() {
                if flip[nb].is_some() {
                    continue;
                }
                let g = if same { 1 - ff } else { ff };
                flip[nb] = Some(g);
                count[g] += 1;
                queue.push_back(nb);
            }
        }
        r.inverted_faces += count[0].min(count[1]);
    }

    r.watertight = !faces.is_empty() && r.open_edges == 0 && r.nonmanifold_edges == 0;
    // A closed, consistent mesh with negative volume has every normal pointing inward.
    if r.watertight && r.orientation_conflicts == 0 && r.signed_volume < 0.0 {
        r.inside_out = true;
        r.inverted_faces = faces.len();
    }
    r
}

/// Remove degenerate and duplicate faces with the same rules as `analyze`. Nothing else changes.
pub fn drop_bad_faces(mesh: &Mesh, weld_tol: f64) -> Mesh {
    let mut weld = Welder::new(weld_tol);
    let mut seen: BTreeSet<[usize; 3]> = BTreeSet::new();
    let mut out = Mesh { tris: Vec::new(), format: mesh.format.clone() };
    for t in mesh.tris.iter() {
        let f = weld.face(t);
        if is_degenerate(t, &f) {
            continue;
        }
        let mut key = f;
        key.sort();
        if seen.insert(key) {
            out.tris.push(*t);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{make_cube, make_cube_with_hole, make_flipped_face, make_two_cubes};

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-6 * (1.0 + b.abs())
    }

    fn check(m: &Mesh) -> Report {
        analyze(m, DEFAULT_WELD, false)
    }

    #[test]
    fn clean_cube_passes() {
        let r = check(&make_cube(10.0));
        assert_eq!((r.triangles, r.unique_vertices, r.edges), (12, 8, 18));
        assert!(approx(r.surface_area, 600.0) && approx(r.signed_volume, 1000.0));
        assert!(r.watertight && r.pass());
        assert_eq!(r.shells, 1);
    }

    #[test]
    fn open_edges_fire_on_the_cube_with_a_hole() {
        let r = check(&make_cube_with_hole(10.0));
        assert_eq!((r.triangles, r.edges, r.open_edges, r.nonmanifold_edges), (10, 17, 4, 0));
        assert!(!r.watertight);
        assert_eq!(r.defects(), vec!["open edges".to_string()]);
    }

    #[test]
    fn orientation_conflicts_and_inverted_faces_fire_on_a_flipped_face() {
        let r = check(&make_flipped_face(10.0));
        assert!(r.watertight && !r.inside_out);
        assert_eq!((r.orientation_conflicts, r.inverted_faces, r.normal_mismatch), (4, 2, 0));
        assert!(approx(r.signed_volume, 1000.0 / 3.0));
    }

    #[test]
    fn inside_out_fires_on_a_reversed_cube() {
        let mut m = make_cube(10.0);
        for t in m.tris.iter_mut() {
            *t = Triangle::new(t.v[0], t.v[2], t.v[1]);
        }
        let r = check(&m);
        assert!(r.watertight && r.inside_out);
        assert_eq!((r.orientation_conflicts, r.inverted_faces), (0, 12));
        assert!(r.defects().contains(&"mesh inside out".to_string()));
    }

    #[test]
    fn degenerate_triangles_fire_and_stay_out_of_edges() {
        let mut m = make_cube(10.0);
        m.tris.push(Triangle::new([0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]));
        m.tris.push(Triangle::new([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [2.0, 2.0, 2.0]));
        let r = check(&m);
        assert_eq!((r.degenerate, r.open_edges), (2, 0));
        assert!(r.watertight && !r.pass());
    }

    #[test]
    fn duplicate_triangles_fire_in_any_vertex_order() {
        let mut m = make_cube(10.0);
        let t = m.tris[0];
        m.tris.push(t);
        m.tris.push(Triangle::new(t.v[1], t.v[2], t.v[0]));
        let r = check(&m);
        assert_eq!((r.duplicate, r.nonmanifold_edges), (2, 0));
        assert!(approx(r.surface_area, 700.0) && !r.pass());
    }

    #[test]
    fn nonmanifold_edge_fires_on_a_fin() {
        let mut m = make_cube(10.0);
        m.tris.push(Triangle::new([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [5.0, -10.0, 0.0]));
        let r = check(&m);
        assert_eq!((r.nonmanifold_edges, r.open_edges), (1, 2));
        assert!(!r.watertight);
    }

    #[test]
    fn normal_mismatch_fires_on_a_reversed_stored_normal() {
        let mut m = make_cube(10.0);
        let n = m.tris[0].normal;
        m.tris[0].normal = [-n[0], -n[1], -n[2]];
        let r = check(&m);
        assert_eq!((r.normal_mismatch, r.inverted_faces), (1, 0));
        assert_eq!(r.defects(), vec!["stored normals disagree with winding".to_string()]);
    }

    #[test]
    fn weld_tolerance_decides_what_is_one_vertex() {
        let mut m = make_cube(10.0);
        m.tris[0].v[0][0] += 1e-9;
        assert!(analyze(&m, 1e-6, false).watertight);
        let fine = analyze(&m, 1e-12, false);
        assert!(fine.open_edges > 0 && !fine.watertight);
    }

    #[test]
    fn empty_mesh_fails() {
        let r = check(&Mesh::new());
        assert_eq!((r.triangles, r.shells), (0, 0));
        assert_eq!(r.defects(), vec!["empty mesh".to_string()]);
    }

    #[test]
    fn shells_count_separate_parts() {
        assert_eq!(check(&make_two_cubes(10.0)).shells, 2);
        let mut m = make_two_cubes(10.0);
        m.tris.push(Triangle::new([50.0, 50.0, 50.0], [51.0, 50.0, 50.0], [50.0, 51.0, 50.0]));
        assert_eq!(check(&m).shells, 3);
    }

    #[test]
    fn weld_near_merges_across_grid_lines() {
        let mut m = make_cube(10.0);
        m.tris[0].v[0] = [-0.009, 0.0, 0.0];
        let off = analyze(&m, 0.01, false);
        assert_eq!(off.unique_vertices, 9);
        assert!(!off.watertight);
        let on = analyze(&m, 0.01, true);
        assert_eq!(on.unique_vertices, 8);
        assert!(on.watertight && on.pass());

        // A chain 0, 0.9 T, 1.8 T joins through the middle point.
        let mut chain = Mesh::new();
        chain.tris.push(Triangle::new([0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [0.0, 5.0, 0.0]));
        chain.tris.push(Triangle::new([0.009, 0.0, 0.0], [5.0, 0.0, 3.0], [0.0, 5.0, 3.0]));
        chain.tris.push(Triangle::new([0.018, 0.0, 0.0], [5.0, 0.0, 6.0], [0.0, 5.0, 6.0]));
        assert_eq!(analyze(&chain, 0.01, false).unique_vertices, 9);
        assert_eq!(analyze(&chain, 0.01, true).unique_vertices, 7);

        // Points more than T apart stay apart.
        let mut apart = make_cube(10.0);
        apart.tris[0].v[0] = [-0.011, 0.0, 0.0];
        assert_eq!(analyze(&apart, 0.01, true).unique_vertices, 9);
    }

    #[test]
    fn weld_grid_overflow_check() {
        let cube = make_cube(10.0);
        assert!(weld_grid_ok(&cube, 1e-6));
        assert!(weld_grid_ok(&Mesh::new(), 1e-6));
        let mut huge = Mesh::new();
        huge.tris.push(Triangle::new([0.0, 0.0, 0.0], [1e16, 0.0, 0.0], [0.0, 1e16, 0.0]));
        assert!(!weld_grid_ok(&huge, 0.001));
        assert!(weld_grid_ok(&huge, 1.0));
        assert_eq!(analyze(&huge, 1.0, true).unique_vertices, 3);
    }

    #[test]
    fn drop_bad_faces_keeps_the_first_copy() {
        let mut m = make_cube(10.0);
        m.tris.push(m.tris[0]);
        m.tris.push(Triangle::new([0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]));
        let clean = drop_bad_faces(&m, 1e-6);
        assert_eq!(clean.tris.len(), 12);
        assert!(check(&clean).pass());
    }
}
