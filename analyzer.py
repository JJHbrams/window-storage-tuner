#!/usr/bin/env python3
"""
win-storage-analyzer — Interactive disk usage visualizer
=========================================================
D3.js 기반 줌어블 선버스트 차트로 디스크 사용량을 시각화합니다.
결과물은 result/{대상폴더명}_{날짜시간}.html 로 자동 저장됩니다.

사용법:
  python analyzer.py [PATH] [OPTIONS]

인자:
  PATH                  분석할 루트 경로 (기본: 현재 디렉토리)

옵션:
  -d, --depth N         최대 스캔 깊이 (기본: 4)
                        깊을수록 정확하지만 느려짐
  -o, --output FILE     출력 HTML 경로 직접 지정
                        (기본: result/{name}_{YYYYMMDD_HHMM}.html)
  -r, --report          LLM 분석용 마크다운 리포트 생성 (.md)
                        상위 40개 디렉토리 테이블 + 트리 구조 포함
  -j, --json            원본 트리 데이터를 JSON으로 저장 (.json)
  --no-browser          브라우저 자동 실행 안 함
  --engine E            스캐너 선택: auto(기본) | rust | python
                        auto 는 winstun-rs 빌드 결과가 있으면 rust 사용
                        (cd winstun-rs && cargo build --release)

예시:
  python analyzer.py C:\\Users\\me
  python analyzer.py C:\\Users\\me --depth 3 --report --json
  python analyzer.py C:\\Users\\me -d 5 -o my_report.html --no-browser
"""

import os
import sys
import json
import time
import datetime
import webbrowser
import argparse
import shutil
import subprocess
import tempfile
from pathlib import Path

sys.setrecursionlimit(5000)

BASE_DIR = Path(__file__).parent
RESULT_DIR = BASE_DIR / "result"
RUST_SCANNER = BASE_DIR / "winstun-rs" / "target" / "release" / "winstun.exe"

# ──────────────────────────────────────────────────────────── template

