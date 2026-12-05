//! Triangle quality: edge lengths, minimum angle, and sliver count.

use crate::analyze::{is_degenerate, Welder};
use crate::geom::{dot, sub};
use crate::mesh::Mesh;

#[derive(Clone, Debug, PartialEq)]
pub struct Quality {
    pub sliver_deg: f64,
    /// Triangles that are not degenerate.
    pub measured: usize,
    pub min_edge: f64,
    pub max_edge: f64,
    pub min_angle_deg: f64,
    pub slivers: usize,
}

/// Measure the triangles that are not degenerate (same rule as the checks).
/// Angles come from the law of cosines. A sliver has a minimum angle below `sliver_deg`.
pub fn triangle_quality(mesh: &Mesh, weld_tol: f64, sliver_deg: f64) -> Quality {
    let mut q = Quality { sliver_deg, measured: 0, min_edge: 0.0, max_edge: 0.0, min_angle_deg: 0.0, slivers: 0 };
    let deg = 180.0 / std::f64::consts::PI;
    let mut weld = Welder::new(weld_tol);
    for t in mesh.tris.iter() {
        let f = weld.face(t);
        if is_degenerate(t, &f) {
            continue;
        }
        // Side k is opposite corner k.
        let mut len = [0.0; 3];
        for k in 0..3 {
            let e = sub(&t.v[(k + 2) % 3], &t.v[(k + 1) % 3]);
            len[k] = dot(&e, &e).sqrt();
        }
        let mut min_angle: f64 = 180.0;
        for k in 0..3 {
            let (a, b, c) = (len[k], len[(k + 1) % 3], len[(k + 2) % 3]);
            let raw = (b * b + c * c - a * a) / (2.0 * b * c);
            let cosv = f64::max(-1.0, f64::min(1.0, raw));
            min_angle = min_angle.min(cosv.acos() * deg);
        }
        let lo = len[0].min(len[1].min(len[2]));
        let hi = len[0].max(len[1].max(len[2]));
        if q.measured == 0 {
            q.min_edge = lo;
            q.max_edge = hi;
            q.min_angle_deg = min_angle;
        } else {
            q.min_edge = q.min_edge.min(lo);
            q.max_edge = q.max_edge.max(hi);
            q.min_angle_deg = q.min_angle_deg.min(min_angle);
        }
        q.measured += 1;
        if min_angle < sliver_deg {
            q.slivers += 1;
        }
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{make_cube, Triangle};

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-6 * (1.0 + b.abs())
    }

    #[test]
    fn cube_triangles_are_right_isosceles() {
        let q = triangle_quality(&make_cube(10.0), 1e-6, 1.0);
        assert_eq!((q.measured, q.slivers), (12, 0));
        assert!(approx(q.min_angle_deg, 45.0));
        assert!(approx(q.min_edge, 10.0) && approx(q.max_edge, 200.0_f64.sqrt()));
    }

    #[test]
    fn slivers_fire_below_the_threshold() {
        let mut sl = make_cube(10.0);
        sl.tris.push(Triangle::new([0.0, 0.0, 20.0], [10.0, 0.0, 20.0], [5.0, 0.01, 20.0]));
        let q = triangle_quality(&sl, 1e-6, 1.0);
        assert_eq!((q.measured, q.slivers), (13, 1));
        assert!(approx(q.min_angle_deg, (0.01_f64 / 5.0).atan().to_degrees()));
        assert_eq!(triangle_quality(&sl, 1e-6, 0.1).slivers, 0);
        assert_eq!(triangle_quality(&sl, 1e-6, 50.0).slivers, 13);
    }

    #[test]
    fn degenerate_triangles_are_left_out() {
        let mut dg = make_cube(10.0);
        dg.tris.push(Triangle::new([0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]));
        dg.tris.push(Triangle::new([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [2.0, 2.0, 2.0]));
        assert_eq!(triangle_quality(&dg, 1e-6, 1.0).measured, 12);
        assert_eq!(triangle_quality(&Mesh::new(), 1e-6, 1.0).measured, 0);
    }
}
