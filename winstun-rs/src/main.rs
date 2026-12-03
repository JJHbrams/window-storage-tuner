//! WinSTun — fast, hardlink-aware disk usage analyzer for Windows.
//!
//! Scans a directory tree in parallel and writes a self-contained interactive
//! sunburst HTML report, plus optional Markdown (LLM-ready) and JSON exports.

mod output;
mod scan;

use output::{fill, fmt_size, text, thousands, Lang};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "\
WinSTun {VERSION} — fast, hardlink-aware disk usage analyzer for Windows

USAGE:
    winstun [PATH] [OPTIONS]

ARGS:
    PATH                  Directory to analyze (default: current directory)

OPTIONS:
    -d, --depth <N>       Depth of the interactive tree (default: 4).
                          Deeper folders are still counted, just not drawn.
    -o, --output <FILE>   HTML output path
                          (default: .\\winstun-reports\\<name>_<YYYYMMDD_HHMM>.html)
    -r, --report          Also write a Markdown report for LLM analysis (.md)
    -j, --json            Also write the raw directory tree as JSON (.json)
        --no-browser      Do not open the report in the browser
        --no-dedup        Count every hardlink separately (default: count once)
        --threads <N>     Worker threads (default: all logical CPUs)
        --lang <en|ko>    Report/console language (default: Windows UI language)
        --scan-json <FILE>
                          Write only the raw scan result (tree + stats) and exit
    -q, --quiet           No progress output
    -V, --version         Print version
    -h, --help            Print this help

EXAMPLES:
    winstun C:\\Users\\me
    winstun D:\\ --depth 5 --report --json --no-browser
    winstun . -o C:\\reports\\here.html
";

struct Args {
    path: Option<String>,
    depth: u32,
    output: Option<String>,
    report: bool,
    json: bool,
    no_browser: bool,
    dedup: bool,
    threads: usize,
    lang: Option<Lang>,
    scan_json: Option<String>,
    quiet: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        path: None,
        depth: 4,
        output: None,
        report: false,
        json: false,
        no_browser: false,
        dedup: true,
        threads: 0,
        lang: None,
        scan_json: None,
        quiet: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "-d" | "--depth" => {
                a.depth = value(&arg)?.parse().map_err(|_| "--depth must be a number".to_string())?
            }
            "-o" | "--output" => a.output = Some(value(&arg)?),
            "-r" | "--report" => a.report = true,
            "-j" | "--json" => a.json = true,
            "--no-browser" => a.no_browser = true,
            "--no-dedup" => a.dedup = false,
            "--threads" => {
                a.threads = value(&arg)?.parse().map_err(|_| "--threads must be a number".to_string())?
            }
            "--lang" => {
                let v = value(&arg)?;
                a.lang = Some(Lang::parse(&v).ok_or_else(|| format!("unknown language: {v} (use en or ko)"))?)
            }
            "--scan-json" => a.scan_json = Some(value(&arg)?),
            "-q" | "--quiet" => a.quiet = true,
            "-V" | "--version" => {
                println!("winstun {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "-h" | "--help" | "/?" => {
                print!("{}", HELP.replace("{VERSION}", env!("CARGO_PKG_VERSION")));
                std::process::exit(0);
            }
            s if s.starts_with('-') && s.len() > 1 => return Err(format!("unknown option: {s}")),
            _ if a.path.is_none() => a.path = Some(arg),
            _ => return Err(format!("unexpected argument: {arg}")),
        }
    }
    Ok(a)
}