HTML_TEMPLATE = r"""<!DOCTYPE html>
<html lang="ko">
<head>
<meta charset="UTF-8">
<title>Storage Analyzer — __ROOT__</title>
<style>
* { box-sizing: border-box; margin: 0; padding: 0; }
body {
    background: #0d0d1a;
    color: #e0e0f0;
    font-family: 'Segoe UI', system-ui, -apple-system, sans-serif;
    height: 100vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
}
#header {
    padding: 10px 20px;
    background: #16162a;
    border-bottom: 1px solid #2d2d52;
    display: flex;
    align-items: center;
    gap: 16px;
    flex-shrink: 0;
    height: 46px;
}
#header h1 { font-size: 15px; font-weight: 600; color: #8899ff; white-space: nowrap; }
#root-path { font-family: monospace; font-size: 11px; color: #778; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; min-width: 0; }
#total-info { font-size: 12px; color: #99aacc; white-space: nowrap; flex-shrink: 0; }
#breadcrumb-bar {
    padding: 5px 20px;
    background: #121220;
    border-bottom: 1px solid #1e1e38;
    font-size: 12px;
    color: #5566bb;
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
    height: 28px;
    overflow: hidden;
}
#breadcrumb-bar .bc-item { cursor: pointer; white-space: nowrap; padding: 0 2px; }
#breadcrumb-bar .bc-item:hover { color: #aabbff; text-decoration: underline; }
#breadcrumb-bar .bc-item.bc-last { color: #8899cc; cursor: default; }
#breadcrumb-bar .bc-sep { color: #333; user-select: none; }
#main { display: flex; flex: 1; overflow: hidden; }
#chart-area {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    position: relative;
    overflow: hidden;
    background: #0d0d1a;
}
#center-info {
    position: absolute;
    pointer-events: none;
    text-align: center;
    padding: 0 8px;
    max-width: 130px;
}
#center-name { font-size: 11px; font-weight: 600; color: #ccd; word-break: break-all; line-height: 1.3; }
#center-size { font-size: 20px; font-weight: 700; color: #8899ff; margin-top: 4px; }
#center-pct { font-size: 11px; color: #556; margin-top: 2px; }
#sidebar {
    width: 280px;
    background: #16162a;
    border-left: 1px solid #2d2d52;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    flex-shrink: 0;
}
#sidebar-header {
    padding: 10px 16px 8px;
    font-size: 10px;
    font-weight: 700;
    color: #556;
    text-transform: uppercase;
    letter-spacing: 0.8px;
    border-bottom: 1px solid #1e1e38;
    flex-shrink: 0;
}
#sidebar-list { flex: 1; overflow-y: auto; padding: 6px 0; }
#sidebar-list::-webkit-scrollbar { width: 3px; }
#sidebar-list::-webkit-scrollbar-track { background: transparent; }
#sidebar-list::-webkit-scrollbar-thumb { background: #2d2d52; border-radius: 2px; }
.si {
    padding: 7px 14px;
    cursor: pointer;
    transition: background 0.12s;
    border-left: 2px solid transparent;
}
.si:hover { background: #1c1c34; }
.si.active { background: #1e2040; border-left-color: #4455cc; }
.si-row { display: flex; align-items: center; gap: 8px; }
.si-dot { width: 8px; height: 8px; border-radius: 50%; flex-shrink: 0; }
.si-name { font-size: 12px; color: #c0c0d8; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1; }
.si-size { font-size: 11px; color: #7788bb; font-family: monospace; white-space: nowrap; flex-shrink: 0; }
.si-bar-wrap { margin-top: 4px; height: 2px; background: #1e1e38; border-radius: 1px; overflow: hidden; }
.si-bar { height: 100%; border-radius: 1px; }
#tooltip {
    position: fixed;
    pointer-events: none;
    background: #191930;
    border: 1px solid #3a3a60;
    border-radius: 6px;
    padding: 8px 12px;
    font-size: 12px;
    color: #ccd;
    z-index: 9999;
    display: none;
    max-width: 320px;
    line-height: 1.6;
    box-shadow: 0 4px 16px rgba(0,0,0,0.5);
}
.tt-name { font-weight: 600; color: #aabbff; }
.tt-path { color: #556; font-family: monospace; font-size: 10px; word-break: break-all; margin-top: 3px; }
</style>
</head>
<body>
<div id="header">
  <h1>&#128190; Storage Analyzer</h1>
  <div id="root-path">__ROOT__</div>
  <div id="total-info"></div>
</div>
<div id="breadcrumb-bar"></div>
<div id="main">
  <div id="chart-area">
    <svg id="sunburst"></svg>
    <div id="center-info">
      <div id="center-name"></div>
      <div id="center-size"></div>
      <div id="center-pct"></div>
    </div>
  </div>
  <aside id="sidebar">
    <div id="sidebar-header">하위 항목</div>
    <div id="sidebar-list"></div>
  </aside>
</div>
<div id="tooltip"></div>
<script src="https://d3js.org/d3.v7.min.js"></script>
<script>
const DATA = __DATA__;

function fmt(n) {
    const units = ['B','KB','MB','GB','TB'];
    for (const u of units) {
        if (n < 1024) return `${n.toFixed(1)} ${u}`;
        n /= 1024;
    }
    return `${n.toFixed(1)} PB`;
}

function trunc(s, n) {
    return s.length > n ? s.slice(0, n - 1) + '…' : s;
}

function injectOwn(node) {
    if (!node.children || node.children.length === 0) return node;
    const childSum = node.children.reduce((s, c) => s + c.size, 0);
    const own = node.size - childSum;
    const children = node.children.map(injectOwn);
    if (own > 1024) {
        children.push({ name: '[파일]', path: node.path, size: own, children: [], isOwn: true });
    }
    return { ...node, children };
}

const data = injectOwn(DATA);

const HEADER_H = 74;
const SIDEBAR_W = 280;
const W = window.innerWidth - SIDEBAR_W;
const H = window.innerHeight - HEADER_H;
const SIZE = Math.min(W, H) * 0.92;
const RADIUS = SIZE / 2;
const LAYERS = 5;

const hierarchy = d3.hierarchy(data)
    .sum(d => (!d.children || d.children.length === 0) ? d.size : 0)
    .sort((a, b) => b.value - a.value);
// One y unit per tree level, so y0 == depth. Sizing to LAYERS instead would squeeze
// trees deeper than LAYERS and hide the first ring (arcVisible needs y0 >= 1).
const partition = d3.partition().size([2 * Math.PI, hierarchy.height + 1]);
const root = partition(hierarchy);
root.each(d => d.current = d);

const PALETTE = [
    '#4e79a7','#f28e2b','#e15759','#76b7b2','#59a14f',
    '#edc948','#b07aa1','#ff9da7','#9c755f','#bab0ac',
    '#54a0ff','#ffa502','#ff6b81','#2ed573','#eccc68',
    '#70a1ff','#ff4757','#7bed9f','#a29bfe','#fd79a8',
];
const colorMap = new Map();
(root.children || []).forEach((d, i) => {
    colorMap.set(d.data.name, PALETTE[i % PALETTE.length]);
});

function getBaseColor(d) {
    let n = d;
    while (n.depth > 1) n = n.parent;
    return n.depth === 0 ? '#333' : (colorMap.get(n.data.name) || '#666');
}

function nodeColor(d) {
    if (d.data.isOwn) return '#1e1e38';
    const base = getBaseColor(d);
    const c = d3.color(base);
    if (!c) return base;
    return c.brighter(Math.max(0, (d.depth - 1) * 0.25)).toString();
}

const arc = d3.arc()
    .startAngle(d => d.x0)
    .endAngle(d => d.x1)
    .padAngle(d => Math.min((d.x1 - d.x0) / 2, 0.004))
    .padRadius(RADIUS)
    .innerRadius(d => d.y0 * RADIUS / LAYERS)
    .outerRadius(d => Math.max(d.y0 * RADIUS / LAYERS, d.y1 * RADIUS / LAYERS - 1));

const svg = d3.select('#sunburst')
    .attr('width', SIZE)
    .attr('height', SIZE)
    .attr('viewBox', `${-SIZE/2} ${-SIZE/2} ${SIZE} ${SIZE}`);

const g = svg.append('g');

const path = g.append('g')
    .selectAll('path')
    .data(root.descendants().slice(1))
    .join('path')
    .attr('fill', d => nodeColor(d))
    .attr('fill-opacity', d => arcVisible(d.current) ? (d.data.isOwn ? 0.35 : 0.85) : 0)
    .attr('pointer-events', d => arcVisible(d.current) ? 'auto' : 'none')
    .attr('d', d => arc(d.current))
    .style('cursor', d => d.data.isOwn ? 'default' : 'pointer')
    .on('click', clicked)
    .on('mouseover', (ev, d) => { if (arcVisible(d.current)) { showTip(ev, d); highlightSi(d); } })
    .on('mousemove', moveTip)
    .on('mouseout', () => { hideTip(); clearSiHighlight(); });

const label = g.append('g')
    .attr('pointer-events', 'none')
    .attr('text-anchor', 'middle')
    .selectAll('text')
    .data(root.descendants().slice(1))
    .join('text')
    .attr('dy', '0.35em')
    .attr('fill', '#fff')
    .attr('fill-opacity', d => d.data.isOwn ? 0 : +labelVisible(d.current))
    .attr('transform', d => labelTransform(d.current))
    .text(d => d.data.isOwn ? '' : trunc(d.data.name, 13))
    .style('font-size', '10px')
    .style('font-family', "'Segoe UI', sans-serif");

const parentCircle = g.append('circle')
    .datum(root)
    .attr('r', RADIUS / LAYERS - 2)
    .attr('fill', '#16162a')
    .attr('stroke', '#2d2d52')
    .attr('stroke-width', 1)
    .attr('pointer-events', 'all')
    .style('cursor', 'default')
    .on('click', (ev) => { if (currentNode !== root) clicked(ev, currentNode.parent || root); });

let currentNode = root;
updateCenterInfo(root);
updateSidebar(root);
updateBreadcrumb(root);
updateTotalInfo();

function clicked(event, p) {
    if (!p || p.data.isOwn) return;
    currentNode = p;
    parentCircle.style('cursor', p !== root ? 'pointer' : 'default');
    root.each(d => d.target = {
        x0: Math.max(0, Math.min(1, (d.x0 - p.x0) / (p.x1 - p.x0))) * 2 * Math.PI,
        x1: Math.max(0, Math.min(1, (d.x1 - p.x0) / (p.x1 - p.x0))) * 2 * Math.PI,
        y0: Math.max(0, d.y0 - p.depth),
        y1: Math.max(0, d.y1 - p.depth),
    });
    const t = svg.transition().duration(580).ease(d3.easeCubicOut);
    path.transition(t)
        .tween('data', d => { const i = d3.interpolate(d.current, d.target); return t => d.current = i(t); })
        .filter(function(d) { return +this.getAttribute('fill-opacity') || arcVisible(d.target); })
        .attr('fill-opacity', d => arcVisible(d.target) ? (d.data.isOwn ? 0.35 : 0.85) : 0)
        .attr('pointer-events', d => arcVisible(d.target) ? 'auto' : 'none')
        .attrTween('d', d => () => arc(d.current));
    label.filter(function(d) { return +this.getAttribute('fill-opacity') || labelVisible(d.target); })
        .transition(t)
        .attr('fill-opacity', d => d.data.isOwn ? 0 : +labelVisible(d.target))
        .attrTween('transform', d => () => labelTransform(d.current));
    updateCenterInfo(p); updateBreadcrumb(p); updateSidebar(p);
}

function arcVisible(d) { return d.y1 <= LAYERS && d.y0 >= 1 && d.x1 > d.x0; }
function labelVisible(d) { return d.y1 <= LAYERS && d.y0 >= 1 && (d.y1 - d.y0) * (d.x1 - d.x0) > 0.028; }
function labelTransform(d) {
    const x = (d.x0 + d.x1) / 2 * 180 / Math.PI;
    const y = (d.y0 + d.y1) / 2 * RADIUS / LAYERS;
    return `rotate(${x - 90}) translate(${y},0) rotate(${x < 180 ? 0 : 180})`;
}

function updateTotalInfo() {
    document.getElementById('total-info').textContent = `전체 ${fmt(root.data.size)}`;
}
function updateCenterInfo(node) {
    const pct = node === root ? '' : `${(node.data.size / root.data.size * 100).toFixed(1)}%`;
    document.getElementById('center-name').textContent = node === root ? '루트' : trunc(node.data.name, 16);
    document.getElementById('center-size').textContent = fmt(node.data.size);
    document.getElementById('center-pct').textContent = pct;
}
function updateBreadcrumb(node) {
    const ancestors = [];
    let n = node;
    while (n) { ancestors.unshift(n); n = n.parent; }
    const bar = document.getElementById('breadcrumb-bar');
    bar.innerHTML = '';
    ancestors.forEach((n, i) => {
        const isLast = i === ancestors.length - 1;
        const span = document.createElement('span');
        span.className = 'bc-item' + (isLast ? ' bc-last' : '');
        span.textContent = n.depth === 0 ? '■' : trunc(n.data.name, 24);
        span.title = n.data.path || '';
        if (!isLast) span.addEventListener('click', () => clicked(null, n));
        bar.appendChild(span);
        if (!isLast) {
            const sep = document.createElement('span');
            sep.className = 'bc-sep';
            sep.textContent = ' › ';
            bar.appendChild(sep);
        }
    });
}
function updateSidebar(node) {
    const list = document.getElementById('sidebar-list');
    list.innerHTML = '';
    const children = (node.children || []).filter(c => !c.data.isOwn);
    if (children.length === 0) {
        list.innerHTML = '<div style="padding:16px 14px;color:#445;font-size:12px;">하위 항목 없음</div>';
        return;
    }
    const maxSize = children[0].data.size;
    children.slice(0, 40).forEach(child => {
        const color = nodeColor(child);
        const item = document.createElement('div');
        item.className = 'si';
        item.dataset.name = child.data.name;
        item.innerHTML = `
            <div class="si-row">
                <div class="si-dot" style="background:${color}"></div>
                <div class="si-name" title="${child.data.name}">${child.data.name}</div>
                <div class="si-size">${fmt(child.data.size)}</div>
            </div>
            <div class="si-bar-wrap">
                <div class="si-bar" style="width:${(child.data.size/maxSize*100).toFixed(1)}%;background:${color}60"></div>
            </div>`;
        item.addEventListener('click', () => clicked(null, child));
        item.addEventListener('mouseover', () => highlightArc(child));
        item.addEventListener('mouseout', clearArcHighlight);
        list.appendChild(item);
    });
}
function highlightSi(d) {
    document.querySelectorAll('.si').forEach(el => el.classList.toggle('active', el.dataset.name === d.data.name));
}
function clearSiHighlight() {
    document.querySelectorAll('.si.active').forEach(el => el.classList.remove('active'));
}
function highlightArc(targetChild) {
    path.attr('fill-opacity', d => {
        if (!arcVisible(d.current)) return 0;
        if (d.data.isOwn) return 0.15;
        const isDescendant = (() => { let n = d; while (n) { if (n === targetChild) return true; n = n.parent; } return false; })();
        return isDescendant ? 1.0 : 0.25;
    });
}
function clearArcHighlight() {
    path.attr('fill-opacity', d => arcVisible(d.current) ? (d.data.isOwn ? 0.35 : 0.85) : 0);
}

const tooltip = document.getElementById('tooltip');
function showTip(event, d) {
    const pct = (d.data.size / root.data.size * 100).toFixed(2);
    tooltip.innerHTML = `
        <div class="tt-name">${d.data.name}</div>
        <div>${fmt(d.data.size)} &nbsp;&middot;&nbsp; ${pct}%</div>
        <div class="tt-path">${d.data.path}</div>`;
    tooltip.style.display = 'block';
    moveTip(event);
}
function moveTip(event) {
    const x = event.clientX + 16, y = event.clientY + 14;
    tooltip.style.left = `${Math.min(x, window.innerWidth - tooltip.offsetWidth - 8)}px`;
    tooltip.style.top = `${Math.min(y, window.innerHeight - tooltip.offsetHeight - 8)}px`;
}
function hideTip() { tooltip.style.display = 'none'; }
</script>
</body>
</html>"""


