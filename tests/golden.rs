// Golden tests: run the port on the inputs in golden/<case>/ and compare with the output of the
// original (see golden/README.md for where each expected file comes from).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Outcome {
    code: i32,
    stdout: String,
    stderr: String,
}

fn case_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("golden").join(name)
}

/// Text with CRLF turned into LF, so a checkout with either line end compares the same.
fn norm(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn read_lines(path: &Path) -> Vec<String> {
    let text = fs::read_to_string(path).unwrap_or_default();
    norm(&text).lines().filter(|l| !l.is_empty()).map(|l| l.to_string()).collect()
}

fn run_case(name: &str) -> Outcome {
    let dir = case_dir(name);
    let args = read_lines(&dir.join("args.txt"));
    let out = Command::new(env!("CARGO_BIN_EXE_stl-inspect"))
        .args(&args)
        .current_dir(&dir)
        .output()
        .expect("run stl-inspect");
    Outcome {
        code: out.status.code().unwrap_or(-1),
        stdout: norm(&String::from_utf8_lossy(&out.stdout)),
        stderr: norm(&String::from_utf8_lossy(&out.stderr)),
    }
}

/// Each wanted line must be a whole line of `text`, in the same order.
fn assert_lines_in_order(text: &str, wanted: &[String], what: &str) {
    let have: Vec<&str> = text.lines().collect();
    let mut at = 0;
    for w in wanted {
        match have[at..].iter().position(|h| *h == w.as_str()) {
            Some(p) => at += p + 1,
            None => panic!("{}: line not found in order: {:?}\n--- output ---\n{}", what, w, text),
        }
    }
}

fn check_case(name: &str) {
    let dir = case_dir(name);
    let got = run_case(name);
    let want_code: i32 = fs::read_to_string(dir.join("exit_code.txt"))
        .expect("exit_code.txt")
        .trim()
        .parse()
        .expect("exit code number");
    assert_eq!(
        got.code, want_code,
        "{}: exit code\n--- stdout ---\n{}\n--- stderr ---\n{}",
        name, got.stdout, got.stderr
    );
    let full = dir.join("expected.txt");
    if full.exists() {
        let want = norm(&fs::read_to_string(&full).expect("expected.txt"));
        assert_eq!(got.stdout, want, "{}: stdout differs from the golden file", name);
    }
    let lines = dir.join("expected_lines.txt");
    if lines.exists() {
        assert_lines_in_order(&got.stdout, &read_lines(&lines), name);
    }
    let err_lines = dir.join("expected_stderr_lines.txt");
    if err_lines.exists() {
        assert_lines_in_order(&got.stderr, &read_lines(&err_lines), name);
    }
}

#[test]
fn golden_flipped_face_text() {
    check_case("flipped_face_text");
}

#[test]
fn golden_two_cubes_props() {
    check_case("two_cubes_props");
}

#[test]
fn golden_table_missing() {
    check_case("table_missing");
}

#[test]
fn golden_size_table_cube() {
    check_case("size_table_cube");
}

#[test]
fn golden_quality_pyramid() {
    check_case("quality_pyramid");
}

#[test]
fn golden_weld_near_merge() {
    check_case("weld_near_merge");
}

#[test]
fn golden_weld_near_overflow() {
    check_case("weld_near_overflow");
}

#[test]
fn golden_two_cubes_input_matches_generator() {
    let path = case_dir("two_cubes_props").join("demo-out").join("two_cubes.stl");
    let want = fs::read(path).expect("golden two_cubes.stl");
    let got = stl_inspect::mesh::to_binary_stl(&stl_inspect::mesh::make_two_cubes(10.0));
    assert_eq!(got.len(), 84 + 50 * 24);
    assert!(got == want, "the port's two-cubes generator does not write the golden bytes");
}
