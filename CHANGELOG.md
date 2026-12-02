# Changelog

## [0.2.0] — 2026-12-02

The first standalone release. WinSTun is now a single native `winstun.exe`, so Python is no longer needed.

### Added
- **`winstun.exe`** (Rust, about 0.5 MB, statically linked C runtime, no install). It does the scanning, HTML, Markdown and JSON output that `analyzer.py` used to do.
- **Parallel scanner.** Folders are listed with `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)` and walked in parallel with rayon work-stealing. This is 6–10× faster than the Python scanner with a warm cache.
- **Hardlink dedup on by default (NTFS).** Each file's NTFS file ID arrives with the directory listing, so dedup costs no extra calls. That is about 330× faster than the Python `--dedup-hardlinks` path.
- **On-disk (allocated) total** next to the logical total, shown in the console, the report and the HTML tooltip.
- **English/Korean UI**, picked from the Windows UI language or set with `--lang`.
- `--no-dedup`, `--threads`, `--scan-json`, `--quiet`, `--version`.
- **Drag-and-drop.** Drop a folder onto the exe. When it was started from Explorer, the window stays open until Enter is pressed.
- `docs/SPEC.md` (feature specification) and `docs/MANUAL.md` (user manual).

### Changed
- Junctions, symlinks and mount points are **no longer followed**. Previously the same data could be counted twice; one 1.8 TB volume was reported as 2.96 TB.
- `analyzer.py` gains `--engine auto|rust|python`. By default it uses `winstun.exe --scan-json` when it is built. Python's own `os.stat()` hardlink dedup is now opt-in with `--dedup-hardlinks`.
- Default output for the exe goes to `.\winstun-reports\`.

### Fixed
- Sunburst rings were hidden when the tree was deeper than the number of visible layers. The partition height is now sized to the tree depth.
- HTML injection through file names. Names and paths are escaped in the sidebar and tooltip, and the embedded JSON can no longer close the `<script>` tag.

## [0.1.0]

- First release: a single-file Python analyzer with a D3 sunburst, a Markdown report and JSON export.