# ──────────────────────────────────────────────────────────── helpers

def fmt(n: float) -> str:
    for unit in ["B", "KB", "MB", "GB", "TB"]:
        if n < 1024.0:
            return f"{n:.1f} {unit}"
        n /= 1024.0
    return f"{n:.1f} PB"


def make_stem(root_path: str) -> str:
    """결과 파일 기본 이름: {디렉토리명}_{YYYYMMDD_HHMM}"""
    name = Path(root_path).name or "root"
    name = name.replace(" ", "_")
    ts = datetime.datetime.now().strftime("%Y%m%d_%H%M")
    return f"{name}_{ts}"


# ──────────────────────────────────────────────────────────── scanner

class Scanner:
    def __init__(self, max_depth: int = 4, dedup_hardlinks: bool = False):
        self.max_depth = max_depth
        self.dedup_hardlinks = dedup_hardlinks
        self.count = 0
        self.t0 = time.time()
        self.seen_inodes: set = set()   # (st_dev, st_ino) — 하드링크 중복 제거
        self.hardlink_skipped: int = 0  # 스킵된 하드링크 수 (통계용)

    def _tick(self):
        self.count += 1
        if self.count % 1000 == 0:
            elapsed = time.time() - self.t0
            print(f"\r  스캔 중... {self.count:,}개  ({elapsed:.0f}s 경과)   ", end="", flush=True)

    def _file_size(self, e: os.DirEntry) -> int:
        """파일 크기 반환. --dedup-hardlinks 사용 시 하드링크 중복이면 0 반환.

        os.stat(path)로 진짜 inode를 얻는 건 파일마다 별도 syscall이 필요해
        링크가 많은 트리(conda envs 등)에서 최대 10배 느려진다. 기본값은
        DirEntry가 scandir 시 캐싱해둔 e.stat()을 그대로 써서 빠르게 처리하고,
        --dedup-hardlinks 옵션을 켰을 때만 정확한 dedup을 수행한다.
        """
        if not self.dedup_hardlinks:
            try:
                return e.stat().st_size
            except OSError:
                return 0
        try:
            st = os.stat(e.path)
        except OSError:
            return 0
        if st.st_nlink > 1:
            key = (st.st_dev, st.st_ino)
            if key in self.seen_inodes:
                self.hardlink_skipped += 1
                return 0
            self.seen_inodes.add(key)
        return st.st_size

    def _size_only(self, path: str) -> int:
        """하위 트리 크기만 합산 (max_depth 초과 노드용)."""
        total, stack = 0, [path]
        while stack:
            try:
                for e in os.scandir(stack.pop()):
                    self._tick()
                    try:
                        if e.is_symlink():
                            continue
                        if e.is_file(follow_symlinks=False):
                            total += self._file_size(e)
                        elif e.is_dir(follow_symlinks=False):
                            stack.append(e.path)
                    except OSError:
                        pass
            except OSError:
                pass
        return total

    def scan(self, path: str, depth: int = 0) -> dict:
        p = Path(path)
        node = {
            "name": p.name or str(p),
            "path": str(p),
            "size": 0,
            "children": [],
        }
        try:
            entries = list(os.scandir(path))
        except OSError:
            return node

        for e in entries:
            self._tick()
            try:
                if e.is_symlink():
                    continue
                if e.is_file(follow_symlinks=False):
                    node["size"] += self._file_size(e)
                elif e.is_dir(follow_symlinks=False):
                    if depth < self.max_depth:
                        child = self.scan(e.path, depth + 1)
                    else:
                        child = {
                            "name": e.name,
                            "path": e.path,
                            "size": self._size_only(e.path),
                            "children": [],
                        }
                    node["size"] += child["size"]
                    if child["size"] > 0:
                        node["children"].append(child)
            except OSError:
                pass

        node["children"].sort(key=lambda x: x["size"], reverse=True)
        return node


