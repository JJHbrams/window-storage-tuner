//! winstun-scan — parallel directory scanner for WinSTun.
//!
//! Emits the same tree shape as `analyzer.py`'s `Scanner.scan()`
//! (`{name, path, size, children}`), wrapped with run statistics:
//!
//! ```json
//! {"tree": {...}, "count": 106654, "elapsed": 1.2, "alloc_total": 9690000000,
//!  "hardlinks_skipped": 812, "reparse_skipped": 3, "errors": 0}
//! ```
//!
//! Why it is fast:
//! * Directories are listed with `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)`,
//!   which returns ~64 KB of entries per call *including each file's NTFS file ID*.
//!   Hardlink dedup therefore needs no per-file open (Python's `os.stat()` path does).
//! * Subdirectories are scanned in parallel with rayon's work-stealing pool.
//!
//! Differences from the Python scanner:
//! * Reparse points that are name surrogates (symlinks, junctions, mount points) are
//!   skipped. Python only skips true symlinks and follows junctions, which can
//!   double-count or loop.
//! * Hardlink dedup is on by default (it is nearly free here). With parallel traversal,
//!   *which* directory gets credited for a multiply-linked file is not deterministic;
//!   the total is.

use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashSet;
use std::ffi::c_void;
use std::io::Write;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FileIdBothDirectoryInfo, GetFileInformationByHandleEx, FILE_ID_BOTH_DIR_INFO,
};

const FILE_LIST_DIRECTORY: u32 = 0x0001;
const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4; // READ | WRITE | DELETE
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const ATTR_DIRECTORY: u32 = 0x10;
const ATTR_REPARSE_POINT: u32 = 0x400;
/// Reparse tags with this bit redirect to another path (symlink, junction, mount point).
const REPARSE_TAG_NAME_SURROGATE: u32 = 0x2000_0000;
const BUF_BYTES: usize = 64 * 1024;

#[derive(Serialize)]
struct Node {
    name: String,
    path: String,
    size: u64,
    children: Vec<Node>,
}

#[derive(Serialize)]
struct Output<'a> {
    tree: &'a Node,
    count: u64,
    elapsed: f64,
    alloc_total: u64,
    hardlinks_skipped: u64,
    reparse_skipped: u64,
    errors: u64,
}

/// Sharded set of NTFS file IDs already counted.
struct SeenIds {
    shards: Vec<Mutex<HashSet<u64>>>,
}

impl SeenIds {
    fn new() -> Self {
        Self { shards: (0..64).map(|_| Mutex::new(HashSet::new())).collect() }
    }
    /// Returns true the first time an ID is seen.
    fn insert(&self, id: u64) -> bool {
        let shard = (id.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize;
        self.shards[shard].lock().unwrap().insert(id)
    }
}

struct Ctx {
    max_depth: u32,
    dedup: bool,
    seen: SeenIds,
    count: AtomicU64,
    /// Sum of on-disk allocation (sparse/compressed files are smaller than `size`).
    alloc_total: AtomicU64,
    hardlinks_skipped: AtomicU64,
    reparse_skipped: AtomicU64,
    errors: AtomicU64,
}

/// Wide path for display/JSON (no `\\?\` prefix).
fn to_display(wide: &[u16]) -> String {
    String::from_utf16_lossy(wide)
}

fn join(dir: &[u16], name: &[u16]) -> Vec<u16> {
    let mut p = Vec::with_capacity(dir.len() + 1 + name.len());
    p.extend_from_slice(dir);
    if p.last() != Some(&(b'\\' as u16)) {
        p.push(b'\\' as u16);
    }
    p.extend_from_slice(name);
    p
}

/// `C:\x` -> `\\?\C:\x`, `\\srv\share` -> `\\?\UNC\srv\share`, NUL-terminated.
fn long_path(dir: &[u16]) -> Vec<u16> {
    let s = to_display(dir);
    let mut out: Vec<u16> = if s.starts_with(r"\\?\") {
        s.encode_utf16().collect()
    } else if let Some(rest) = s.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{rest}").encode_utf16().collect()
    } else {
        format!(r"\\?\{s}").encode_utf16().collect()
    };
    out.push(0);
    out
}

