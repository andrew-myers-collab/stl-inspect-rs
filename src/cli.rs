//! Command line: option parsing and the commands. Output goes into two strings so that
//! tests can call `run` directly; `main.rs` prints them.

use crate::analyze::{analyze, drop_bad_faces, weld_grid_ok, DEFAULT_WELD};
use crate::geom::Vec3;
use crate::mesh::{make_named, read_mesh, read_stl, write_stl};
use crate::printability::{build_fit, extra_defect, overhang, self_intersect, Printability};
use crate::props::properties;
use crate::quality::triangle_quality;
use crate::report::{format_json, format_table, format_text, json_escape, TableRow};
use std::path::Path;

pub const USAGE: &str = "usage:
  stl-inspect [--json] [--weld TOL] [--props [--props-clean]] [--overhang DEG] [--build-volume XxYxZ]
              [--self-intersect [N]] [--weld-near] [--size-table] [--quality [--sliver-deg D]] FILE...
                                                 check mesh files
  stl-inspect --table [--weld TOL [--weld-near]] FILE...
                                                 one summary line per file
  stl-inspect --generate KIND OUT.stl [--ascii] [--size S]
                                                 write a synthetic mesh
  stl-inspect --demo [DIR]                       generate and check all kinds
  stl-inspect demo [DIR]                         the same as --demo
FILE: .stl (binary or ASCII) or .obj (Wavefront)
KIND: cube | cube-hole | flipped-face | two-cubes
exit code: 0 = no defects, 1 = defects found, 2 = usage or read error
";

const GRID_ERROR: &str = "coordinates too large for the weld grid (--weld-near)";

fn usage_error(err: &mut String, msg: &str) -> i32 {
    err.push_str(&format!("error: {}\n{}", msg, USAGE));
    2
}

fn file_error(err: &mut String, path: &str, msg: &str) -> i32 {
    err.push_str(&format!("error: {}: {}\n", path, msg));
    2
}

fn to_double(s: &str) -> Option<f64> {
    s.parse::<f64>().ok()
}

/// "220x220x250" -> [220, 220, 250]. All three must be positive.
fn to_box(s: &str) -> Option<Vec3> {
    let parts: Vec<&str> = s.splitn(3, |c: char| c == 'x' || c == 'X').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut b = [0.0; 3];
    for k in 0..3 {
        match to_double(parts[k]) {
            Some(v) if v > 0.0 => b[k] = v,
            _ => return None,
        }
    }
    Some(b)
}

/// "64" -> 64. Digits only, at most 9 of them, so the value cannot overflow.
fn to_count(s: &str) -> Option<usize> {
    if s.is_empty() || s.len() > 9 || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse::<usize>().ok()
}

/// Options of the check and table commands.
struct CheckOpts {
    json: bool,
    props: bool,
    props_clean: bool,
    overhang: Option<f64>,
    build: Option<Vec3>,
    self_cap: Option<usize>,
    tol: f64,
    weld_set: bool,
    weld_near: bool,
    size_table: bool,
    quality: bool,
    sliver_deg: Option<f64>,
    table: bool,
    files: Vec<String>,
}

fn parse_check(args: &[String]) -> Result<CheckOpts, String> {
    let mut o = CheckOpts {
        json: false,
        props: false,
        props_clean: false,
        overhang: None,
        build: None,
        self_cap: None,
        tol: DEFAULT_WELD,
        weld_set: false,
        weld_near: false,
        size_table: false,
        quality: false,
        sliver_deg: None,
        table: false,
        files: Vec::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let next: Option<&str> = args.get(i + 1).map(|s| s.as_str());
        match a {
            "--json" => o.json = true,
            "--weld-near" => o.weld_near = true,
            "--size-table" => o.size_table = true,
            "--quality" => o.quality = true,
            "--table" => o.table = true,
            "--props" => o.props = true,
            "--props-clean" => o.props_clean = true,
            "--sliver-deg" => match next.and_then(to_double) {
                Some(d) if d > 0.0 && d <= 60.0 => {
                    o.sliver_deg = Some(d);
                    i += 1;
                }
                _ => return Err("--sliver-deg needs an angle above 0 and up to 60".to_string()),
            },
            "--self-intersect" => {
                let mut cap: usize = o.self_cap.unwrap_or(5000);
                // The optional N is the next argument when it is all digits.
                if let Some(n) = next.and_then(to_count) {
                    if n == 0 {
                        return Err("--self-intersect N must be 1 or more".to_string());
                    }
                    cap = n;
                    i += 1;
                }
                o.self_cap = Some(cap);
            }
            "--weld" => match next.and_then(to_double) {
                Some(t) if t > 0.0 => {
                    o.tol = t;
                    o.weld_set = true;
                    i += 1;
                }
                _ => return Err("--weld needs a positive number".to_string()),
            },
            "--overhang" => match next.and_then(to_double) {
                Some(d) if d >= 0.0 && d <= 90.0 => {
                    o.overhang = Some(d);
                    i += 1;
                }
                _ => return Err("--overhang needs an angle from 0 to 90".to_string()),
            },
            "--build-volume" => match next.and_then(to_box) {
                Some(b) => {
                    o.build = Some(b);
                    i += 1;
                }
                None => return Err("--build-volume needs XxYxZ, e.g. 220x220x250".to_string()),
            },
            _ => {
                if a.len() > 1 && a.starts_with('-') {
                    return Err(format!("unknown option '{}'", a));
                }
                o.files.push(a.to_string());
            }
        }
        i += 1;
    }
    if o.props_clean && !o.props {
        return Err("--props-clean needs --props".to_string());
    }
    if o.weld_near && !o.weld_set {
        return Err("--weld-near needs --weld TOL".to_string());
    }
    if o.sliver_deg.is_some() && !o.quality {
        return Err("--sliver-deg needs --quality".to_string());
    }
    let extras = o.json
        || o.props
        || o.overhang.is_some()
        || o.build.is_some()
        || o.self_cap.is_some()
        || o.size_table
        || o.quality;
    if o.table && extras {
        return Err("--table takes only --weld and --weld-near".to_string());
    }
    if o.files.is_empty() {
        return Err("no input files".to_string());
    }
    Ok(o)
}