def find_rust_scanner():
    """빌드된 winstun.exe 경로 (없으면 None)."""
    if RUST_SCANNER.is_file():
        return str(RUST_SCANNER)
    return shutil.which("winstun")


def scan_with_rust(exe: str, root_path: str, depth: int) -> dict:
    """winstun.exe --scan-json 으로 스캔. 하드링크 중복 제거는 항상 켜져 있고(파일 ID 기반, 추가 비용 거의 없음)
    정션·심볼릭 링크는 따라가지 않는다. 반환값: {"tree", "count", "elapsed", "alloc_total",
    "hardlinks_skipped", "reparse_skipped", "errors"}."""
    fd, tmp = tempfile.mkstemp(suffix=".json", prefix="winstun-")
    os.close(fd)
    try:
        subprocess.run([exe, root_path, "--depth", str(depth), "--scan-json", tmp], check=True)
        with open(tmp, encoding="utf-8") as f:
            return json.load(f)
    finally:
        os.unlink(tmp)


# ──────────────────────────────────────────────────────────── html

def build_html(data: dict, root_path: str) -> str:
    root_display = root_path.replace("\\", "/")
    html = HTML_TEMPLATE.replace("__ROOT__", root_display)
    html = html.replace("__DATA__", json.dumps(data, ensure_ascii=False))
    return html