/// List one directory. Files are sized (and deduped) here; subdirectories are returned.
/// Returns (sum of file sizes, subdirectory names).
fn list_dir(ctx: &Ctx, dir: &[u16], buf: &mut [u64]) -> (u64, Vec<Vec<u16>>) {
    let wpath = long_path(dir);
    let h = unsafe {
        CreateFileW(
            wpath.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_ALL,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        ctx.errors.fetch_add(1, Relaxed);
        return (0, Vec::new());
    }

    let mut files_total = 0u64;
    let mut subdirs = Vec::new();
    loop {
        let ok = unsafe {
            GetFileInformationByHandleEx(
                h,
                FileIdBothDirectoryInfo,
                buf.as_mut_ptr() as *mut c_void,
                (buf.len() * 8) as u32,
            )
        };
        if ok == 0 {
            if unsafe { GetLastError() } != ERROR_NO_MORE_FILES {
                ctx.errors.fetch_add(1, Relaxed);
            }
            break;
        }
        let base = buf.as_ptr() as *const u8;
        let mut off = 0usize;
        loop {
            // SAFETY: entries are 8-byte aligned inside the buffer the kernel just filled;
            // NextEntryOffset chains them and FileNameLength bounds the name.
            let info = unsafe { &*(base.add(off) as *const FILE_ID_BOTH_DIR_INFO) };
            let name = unsafe {
                std::slice::from_raw_parts(
                    ptr::addr_of!(info.FileName) as *const u16,
                    info.FileNameLength as usize / 2,
                )
            };
            let is_dot = name == [b'.' as u16] || name == [b'.' as u16, b'.' as u16];
            if !is_dot {
                ctx.count.fetch_add(1, Relaxed);
                let attrs = info.FileAttributes;
                // For reparse points EaSize holds the reparse tag.
                let surrogate = attrs & ATTR_REPARSE_POINT != 0
                    && info.EaSize & REPARSE_TAG_NAME_SURROGATE != 0;
                if surrogate {
                    ctx.reparse_skipped.fetch_add(1, Relaxed);
                } else if attrs & ATTR_DIRECTORY != 0 {
                    subdirs.push(name.to_vec());
                } else if ctx.dedup && !ctx.seen.insert(info.FileId as u64) {
                    ctx.hardlinks_skipped.fetch_add(1, Relaxed);
                } else {
                    files_total += info.EndOfFile as u64;
                    ctx.alloc_total.fetch_add(info.AllocationSize as u64, Relaxed);
                }
            }
            if info.NextEntryOffset == 0 {
                break;
            }
            off += info.NextEntryOffset as usize;
        }
    }
    unsafe { CloseHandle(h) };
    (files_total, subdirs)
}

thread_local! {
    static BUF: std::cell::RefCell<Vec<u64>> = std::cell::RefCell::new(vec![0u64; BUF_BYTES / 8]);
}

fn list_dir_tls(ctx: &Ctx, dir: &[u16]) -> (u64, Vec<Vec<u16>>) {
    BUF.with(|b| list_dir(ctx, dir, &mut b.borrow_mut()))
}

/// Total size of a subtree without building nodes (beyond max_depth).
fn size_only(ctx: &Ctx, dir: &[u16]) -> u64 {
    let (files, subdirs) = list_dir_tls(ctx, dir);
    files + subdirs.par_iter().map(|n| size_only(ctx, &join(dir, n))).sum::<u64>()
}

fn scan(ctx: &Ctx, dir: &[u16], name: String, depth: u32) -> Node {
    let (files, subdirs) = list_dir_tls(ctx, dir);
    let mut children: Vec<Node> = subdirs
        .par_iter()
        .map(|n| {
            let p = join(dir, n);
            let child_name = to_display(n);
            if depth < ctx.max_depth {
                scan(ctx, &p, child_name, depth + 1)
            } else {
                let size = size_only(ctx, &p);
                Node { name: child_name, path: to_display(&p), size, children: Vec::new() }
            }
        })
        .filter(|c| c.size > 0)
        .collect();
    children.sort_by(|a, b| b.size.cmp(&a.size));
    let size = files + children.iter().map(|c| c.size).sum::<u64>();
    Node { name, path: to_display(dir), size, children }
}

fn usage() -> ! {
    eprintln!("usage: winstun-scan <path> [--depth N] [--no-dedup] [--threads N] [--out FILE] [--quiet]");
    std::process::exit(2);
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut root: Option<String> = None;
    let mut depth = 4u32;
    let mut dedup = true;
    let mut out: Option<String> = None;
    let mut threads = 0usize;
    let mut quiet = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--depth" | "-d" => depth = args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| usage()),
            "--threads" => threads = args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| usage()),
            "--out" | "-o" => out = Some(args.next().unwrap_or_else(|| usage())),
            "--no-dedup" => dedup = false,
            "--quiet" | "-q" => quiet = true,
            "-h" | "--help" => usage(),
            _ if root.is_none() => root = Some(a),
            _ => usage(),
        }
    }
    let root = root.unwrap_or_else(|| ".".into());
    let abs = match std::path::absolute(&root) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {root}: {e}");
            std::process::exit(1);
        }
    };
    if !abs.is_dir() {
        eprintln!("error: '{}' is not a directory", abs.display());
        std::process::exit(1);
    }
    let mut root_str = abs.to_string_lossy().into_owned();
    // Match pathlib: "C:\x\" -> "C:\x", but keep drive roots ("C:\").
    while root_str.len() > 3 && root_str.ends_with('\\') {
        root_str.pop();
    }
    if threads > 0 {
        rayon::ThreadPoolBuilder::new().num_threads(threads).build_global().ok();
    }

    let ctx = Arc::new(Ctx {
        max_depth: depth,
        dedup,
        seen: SeenIds::new(),
        count: AtomicU64::new(0),
        alloc_total: AtomicU64::new(0),
        hardlinks_skipped: AtomicU64::new(0),
        reparse_skipped: AtomicU64::new(0),
        errors: AtomicU64::new(0),
    });

    let t0 = Instant::now();
    let done = Arc::new(AtomicBool::new(false));
    let progress = (!quiet).then(|| {
        let (ctx, done) = (ctx.clone(), done.clone());
        std::thread::spawn(move || {
            while !done.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(250));
                eprint!(
                    "\r  스캔 중... {}개  ({:.0}s 경과)   ",
                    ctx.count.load(Relaxed),
                    t0.elapsed().as_secs_f64()
                );
            }
        })
    });

    let root_wide: Vec<u16> = root_str.encode_utf16().collect();
    // pathlib: Path("C:\\").name == "" -> falls back to the full path.
    let root_name = std::path::Path::new(&root_str)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root_str.clone());
    let tree = scan(&ctx, &root_wide, root_name, 0);
    let elapsed = t0.elapsed().as_secs_f64();
    done.store(true, Relaxed);
    if let Some(h) = progress {
        h.join().ok();
        eprint!("\r{:60}\r", "");
    }

    let output = Output {
        tree: &tree,
        count: ctx.count.load(Relaxed),
        elapsed,
        alloc_total: ctx.alloc_total.load(Relaxed),
        hardlinks_skipped: ctx.hardlinks_skipped.load(Relaxed),
        reparse_skipped: ctx.reparse_skipped.load(Relaxed),
        errors: ctx.errors.load(Relaxed),
    };
    let res = match &out {
        Some(path) => std::fs::File::create(path)
            .map(std::io::BufWriter::new)
            .and_then(|mut w| {
                serde_json::to_writer(&mut w, &output)?;
                w.flush()
            }),
        None => {
            let stdout = std::io::stdout();
            let mut w = std::io::BufWriter::new(stdout.lock());
            serde_json::to_writer(&mut w, &output)
                .map_err(std::io::Error::from)
                .and_then(|_| w.flush())
        }
    };
    if let Err(e) = res {
        eprintln!("error writing output: {e}");
        std::process::exit(1);
    }
}
