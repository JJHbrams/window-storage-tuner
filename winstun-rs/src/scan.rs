//! Parallel NTFS directory scanner.
//!
//! * Directories are listed with `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)`,
//!   which returns ~64 KB of entries per call *including each file's NTFS file ID*,
//!   so hardlink dedup needs no per-file open.
//! * Subdirectories are scanned in parallel with rayon's work-stealing pool.
//! * Reparse points that are name surrogates (symlinks, junctions, mount points) are
//!   not followed, so nothing is counted twice through a link.
//! * With dedup on, *which* directory is credited for a multiply-linked file depends on
//!   traversal order and is not deterministic; the total is.

use rayon::prelude::*;
use serde::Serialize;
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::c_void;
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

/// One directory. Same shape as the legacy Python scanner's output.
#[derive(Serialize)]
pub struct Node {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub children: Vec<Node>,
}

#[derive(Serialize)]
pub struct ScanResult {
    pub tree: Node,
    /// Directory entries seen (files + directories + skipped links).
    pub count: u64,
    pub elapsed: f64,
    /// Sum of on-disk allocation of counted files (sparse/compressed files are smaller).
    pub alloc_total: u64,
    pub hardlinks_skipped: u64,
    pub reparse_skipped: u64,
    /// Directories that could not be opened or listed (usually access denied).
    pub errors: u64,
}

pub struct Options {
    pub max_depth: u32,
    pub dedup: bool,
    pub threads: usize,
    pub progress: bool,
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
    alloc_total: AtomicU64,
    hardlinks_skipped: AtomicU64,
    reparse_skipped: AtomicU64,
    errors: AtomicU64,
}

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
                } else if ctx.dedup && info.FileId != 0 && !ctx.seen.insert(info.FileId as u64) {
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
    static BUF: RefCell<Vec<u64>> = RefCell::new(vec![0u64; BUF_BYTES / 8]);
}

fn list_dir_tls(ctx: &Ctx, dir: &[u16]) -> (u64, Vec<Vec<u16>>) {
    BUF.with(|b| list_dir(ctx, dir, &mut b.borrow_mut()))
}

/// Total size of a subtree without building nodes (beyond max_depth).
fn size_only(ctx: &Ctx, dir: &[u16]) -> u64 {
    let (files, subdirs) = list_dir_tls(ctx, dir);
    files + subdirs.par_iter().map(|n| size_only(ctx, &join(dir, n))).sum::<u64>()
}

fn scan_dir(ctx: &Ctx, dir: &[u16], name: String, depth: u32) -> Node {
    let (files, subdirs) = list_dir_tls(ctx, dir);
    let mut children: Vec<Node> = subdirs
        .par_iter()
        .map(|n| {
            let p = join(dir, n);
            let child_name = to_display(n);
            if depth < ctx.max_depth {
                scan_dir(ctx, &p, child_name, depth + 1)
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

/// File system name of the volume holding `path` ("NTFS", "ReFS", "exFAT", ...).
pub fn filesystem_of(path: &str) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut vol = [0u16; 1024];
    let mut fs = [0u16; 64];
    unsafe {
        if GetVolumePathNameW(wide.as_ptr(), vol.as_mut_ptr(), vol.len() as u32) == 0 {
            return None;
        }
        if GetVolumeInformationW(
            vol.as_ptr(),
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            fs.as_mut_ptr(),
            fs.len() as u32,
        ) == 0
        {
            return None;
        }
    }
    let n = fs.iter().position(|&c| c == 0).unwrap_or(fs.len());
    Some(String::from_utf16_lossy(&fs[..n]))
}

/// Scan `root` (an absolute directory path without a trailing backslash, except drive roots).
///
/// Hardlink dedup is only applied on NTFS: the 64-bit IDs in `FILE_ID_BOTH_DIR_INFO` are
/// stable and unique there, while FAT/exFAT have no hardlinks and ReFS IDs are 128-bit.
pub fn scan(root: &str, opts: &Options) -> ScanResult {
    let dedup = opts.dedup && filesystem_of(root).is_some_and(|fs| fs.eq_ignore_ascii_case("NTFS"));
    if opts.threads > 0 {
        rayon::ThreadPoolBuilder::new().num_threads(opts.threads).build_global().ok();
    }
    let ctx = Arc::new(Ctx {
        max_depth: opts.max_depth,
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
    let progress = opts.progress.then(|| {
        let (ctx, done) = (ctx.clone(), done.clone());
        std::thread::spawn(move || {
            while !done.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(250));
                eprint!(
                    "\r  scanning... {} entries  ({:.0}s)   ",
                    crate::output::thousands(ctx.count.load(Relaxed)),
                    t0.elapsed().as_secs_f64()
                );
            }
        })
    });

    let root_wide: Vec<u16> = root.encode_utf16().collect();
    // pathlib semantics: Path("C:\\").name == "" -> fall back to the full path.
    let root_name = std::path::Path::new(root)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.to_string());
    let tree = scan_dir(&ctx, &root_wide, root_name, 0);
    let elapsed = t0.elapsed().as_secs_f64();
    done.store(true, Relaxed);
    if let Some(h) = progress {
        h.join().ok();
        eprint!("\r{:60}\r", "");
    }

    ScanResult {
        tree,
        count: ctx.count.load(Relaxed),
        elapsed,
        alloc_total: ctx.alloc_total.load(Relaxed),
        hardlinks_skipped: ctx.hardlinks_skipped.load(Relaxed),
        reparse_skipped: ctx.reparse_skipped.load(Relaxed),
        errors: ctx.errors.load(Relaxed),
    }
}