# ──────────────────────────────────────────────────────────── report

def _collect_all_dirs(node: dict, results: list, depth: int = 0) -> None:
    results.append((node["path"], node["name"], node["size"], depth))
    for child in node.get("children", []):
        _collect_all_dirs(child, results, depth + 1)


def _render_tree(node: dict, prefix: str = "", is_last: bool = True,
                 depth: int = 0, max_depth: int = 5,
                 min_size: int = 0, max_children: int = 12) -> list:
    connector = "└── " if is_last else "├── "
    tag = f" [{fmt(node['size'])}]"
    line = f"{node['name']}{tag}" if depth == 0 else f"{prefix}{connector}{node['name']}{tag}"
    result = [line]

    if depth >= max_depth:
        return result

    children = [c for c in node.get("children", []) if c["size"] >= min_size]
    hidden = len([c for c in node.get("children", []) if c["size"] >= min_size]) - min(len(children), max_children)
    children = children[:max_children]

    ext = "    " if is_last else "│   "
    new_prefix = "" if depth == 0 else prefix + ext

    for i, child in enumerate(children):
        is_last_child = (i == len(children) - 1) and hidden == 0
        result.extend(_render_tree(child, new_prefix, is_last_child,
                                   depth + 1, max_depth, min_size, max_children))
    if hidden > 0:
        result.append(f"{new_prefix}└── ... ({hidden}개 더, {min_size // (1024*1024)}MB 미만 제외)")

    return result


