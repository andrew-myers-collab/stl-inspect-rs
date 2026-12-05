// CLI tests: exit codes and output lines of the binary, as in the CTest checks of the original.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Outcome {
    code: i32,
    stdout: String,
    stderr: String,
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[&str]) -> Outcome {
    let out = Command::new(env!("CARGO_BIN_EXE_stl-inspect"))
        .args(args)
        .current_dir(root())
        .output()
        .expect("run stl-inspect");
    Outcome {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        stderr: String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"),
    }
}

/// A fresh scratch folder for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stl-inspect-rs-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch folder");
    dir
}

// ---------- input errors: exit 2 ----------

#[test]
fn missing_file_exits_2() {
    let o = run(&["samples/no_such_file.stl"]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("error: samples/no_such_file.stl: cannot open file"), "{}", o.stderr);
}

#[test]
fn empty_file_exits_2() {
    let dir = scratch("empty");
    let path = dir.join("empty.stl");
    fs::write(&path, b"").unwrap();
    let o = run(&[path.to_str().unwrap()]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("not an STL file"), "{}", o.stderr);
}

#[test]
fn bad_option_values_exit_2() {
    let o = run(&["--weld", "-1", "samples/cube.stl"]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("--weld needs a positive number"));
    assert_eq!(run(&["--build-volume", "5x5", "samples/cube.stl"]).code, 2);
    assert_eq!(run(&["--overhang", "91", "samples/cube.stl"]).code, 2);
}

#[test]
fn unknown_option_exits_2() {
    let o = run(&["--frobnicate", "samples/cube.stl"]);
    assert_eq!(o.code, 2);
    assert!(o.stderr.contains("error: unknown option '--frobnicate'"));
    assert!(o.stderr.contains("usage:"));
}

#[test]
fn option_rules_exit_2() {
    assert_eq!(run(&["--props-clean", "samples/cube.stl"]).code, 2);
    assert_eq!(run(&["--weld-near", "samples/cube.stl"]).code, 2);
    assert_eq!(run(&["--sliver-deg", "5", "samples/cube.stl"]).code, 2);
    assert_eq!(run(&["--size-table"]).code, 2);
    assert_eq!(run(&["--table", "--json", "samples/cube.stl"]).code, 2);
    assert_eq!(run(&[]).code, 2);
}

// ---------- checks ----------

