//! Mass properties: shells, center of mass, and principal dimensions.

use crate::analyze::{tet_volume, Report};
use crate::geom::{cross, dot, sub, Vec3};
use crate::mesh::Mesh;
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq)]
pub struct Props {
    pub shells: usize,
    pub center_of_mass: Vec3,
    /// "volume", "surface" or "none".
    pub com_basis: String,
    /// Box size along the principal axes, largest first.
    pub principal_dims: Vec3,
    /// Unit axis for each entry of `principal_dims`.
    pub principal_axes: [Vec3; 3],
    /// Set by --props-clean: computed on the mesh without bad faces.
    pub clean: bool,
}

const WORLD: [Vec3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

impl Props {
    pub fn new() -> Props {
        Props {
            shells: 0,
            center_of_mass: [0.0; 3],
            com_basis: "none".to_string(),
            principal_dims: [0.0; 3],
            principal_axes: [[0.0; 3]; 3],
            clean: false,
        }
    }
}

impl Default for Props {
    fn default() -> Props {
        Props::new()
    }
}

type Mat3 = [[f64; 3]; 3];

/// Jacobi rotations for a symmetric 3x3 matrix. Returns the eigenvectors as columns.
fn jacobi(a: &mut Mat3) -> Mat3 {
    let mut v: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _sweep in 0..50 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        let diag = a[0][0].abs() + a[1][1].abs() + a[2][2].abs();
        if off <= 1e-15 * diag {
            return v;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            let apq = a[p][q];
            // Skip noise. This also keeps equal eigenvalues on the world axes.
            if apq.abs() <= 1e-12 * (a[p][p].abs() + a[q][q].abs()) {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * apq);
            let sign = if theta >= 0.0 { 1.0 } else { -1.0 };
            let t = sign / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for k in 0..3 {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = c * akp - s * akq;
                a[k][q] = s * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            for k in 0..3 {
                let (vkp, vkq) = (v[k][p], v[k][q]);
                v[k][p] = c * vkp - s * vkq;
                v[k][q] = s * vkp + c * vkq;
            }
        }
    }
    v
}

/// Size of the box around all vertices along three axes.
fn extents(mesh: &Mesh, axes: &[Vec3; 3]) -> Vec3 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for t in mesh.tris.iter() {
        for p in t.v.iter() {
            for k in 0..3 {
                let d = dot(p, &axes[k]);
                lo[k] = lo[k].min(d);
                hi[k] = hi[k].max(d);
            }
        }
    }
    [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
}

/// Center of mass from the enclosed volume when the mesh is watertight with a nonzero volume,
/// else from the surface. Principal dims from the surface covariance, unless the world box
/// is not larger.
pub fn properties(mesh: &Mesh, r: &Report) -> Props {
    let mut p = Props::new();
    p.shells = r.shells;
    if mesh.tris.is_empty() {
        return p;
    }

    let mut area = 0.0;
    let mut vol = 0.0;
    let mut area_c = [0.0; 3];
    let mut vol_c = [0.0; 3];
    let mut m2: Mat3 = [[0.0; 3]; 3]; // second moment of the surface about the origin
    for t in mesh.tris.iter() {
        let (a, b, c) = (t.v[0], t.v[1], t.v[2]);
        let n = cross(&sub(&b, &a), &sub(&c, &a));
        let ar = 0.5 * dot(&n, &n).sqrt();
        let v = tet_volume(t);
        let s = [a[0] + b[0] + c[0], a[1] + b[1] + c[1], a[2] + b[2] + c[2]];
        area += ar;
        vol += v;
        for i in 0..3 {
            area_c[i] += ar * s[i] / 3.0;
            vol_c[i] += v * s[i] / 4.0; // tetrahedron centroid: (origin + a + b + c) / 4
            for j in 0..3 {
                m2[i][j] += ar / 12.0 * (a[i] * a[j] + b[i] * b[j] + c[i] * c[j] + s[i] * s[j]);
            }
        }
    }

    if r.watertight && f64::abs(vol) > 1e-9 * f64::powf(area, 1.5) {
        p.center_of_mass = [vol_c[0] / vol, vol_c[1] / vol, vol_c[2] / vol];
        p.com_basis = "volume".to_string();
    } else if area > 0.0 {
        p.center_of_mass = [area_c[0] / area, area_c[1] / area, area_c[2] / area];
        p.com_basis = "surface".to_string();
    }

    let mut axes = WORLD;
    let mut dims = extents(mesh, &WORLD);
    if area > 0.0 {
        let ac = [area_c[0] / area, area_c[1] / area, area_c[2] / area];
        let mut cov: Mat3 = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] = m2[i][j] / area - ac[i] * ac[j];
            }
        }
        let v = jacobi(&mut cov);
        let pca: [Vec3; 3] = [
            [v[0][0], v[1][0], v[2][0]],
            [v[0][1], v[1][1], v[2][1]],
            [v[0][2], v[1][2], v[2][2]],
        ];
        let pd = extents(mesh, &pca);
        if pd[0] * pd[1] * pd[2] < dims[0] * dims[1] * dims[2] * (1.0 - 1e-9) {
            axes = pca;
            dims = pd;
        }
    }
    let mut order = [0usize, 1, 2];
    order.sort_by(|&x, &y| dims[y].partial_cmp(&dims[x]).unwrap_or(Ordering::Equal));
    for k in 0..3 {
        p.principal_dims[k] = dims[order[k]];
        p.principal_axes[k] = axes[order[k]];
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze::{analyze, drop_bad_faces};
    use crate::mesh::{make_cube, make_cube_with_hole, make_two_cubes, read_mesh, Triangle};

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-6 * (1.0 + b.abs())
    }

    fn props_of(m: &Mesh) -> Props {
        properties(m, &analyze(m, 1e-6, false))
    }

    #[test]
    fn two_cubes_turn_the_principal_box_45_degrees() {
        let p = props_of(&make_two_cubes(10.0));
        assert_eq!((p.shells, p.com_basis.as_str()), (2, "volume"));
        assert!(approx(p.center_of_mass[0], 15.0) && approx(p.center_of_mass[1], 5.0) && approx(p.center_of_mass[2], 15.0));
        let s2 = 2.0_f64.sqrt();
        assert!(approx(p.principal_dims[0], 60.0 / s2));
        assert!(approx(p.principal_dims[1], 20.0 / s2));
        assert!(approx(p.principal_dims[2], 10.0));
    }

    #[test]
    fn open_and_inside_out_and_empty_meshes() {
        let h = props_of(&make_cube_with_hole(10.0));
        assert_eq!(h.com_basis, "surface");
        assert!(approx(h.center_of_mass[2], 4.0));

        let mut inv = make_cube(10.0);
        for t in inv.tris.iter_mut() {
            *t = Triangle::new(t.v[0], t.v[2], t.v[1]);
        }
        let q = props_of(&inv);
        assert!(q.com_basis == "volume" && approx(q.center_of_mass[1], 5.0));

        let e = props_of(&Mesh::new());
        assert_eq!((e.com_basis.as_str(), e.shells), ("none", 0));
    }

    #[test]
    fn rotated_box_gives_its_own_sides() {
        let pi = std::f64::consts::PI;
        let (a, b) = (30.0 * pi / 180.0, 20.0 * pi / 180.0);
        let mut m = make_cube(1.0);
        for t in m.tris.iter_mut() {
            for p in t.v.iter_mut() {
                let q = [p[0] * 20.0, p[1] * 10.0, p[2] * 4.0];
                let r = [q[0] * a.cos() - q[1] * a.sin(), q[0] * a.sin() + q[1] * a.cos(), q[2]];
                *p = [r[0] + 5.0, r[1] * b.cos() - r[2] * b.sin() - 3.0, r[1] * b.sin() + r[2] * b.cos() + 7.0];
            }
            *t = Triangle::new(t.v[0], t.v[1], t.v[2]);
        }
        let p = props_of(&m);
        assert!(approx(p.principal_dims[0], 20.0));
        assert!(approx(p.principal_dims[1], 10.0));
        assert!(approx(p.principal_dims[2], 4.0));
    }

    #[test]
    fn clean_props_drop_the_bad_faces_of_the_sample() {
        let path = format!("{}/samples/mixed_defects.stl", env!("CARGO_MANIFEST_DIR"));
        let mixed = read_mesh(&path).unwrap();
        let p0 = props_of(&mixed);
        let clean = drop_bad_faces(&mixed, 1e-6);
        assert_eq!(clean.tris.len(), 13);
        let p1 = props_of(&clean);
        assert!(approx(p0.center_of_mass[2], 3000.0 / 700.0));
        assert!(approx(p1.center_of_mass[2], 3000.0 / 650.0));
    }
}