/// Read a mesh for the check commands; with --weld-near the coordinates must fit the grid.
fn load(path: &str, o: &CheckOpts) -> Result<crate::mesh::Mesh, String> {
    let mesh = read_mesh(path)?;
    if o.weld_near && !weld_grid_ok(&mesh, o.tol) {
        return Err(GRID_ERROR.to_string());
    }
    Ok(mesh)
}

/// One line per file. Exit 2 when a file cannot be read, else 1 when a file has defects, else 0.
fn run_table(o: &CheckOpts, out: &mut String) -> i32 {
    let mut rows: Vec<TableRow> = Vec::new();
    for f in o.files.iter() {
        let row = match load(f, o) {
            Ok(mesh) => TableRow {
                name: f.clone(),
                format: mesh.format.clone(),
                result: Ok(analyze(&mesh, o.tol, o.weld_near)),
            },
            Err(e) => TableRow { name: f.clone(), format: "-".to_string(), result: Err(e) },
        };
        rows.push(row);
    }
    out.push_str(&format_table(&rows));
    if rows.iter().any(|r| r.result.is_err()) {
        return 2;
    }
    let defects = rows.iter().any(|r| match &r.result {
        Ok(rep) => !rep.pass(),
        Err(_) => false,
    });
    if defects {
        1
    } else {
        0
    }
}

fn run_check(o: &CheckOpts, out: &mut String, err: &mut String) -> i32 {
    let mut read_error = false;
    let mut defects = false;
    if o.json {
        out.push_str("{\"files\": [\n");
    }
    let n = o.files.len();
    for (i, f) in o.files.iter().enumerate() {
        let last = i + 1 == n;
        let sep = if last { "\n" } else { ",\n" };
        let mut mesh = match load(f, o) {
            Ok(m) => m,
            Err(e) => {
                read_error = true;
                if o.json {
                    out.push_str(&format!("  {{\"file\": \"{}\", \"error\": \"{}\"}}{}", json_escape(f), json_escape(&e), sep));
                } else {
                    err.push_str(&format!("error: {}: {}\n", f, e));
                }
                continue;
            }
        };
        if o.props_clean {
            mesh = drop_bad_faces(&mesh, o.tol); // the report and the properties use the clean mesh
        }
        let r = analyze(&mesh, o.tol, o.weld_near);
        let props = if o.props {
            let mut p = properties(&mesh, &r);
            p.clean = o.props_clean;
            Some(p)
        } else {
            None
        };
        let mut pt = Printability::new();
        if let Some(deg) = o.overhang {
            overhang(&mesh, deg, &mut pt);
        }
        if let Some(b) = o.build {
            build_fit(&r, &b, &mut pt);
        }
        if let Some(cap) = o.self_cap {
            self_intersect(&mesh, o.tol, cap, &mut pt);
        }
        pt.has_size_table = o.size_table;
        let use_print = o.overhang.is_some() || o.build.is_some() || o.self_cap.is_some() || o.size_table;
        let print = if use_print { Some(&pt) } else { None };
        let quality = if o.quality {
            Some(triangle_quality(&mesh, o.tol, o.sliver_deg.unwrap_or(1.0)))
        } else {
            None
        };
        if !r.pass() || extra_defect(print) {
            defects = true;
        }
        if o.json {
            let j = format_json(&r, f, &mesh.format, props.as_ref(), print, quality.as_ref());
            out.push_str(&format!("  {}{}", j, sep));
        } else {
            out.push_str(&format_text(&r, f, &mesh.format, props.as_ref(), print, quality.as_ref()));
            if !last {
                out.push('\n');
            }
        }
    }
    if o.json {
        out.push_str("]}\n");
    }
    if read_error {
        2
    } else if defects {
        1
    } else {
        0
    }
}

