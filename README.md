<p align="center">
  <img src="assets/banner.png" alt="WinSTun — Find what's eating your disk, in seconds." width="100%">
</p>

<p align="center">
  <a href="https://github.com/JJHbrams/window-storage-tuner/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/JJHbrams/window-storage-tuner?color=f0a030"></a>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4">
  <img alt="Size" src="https://img.shields.io/badge/exe-~0.5%20MB-2ea44f">
  <img alt="Rust" src="https://img.shields.io/badge/built%20with-Rust-b7410e">
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-MIT-blue"></a>
</p>

<p align="center">
  <b>English</b> · <a href="README.ko.md">한국어</a>
</p>

---

**WinSTun** scans a folder or a whole drive, works out where the space went, and opens an interactive sunburst map in your browser. It is a single 0.5 MB exe with nothing to install, and it counts hardlinks once so the totals match what your disk really holds.

<p align="center">
  <img src="assets/screenshot.png" alt="WinSTun interactive sunburst report" width="100%">
</p>

## Why WinSTun

| | |
|---|---|
| ⚡ **Fast** | Scans 640k entries in **2.1 s** and 4.1M entries in under a minute (warm cache). Folders are listed in 64 KB batches and walked in parallel on every core. |
| 🎯 **Accurate** | Each **hardlink counts once**, so conda, pnpm and WinSxS are not double-counted. **Junctions and symlinks are not followed**, so nothing is counted twice and loops are impossible. On a 1.8 TB volume the result was within 0.05% of Windows' own used-space figure. |
| 🗺️ **Visual** | Zoomable sunburst, breadcrumb, size-ranked sidebar and tooltips, all in one self-contained HTML file. |
| 🤖 **LLM-ready** | `-r` writes a Markdown report with a top-40 table, a tree and an analysis prompt. Paste it into Claude or ChatGPT and ask what to clean up. |
| 📦 **Zero install** | One exe with the C runtime statically linked. No .NET, VC++ redist or Python needed. |
| 🌐 **Bilingual** | English and Korean, picked automatically from your Windows UI language. |

## Quick start

1. Download `winstun-<version>-x86_64-windows.zip` from **[Releases](https://github.com/JJHbrams/window-storage-tuner/releases/latest)** and unzip it.
2. Then run it one of these ways:

```powershell
# Drag a folder onto winstun.exe, or:
winstun C:\Users\me

# Whole drive, deeper tree, plus an LLM report, without opening the browser
winstun D:\ --depth 5 --report --no-browser
```

Reports are saved to `.\winstun-reports\<folder>_<YYYYMMDD_HHMM>.html` (plus `.md` and `.json` when asked).

## Options

| Flag | Default | Description |
|---|---|---|
| `PATH` | `.` | Folder or drive to analyze |
| `-d, --depth N` | `4` | Depth of the interactive tree. Deeper folders are still counted. |
| `-o, --output FILE` | auto | HTML output path |
| `-r, --report` | off | Markdown report for LLM analysis |
| `-j, --json` | off | Raw directory tree as JSON |
| `--no-browser` | off | Don't open the report |
| `--no-dedup` | off | Count every hardlink separately |
| `--threads N` | all CPUs | Worker threads. Use a lower value to stay gentle on HDDs. |
| `--lang en\|ko` | auto | Output language |
| `-q, --quiet` | off | No progress output |

## Benchmarks

Warm cache, 3 runs each, on NVMe and SATA HDD with 24 logical CPUs. The baseline is the original Python version of this tool.

| Tree | Entries | Python | Python + hardlink dedup | **WinSTun** |
|---|---:|---:|---:|---:|
| Project folder | 107k | 1.5–2.2 s | 111.8 s | **0.34 s** |
| Workspace | 806k | 34–37 s | — | **3.3 s** |
| Data HDD (whole) | 640k | 20–26 s | — | **2.1 s** |
| System SSD (whole) | 4.1M | — | — | **56 s** |

> The first scan of a spinning HDD after a reboot is limited by disk seeks (≈100 s for 640k entries). Later runs come from the OS cache.

## How it works

```mermaid
flowchart LR
    A[winstun PATH] --> B["List each folder with<br/>GetFileInformationByHandleEx<br/>(FileIdBothDirectoryInfo)"]
    B --> C{entry}
    C -->|junction / symlink| D[skip]
    C -->|folder| E[scan in parallel<br/>rayon work-stealing]
    C -->|file| F{file ID seen?}
    F -->|yes| G[hardlink, count 0]
    F -->|no| H[add size]
    E --> I[size tree]
    H --> I
    I --> J[HTML sunburst]
    I --> K[Markdown report]
    I --> L[JSON]
```

Each directory listing already includes every file's NTFS file ID, so hardlink detection costs no extra system calls. Doing the same with `os.stat()` in Python was about 300× slower.

## Documentation

- 📘 **[User manual](docs/MANUAL.md)**: reading the chart, logical vs on-disk size, hardlinks, troubleshooting (Korean)
- 📐 **[Feature specification](docs/SPEC.md)**: requirements, data formats, design decisions, verification (Korean)
- 📝 **[Changelog](CHANGELOG.md)**

## Build from source

```powershell
git clone https://github.com/JJHbrams/window-storage-tuner
cd window-storage-tuner\winstun-rs
cargo build --release      # → target\release\winstun.exe
```

The original single-file Python version (`analyzer.py`) is still included. It uses `winstun.exe` as its scanner when that has been built.

## Limitations

- Windows only. Hardlink dedup applies to NTFS volumes. FAT/exFAT have no hardlinks, and on ReFS the scan works but links are not deduplicated yet.
- Opening the HTML report needs an internet connection, because D3.js is loaded from a CDN.
- With dedup on, which folder a shared hardlinked file is credited to can vary between runs. The totals do not vary.

## License

[MIT](LICENSE)
