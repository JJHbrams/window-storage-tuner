# WinSTun (window-storage-tuner)

> Interactive disk usage analyzer for Windows — zoomable sunburst chart + LLM-ready reports

A single-file Python tool that scans a directory tree, renders an interactive D3.js sunburst visualization, and optionally exports a markdown report or raw JSON for LLM-based analysis.

![Python](https://img.shields.io/badge/python-3.8%2B-blue) ![License](https://img.shields.io/badge/license-MIT-green) ![Zero deps](https://img.shields.io/badge/dependencies-none-brightgreen)

---

## Features

- **Zoomable sunburst chart** — click any segment to drill down, click center to go back
- **Breadcrumb navigation** — jump to any ancestor in one click
- **Sidebar** — sorted child list with relative size bars
- **Hover tooltip** — exact path, size, and percentage
- **`--report`** — markdown file with top-40 directory table + tree view (paste into ChatGPT / Claude for analysis)
- **`--json`** — full tree dump for custom processing
- **Zero dependencies** — stdlib only; D3.js loaded from CDN at view time
- **Single file** — copy `analyzer.py` anywhere and run

---

## Usage

```bash
# Basic scan — opens browser automatically
python analyzer.py C:\Users\YourName

# Scan with report + JSON (no browser)
python analyzer.py C:\Users\YourName --depth 3 --report --json --no-browser

# Custom output path
python analyzer.py C:\Users\YourName -d 5 -o result\myreport.html
```

Output is saved to `result/{dirname}_{YYYYMMDD_HHMM}.{html,md,json}` by default.

---

## Options

| Flag | Default | Description |
|------|---------|-------------|
| `path` | `.` | Root directory to analyze |
| `-d, --depth N` | `4` | Max scan depth |
| `-o, --output FILE` | auto | Output HTML path |
| `-r, --report` | off | Generate markdown report |
| `-j, --json` | off | Export raw tree JSON |
| `--no-browser` | off | Skip auto-opening browser |

---

## How it works

1. Scans the directory tree with `os.scandir` (iterative for nodes beyond `--depth`)
2. Builds a size-annotated JSON tree
3. Injects data into an embedded D3.js v7 template
4. Writes self-contained HTML to `result/` and opens it in the default browser

---

## LLM Analysis Workflow

```bash
python analyzer.py C:\Users\YourName --depth 3 --report --no-browser
# → result/YourName_YYYYMMDD_HHMM.md

# Paste the .md into Claude or ChatGPT:
# "Analyze this disk usage report and recommend what to clean up."
```

---

## Requirements

- Python 3.8+
- Internet connection (for D3.js CDN at view time) — or replace the CDN `<script>` tag with a local copy

---

## License

MIT