fn run_generate(args: &[String], out: &mut String, err: &mut String) -> i32 {
    let mut pos: Vec<String> = Vec::new();
    let mut ascii = false;
    let mut size = 10.0;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--ascii" {
            ascii = true;
        } else if args[i] == "--size" {
            match args.get(i + 1).and_then(|s| to_double(s)) {
                Some(v) if v > 0.0 => {
                    size = v;
                    i += 1;
                }
                _ => return usage_error(err, "--size needs a positive number"),
            }
        } else {
            pos.push(args[i].clone());
        }
        i += 1;
    }
    if pos.len() != 2 {
        return usage_error(err, "--generate needs KIND and OUT.stl");
    }
    let (kind, path) = (pos[0].as_str(), pos[1].as_str());
    let mesh = match make_named(kind, size) {
        Some(m) => m,
        None => return usage_error(err, &format!("unknown KIND '{}'", kind)),
    };
    if let Err(e) = write_stl(path, &mesh, ascii) {
        return file_error(err, path, &e);
    }
    let mode = if ascii { "ascii" } else { "binary" };
    out.push_str(&format!("wrote {} ({}, {} triangles, {})\n", path, kind, mesh.tris.len(), mode));
    0
}

/// Generate each synthetic mesh, write it, read it back, and check that the verdict is the
/// expected one.
pub fn run_demo(dir: &str, out: &mut String, err: &mut String) -> i32 {
    if let Err(e) = std::fs::create_dir_all(dir) {
        err.push_str(&format!("error: cannot create {}: {}\n", dir, e));
        return 2;
    }
    let cases = [("cube", false, true), ("cube-hole", false, false), ("flipped-face", true, false)];
    let mut all_ok = true;
    for &(kind, ascii, expect_pass) in cases.iter() {
        let path = Path::new(dir).join(format!("{}.stl", kind)).to_string_lossy().to_string();
        let mesh = match make_named(kind, 10.0) {
            Some(m) => m,
            None => return 2,
        };
        let back = match write_stl(&path, &mesh, ascii).and_then(|_| read_stl(&path)) {
            Ok(m) => m,
            Err(e) => return file_error(err, &path, &e),
        };
        let r = analyze(&back, DEFAULT_WELD, false);
        out.push_str(&format_text(&r, &path, &back.format, None, None, None));
        out.push('\n');
        if r.pass() != expect_pass {
            all_ok = false;
        }
    }
    if all_ok {
        out.push_str("Demo OK: cube passed, cube-hole and flipped-face failed as expected.\n");
        0
    } else {
        out.push_str("Demo FAILED: a verdict did not match the expected one.\n");
        1
    }
}

/// Run one command line (without the program name). Returns the exit code.
pub fn run(args: &[String], out: &mut String, err: &mut String) -> i32 {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        out.push_str(USAGE);
        return if args.is_empty() { 2 } else { 0 };
    }
    if args[0] == "--demo" || args[0] == "demo" {
        if args.len() > 2 {
            return usage_error(err, &format!("{} takes at most one DIR", args[0]));
        }
        let dir = if args.len() == 2 { args[1].as_str() } else { "demo-out" };
        return run_demo(dir, out, err);
    }
    if args[0] == "--generate" {
        return run_generate(args, out, err);
    }
    let o = match parse_check(args) {
        Ok(o) => o,
        Err(msg) => return usage_error(err, &msg),
    };
    if o.table {
        run_table(&o, out)
    } else {
        run_check(&o, out, err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn option_values_are_checked() {
        assert_eq!(to_box("220x220x250"), Some([220.0, 220.0, 250.0]));
        assert_eq!(to_box("5x5"), None);
        assert_eq!(to_box("5x0x5"), None);
        assert_eq!(to_box("1x2x3x4"), None);
        assert_eq!(to_count("64"), Some(64));
        assert_eq!(to_count("1234567890"), None);
        assert_eq!(to_count("6a"), None);
    }

    #[test]
    fn option_rules_give_usage_errors() {
        let cases = [
            (vec!["--props-clean", "a.stl"], "--props-clean needs --props"),
            (vec!["--weld-near", "a.stl"], "--weld-near needs --weld TOL"),
            (vec!["--quality", "--sliver-deg", "61", "a.stl"], "--sliver-deg needs an angle above 0 and up to 60"),
            (vec!["--sliver-deg", "5", "a.stl"], "--sliver-deg needs --quality"),
            (vec!["--table", "--json", "a.stl"], "--table takes only --weld and --weld-near"),
            (vec!["--size-table"], "no input files"),
            (vec!["--self-intersect", "0", "a.stl"], "--self-intersect N must be 1 or more"),
            (vec!["--repair", "a.stl", "b.stl"], "unknown option '--repair'"),
        ];
        for (a, msg) in cases.iter() {
            match parse_check(&args(a)) {
                Err(e) => assert_eq!(e.as_str(), *msg),
                Ok(_) => panic!("expected an error for {:?}", a),
            }
        }
    }

    #[test]
    fn no_arguments_print_usage_and_exit_2() {
        let (mut out, mut err) = (String::new(), String::new());
        assert_eq!(run(&[], &mut out, &mut err), 2);
        assert!(out.starts_with("usage:"));
        let (mut out, mut err) = (String::new(), String::new());
        assert_eq!(run(&args(&["--help"]), &mut out, &mut err), 0);
    }
}