#[test]
fn clean_cube_exits_0() {
    let o = run(&["samples/cube.stl"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("  Result:                PASS\n"));
}

#[test]
fn mixed_defects_json_exits_1_with_all_counts() {
    let o = run(&["--json", "samples/mixed_defects.stl"]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.starts_with("{\"files\": [\n  {\"file\": \"samples/mixed_defects.stl\", \"format\": \"ascii\", "));
    for part in [
        "\"triangles\": 15, ",
        "\"unique_vertices\": 10, ",
        "\"edges\": 20, ",
        "\"surface_area\": 700, ",
        "\"degenerate_triangles\": 1, ",
        "\"duplicate_triangles\": 1, ",
        "\"open_edges\": 2, ",
        "\"nonmanifold_edges\": 1, ",
        "\"pass\": false, ",
        "\"defects\": [\"degenerate triangles\", \"duplicate triangles\", \"open edges\", \"non-manifold edges\"]}",
    ] {
        assert!(o.stdout.contains(part), "missing {}\n{}", part, o.stdout);
    }
    assert!(o.stdout.ends_with("}\n]}\n"));
}

#[test]
fn json_keeps_an_error_row_and_exits_2() {
    let o = run(&["--json", "samples/cube.stl", "missing.stl"]);
    assert_eq!(o.code, 2);
    assert!(o.stdout.contains("\"pass\": true, \"defects\": []},\n"));
    assert!(o.stdout.contains("  {\"file\": \"missing.stl\", \"error\": \"cannot open file\"}\n]}\n"));
}

#[test]
fn build_volume_fails_when_too_small() {
    assert_eq!(run(&["--build-volume", "220x220x250", "samples/cube.stl"]).code, 0);
    let o = run(&["--build-volume", "5x5x5", "samples/cube.stl"]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.contains("FAIL (exceeds build volume)"));
}

#[test]
fn self_intersections_fail_and_cap_skips() {
    let o = run(&["--self-intersect", "samples/overlap_cubes.obj"]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.contains("FAIL (self-intersections)"));
    assert_eq!(run(&["samples/overlap_cubes.obj"]).code, 0);
    let cube = run(&["--self-intersect", "samples/cube.stl"]);
    assert!(cube.stdout.contains("  Self-intersections:    0\n"));
    let cap = run(&["--self-intersect", "5", "samples/overlap_cubes.obj"]);
    assert_eq!(cap.code, 0);
    assert!(cap.stdout.contains("  Self-intersections:    skipped (5 triangles cap)\n"));
    let j = run(&["--json", "--self-intersect", "samples/overlap_cubes.obj"]);
    assert!(j.stdout.contains("\"self_intersections\": "));
    assert!(!j.stdout.contains("\"self_intersections\": 0, "));
}

#[test]
fn props_on_the_obj_pyramid() {
    let o = run(&["--props", "samples/pyramid.obj"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("File: samples/pyramid.obj (obj)\n"));
    assert!(o.stdout.contains("  Center of mass:        5 5 1.5 (volume)\n"), "{}", o.stdout);
    let c = run(&["--json", "--props", "--props-clean", "samples/mixed_defects.stl"]);
    assert_eq!(c.code, 1);
    assert!(c.stdout.contains("\"props_clean\": true, "));
}

#[test]
fn quality_sliver_threshold() {
    let o = run(&["--quality", "--sliver-deg", "50", "samples/cube.stl"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("  Sliver triangles:      12 (min angle below 50 deg)\n"));
    let j = run(&["--json", "--quality", "samples/cube.stl"]);
    assert!(j.stdout.contains("\"quality\": {\"triangles\": 12, "));
}

#[test]
fn size_table_json_and_exit() {
    let o = run(&["--json", "--size-table", "samples/cube.stl"]);
    assert_eq!(o.code, 0);
    assert!(o.stdout.contains("\"size_table\": [{\"unit\": \"mm\", \"factor\": 1, \"size_mm\": [10, 10, 10]}, "));
}

#[test]
fn weld_near_off_splits_the_corner() {
    let o = run(&["--weld", "0.01", "samples/near_split.stl"]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.contains("  Unique vertices:       9\n"));
}

#[test]
fn table_exit_codes() {
    assert_eq!(run(&["--table", "samples/cube.stl", "samples/pyramid.obj"]).code, 0);
    let o = run(&["--table", "samples/cube.stl", "samples/cube_hole.stl", "samples/flipped_face.stl"]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.ends_with("3 files: 1 pass, 2 fail, 0 unreadable\n"));
    assert_eq!(run(&["--table", "samples/cube_hole.stl", "samples/no_such_file.stl"]).code, 2);
}

// ---------- generate and demo ----------

#[test]
fn generate_writes_a_mesh_that_reads_back() {
    let dir = scratch("generate");
    let path = dir.join("hole.stl");
    let p = path.to_str().unwrap();
    let g = run(&["--generate", "cube-hole", p, "--ascii", "--size", "20"]);
    assert_eq!(g.code, 0);
    assert_eq!(g.stdout, format!("wrote {} (cube-hole, 10 triangles, ascii)\n", p));
    let o = run(&[p]);
    assert_eq!(o.code, 1);
    assert!(o.stdout.contains("  Size:                  20 x 20 x 20\n"));
    assert!(o.stdout.contains("FAIL (open edges)"));
    assert_eq!(run(&["--generate", "sphere", p]).code, 2);
}

#[test]
fn demo_exits_0_and_prints_the_summary() {
    let dir = scratch("demo");
    let d = dir.to_str().unwrap();
    let o = run(&["demo", d]);
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.ends_with("Demo OK: cube passed, cube-hole and flipped-face failed as expected.\n"));
    assert!(o.stdout.contains("cube.stl (binary)\n"));
    assert!(o.stdout.contains("flipped-face.stl (ascii)\n"));
    assert!(o.stdout.contains("FAIL (orientation conflicts, inverted faces)"));
    assert_eq!(run(&["--demo", d]).code, 0);
    assert_eq!(run(&["demo", d, "extra"]).code, 2);
}