def generate_report(data: dict, root_path: str, total_count: int, elapsed: float) -> str:
    total_size = data["size"]
    now = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")
    min_size = max(10 * 1024 * 1024, total_size // 2000)

    lines: list = []

    lines += [
        "# Storage Analysis Report",
        "",
        f"| 항목 | 값 |",
        f"|------|-----|",
        f"| 분석 경로 | `{root_path}` |",
        f"| 전체 크기 | **{fmt(total_size)}** |",
        f"| 스캔 항목 | {total_count:,}개 |",
        f"| 소요 시간 | {elapsed:.1f}s |",
        f"| 분석 일시 | {now} |",
        "",
    ]

    lines += [
        "## 상위 디렉토리 (크기 순)",
        "",
        "| # | 경로 | 크기 | 비율 |",
        "|---|------|------|------|",
    ]
    all_dirs: list = []
    _collect_all_dirs(data, all_dirs)
    all_dirs.sort(key=lambda x: x[2], reverse=True)

    for i, (path, name, size, depth) in enumerate(all_dirs[:40], 1):
        pct = size / total_size * 100 if total_size else 0
        lines.append(f"| {i} | `{path}` | {fmt(size)} | {pct:.1f}% |")

    lines += [
        "",
        "## 디렉토리 트리",
        "",
        f"> {fmt(min_size)} 미만 디렉토리는 생략. 레벨당 최대 12개 표시.",
        "",
        "```",
    ]
    lines += _render_tree(data, max_depth=5, min_size=min_size, max_children=12)
    lines += [
        "```",
        "",
        "## 분석 가이드 (for LLM)",
        "",
        "위 데이터를 기반으로 아래 항목을 분석해줘:",
        "",
        "1. **공간 낭비 의심 항목** — 크기 대비 활용도가 낮을 것으로 보이는 디렉토리",
        "2. **정리 우선순위** — 삭제/이동/압축 권장 순서",
        "3. **이상 패턴** — 예상보다 비정상적으로 큰 디렉토리",
        "4. **요약** — 전체 구조를 3문장으로 설명",
        "",
    ]

    return "\n".join(lines)


# ──────────────────────────────────────────────────────────── main

def main():
    parser = argparse.ArgumentParser(
        prog="analyzer",
        description="win-storage-analyzer - Interactive disk usage visualizer",
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("path", nargs="?", default=".", help="root directory to analyze (default: cwd)")
    parser.add_argument("--depth", "-d", type=int, default=4, help="max scan depth (default: 4)")
    parser.add_argument("--output", "-o", default="", help="output HTML path (default: result/{name}_{ts}.html)")
    parser.add_argument("--report", "-r", action="store_true", help="generate markdown report for LLM analysis")
    parser.add_argument("--json", "-j", action="store_true", help="export raw tree data as JSON")
    parser.add_argument("--no-browser", action="store_true", help="skip opening browser")
    parser.add_argument(
        "--dedup-hardlinks",
        action="store_true",
        help="python engine only: hardlink dedup via os.stat() inode check (up to ~10x slower). "
             "The rust engine always dedups at no extra cost.",
    )
    parser.add_argument(
        "--engine",
        choices=("auto", "rust", "python"),
        default="auto",
        help="scanner backend (default: auto = rust if winstun-rs is built, else python)",
    )
    args = parser.parse_args()

    root_path = str(Path(args.path).resolve())
    if not os.path.isdir(root_path):
        print(f"오류: '{root_path}' 는 유효한 디렉토리가 아닙니다.")
        sys.exit(1)

    # ── 출력 경로 결정
    if args.output:
        out_html = Path(args.output).resolve()
        out_html.parent.mkdir(parents=True, exist_ok=True)
    else:
        RESULT_DIR.mkdir(exist_ok=True)
        stem = make_stem(root_path)
        out_html = RESULT_DIR / f"{stem}.html"

    print(f"\n  분석 경로  {root_path}")
    print(f"  최대 깊이  {args.depth}")
    print(f"  출력 위치  {out_html.parent}")
    print()

    # ── 스캔
    rust_exe = find_rust_scanner() if args.engine in ("auto", "rust") else None
    if args.engine == "rust" and not rust_exe:
        print("오류: winstun.exe 가 없습니다. winstun-rs 에서 `cargo build --release` 를 먼저 실행하세요.")
        sys.exit(1)

    if rust_exe:
        t0 = time.time()
        try:
            res = scan_with_rust(rust_exe, root_path, args.depth)
        except (OSError, subprocess.CalledProcessError, ValueError) as e:
            print(f"오류: rust 스캐너 실패 ({e})")
            sys.exit(1)
        elapsed = time.time() - t0
        data, count = res["tree"], res["count"]
        print(f"\r  완료! 총 {count:,}개 항목 · {elapsed:.1f}s 소요 [rust]          ")
        print(f"  전체 크기  {fmt(data['size'])}  (디스크 할당 {fmt(res['alloc_total'])})")
        if res["hardlinks_skipped"]:
            print(f"  하드링크   {res['hardlinks_skipped']:,}개 중복 제거됨")
        if res["reparse_skipped"]:
            print(f"  링크       정션·심볼릭 링크 {res['reparse_skipped']:,}개는 따라가지 않음")
        if res["errors"]:
            print(f"  접근 실패  {res['errors']:,}개 디렉토리 (권한 등)")
    else:
        scanner = Scanner(max_depth=args.depth, dedup_hardlinks=args.dedup_hardlinks)
        t0 = time.time()
        data = scanner.scan(root_path)
        elapsed = time.time() - t0
        count = scanner.count

        print(f"\r  완료! 총 {count:,}개 항목 · {elapsed:.1f}s 소요 [python]          ")
        print(f"  전체 크기  {fmt(data['size'])}")
        if scanner.hardlink_skipped:
            print(f"  하드링크   {scanner.hardlink_skipped:,}개 중복 제거됨 (실제 디스크 절약)")
    print()

    # ── HTML
    out_html.write_text(build_html(data, root_path), encoding="utf-8")
    print(f"  [HTML]    {out_html.name}")

    # ── Markdown report
    if args.report:
        out_md = out_html.with_suffix(".md")
        out_md.write_text(generate_report(data, root_path, count, elapsed), encoding="utf-8")
        print(f"  [Report]  {out_md.name}")

    # ── JSON
    if args.json:
        out_json = out_html.with_suffix(".json")
        out_json.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
        print(f"  [JSON]    {out_json.name}")

    print()
    if not args.no_browser:
        webbrowser.open(out_html.resolve().as_uri())


if __name__ == "__main__":
    main()