/// Local time as (`YYYYMMDD_HHMM`, `YYYY-MM-DD HH:MM`).
fn local_stamp() -> (String, String) {
    let st = unsafe {
        let mut st = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
        st
    };
    (
        format!("{:04}{:02}{:02}_{:02}{:02}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute),
        format!("{:04}-{:02}-{:02} {:02}:{:02}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute),
    )
}

/// Absolute path without `\\?\`, trailing backslash trimmed (except drive roots).
fn normalize_root(p: &str) -> Result<String, String> {
    let abs = std::path::absolute(p).map_err(|e| format!("{p}: {e}"))?;
    if !abs.is_dir() {
        return Err(format!("'{}' is not a directory", abs.display()));
    }
    let mut s = abs.to_string_lossy().into_owned();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        s = rest.to_string();
    }
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    // "C:" (drive-relative) -> "C:\"
    if s.len() == 2 && s.ends_with(':') {
        s.push('\\');
    }
    Ok(s)
}

fn default_stem(root: &str, stamp: &str) -> String {
    let name = Path::new(root)
        .file_name()
        .map(|n| n.to_string_lossy().replace(' ', "_"))
        .unwrap_or_else(|| {
            // Drive root: "C:\" -> "C_drive"
            root.chars().next().filter(|c| c.is_ascii_alphabetic()).map(|c| format!("{c}_drive")).unwrap_or_else(|| "root".into())
        });
    format!("{name}_{stamp}")
}

fn open_in_browser(path: &Path) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    const SW_SHOWNORMAL: i32 = 1;
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let verb = wide("open");
    let file = wide(&path.to_string_lossy());
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

/// True when this process owns its console alone, i.e. it was started by
/// double-clicking or drag-and-drop in Explorer and the window would vanish on exit.
fn owns_console() -> bool {
    let mut ids = [0u32; 4];
    let n = unsafe { windows_sys::Win32::System::Console::GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) };
    n == 1
}

fn pause_if_explorer() {
    if owns_console() {
        eprint!("\nPress Enter to close...");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

fn write_file(path: &Path, contents: &str) -> Result<(), String> {
    std::fs::write(path, contents).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let lang = args.lang.unwrap_or_else(Lang::detect);
    let t = text(lang);
    let root = normalize_root(args.path.as_deref().unwrap_or("."))?;
    let opts = scan::Options {
        max_depth: args.depth,
        dedup: args.dedup,
        threads: args.threads,
        progress: !args.quiet,
    };

    // Raw scan mode (used by the legacy Python front-end).
    if let Some(out) = &args.scan_json {
        let res = scan::scan(&root, &opts);
        let json = serde_json::to_string(&res).map_err(|e| e.to_string())?;
        return write_file(Path::new(out), &json);
    }

    let (stamp, now) = local_stamp();
    let out_html: PathBuf = match &args.output {
        Some(o) => std::path::absolute(o).map_err(|e| e.to_string())?,
        None => std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join("winstun-reports")
            .join(format!("{}.html", default_stem(&root, &stamp))),
    };
    if let Some(parent) = out_html.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }

    if !args.quiet {
        println!();
        println!("  {}  {root}", t.c_path);
        println!("  {}  {}", t.c_depth, args.depth);
        println!("  {}  {}", t.c_out, out_html.parent().map(|p| p.display().to_string()).unwrap_or_default());
        println!();
    }

    let res = scan::scan(&root, &opts);

    if !args.quiet {
        println!(
            "  {} {} {} {} {:.1}s",
            t.c_done,
            thousands(res.count),
            t.c_items,
            t.c_took,
            res.elapsed
        );
        println!("  {}  {}  ({} {})", t.c_size, fmt_size(res.tree.size), t.c_alloc, fmt_size(res.alloc_total));
        if res.hardlinks_skipped > 0 {
            println!("  {}", fill(t.c_hardlinks, &[&thousands(res.hardlinks_skipped)]));
        }
        if res.reparse_skipped > 0 {
            println!("  {}", fill(t.c_reparse, &[&thousands(res.reparse_skipped)]));
        }
        if res.errors > 0 {
            println!("  {}", fill(t.c_errors, &[&thousands(res.errors)]));
        }
        println!();
    }

    write_file(&out_html, &output::build_html(&res, &root, lang))?;
    if !args.quiet {
        println!("  [HTML]    {}", out_html.display());
    }
    if args.report {
        let p = out_html.with_extension("md");
        write_file(&p, &output::build_report(&res, &root, lang, &now))?;
        if !args.quiet {
            println!("  [Report]  {}", p.display());
        }
    }
    if args.json {
        let p = out_html.with_extension("json");
        write_file(&p, &output::build_json(&res))?;
        if !args.quiet {
            println!("  [JSON]    {}", p.display());
        }
    }
    if !args.quiet {
        println!();
    }
    if !args.no_browser {
        open_in_browser(&out_html);
    }
    Ok(())
}

fn main() -> ExitCode {
    let code = match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            eprintln!("Run `winstun --help` for usage.");
            ExitCode::FAILURE
        }
    };
    pause_if_explorer();
    code
}
