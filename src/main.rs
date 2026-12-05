use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = String::new();
    let mut err = String::new();
    let code = stl_inspect::cli::run(&args, &mut out, &mut err);
    // Ignore write errors (for example a closed pipe); the exit code still tells the result.
    let _ = std::io::stdout().write_all(out.as_bytes());
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().write_all(err.as_bytes());
    std::process::exit(code);
}
