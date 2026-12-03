//! Report writers: interactive HTML (D3 sunburst), Markdown report, JSON tree.

use crate::scan::{Node, ScanResult};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Ko,
}

impl Lang {
    pub fn parse(s: &str) -> Option<Lang> {
        match s.to_ascii_lowercase().as_str() {
            "en" | "english" => Some(Lang::En),
            "ko" | "kr" | "korean" => Some(Lang::Ko),
            _ => None,
        }
    }

    /// Korean if the Windows UI language is Korean, otherwise English.
    pub fn detect() -> Lang {
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x12 { Lang::Ko } else { Lang::En }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ko => "ko",
        }
    }
}

/// Every user-visible string, per language.
pub struct Text {
    // HTML
    pub files: &'static str,
    pub total: &'static str,
    pub on_disk: &'static str,
    pub entries: &'static str,
    pub hardlinks: &'static str,
    pub root: &'static str,
    pub children: &'static str,
    pub no_children: &'static str,
    // console
    pub c_path: &'static str,
    pub c_depth: &'static str,
    pub c_out: &'static str,
    pub c_done: &'static str,
    pub c_items: &'static str,
    pub c_took: &'static str,
    pub c_size: &'static str,
    pub c_alloc: &'static str,
    pub c_hardlinks: &'static str,
    pub c_reparse: &'static str,
    pub c_errors: &'static str,
    // report
    pub r_title: &'static str,
    pub r_item: &'static str,
    pub r_value: &'static str,
    pub r_path: &'static str,
    pub r_size: &'static str,
    pub r_alloc: &'static str,
    pub r_count: &'static str,
    pub r_count_unit: &'static str,
    pub r_dedup: &'static str,
    pub r_elapsed: &'static str,
    pub r_when: &'static str,
    pub r_top: &'static str,
    pub r_col_path: &'static str,
    pub r_col_size: &'static str,
    pub r_col_pct: &'static str,
    pub r_tree: &'static str,
    pub r_tree_note: &'static str,
    pub r_more: &'static str,
    pub r_guide: &'static [&'static str],
}

const EN: Text = Text {
    files: "[files]",
    total: "Total",
    on_disk: "On disk",
    entries: "Entries",
    hardlinks: "Hardlinks deduped",
    root: "Root",
    children: "Contents",
    no_children: "No subfolders",
    c_path: "Path     ",
    c_depth: "Depth    ",
    c_out: "Output   ",
    c_done: "Done!",
    c_items: "entries",
    c_took: "in",
    c_size: "Total    ",
    c_alloc: "on disk",
    c_hardlinks: "Hardlinks: {} duplicate links counted once",
    c_reparse: "Links    : {} junctions/symlinks not followed",
    c_errors: "Denied   : {} directories could not be read (permissions)",
    r_title: "# Storage Analysis Report",
    r_item: "Item",
    r_value: "Value",
    r_path: "Path",
    r_size: "Total size",
    r_alloc: "On disk",
    r_count: "Entries scanned",
    r_count_unit: "",
    r_dedup: "Hardlinks deduped",
    r_elapsed: "Scan time",
    r_when: "Analyzed at",
    r_top: "## Largest directories",
    r_col_path: "Path",
    r_col_size: "Size",
    r_col_pct: "Share",
    r_tree: "## Directory tree",
    r_tree_note: "> Directories under {} are omitted. At most 12 shown per level.",
    r_more: "... ({} more, under {}MB omitted)",
    r_guide: &[
        "## Analysis guide (for LLMs)",
        "",
        "Based on the data above, please analyze:",
        "",
        "1. **Likely waste** — directories that look large relative to their usefulness",
        "2. **Cleanup priority** — recommended order to delete / move / compress",
        "3. **Anomalies** — directories that are unexpectedly large",
        "4. **Summary** — describe the overall layout in 3 sentences",
        "",
    ],
};

const KO: Text = Text {
    files: "[파일]",
    total: "전체",
    on_disk: "디스크 할당",
    entries: "항목",
    hardlinks: "하드링크 중복 제거",
    root: "루트",
    children: "하위 항목",
    no_children: "하위 항목 없음",
    c_path: "분석 경로",
    c_depth: "최대 깊이",
    c_out: "출력 위치",
    c_done: "완료!",
    c_items: "개 항목",
    c_took: "·",
    c_size: "전체 크기",
    c_alloc: "디스크 할당",
    c_hardlinks: "하드링크 : {}개 중복 링크를 한 번만 계산",
    c_reparse: "링크     : 정션·심볼릭 링크 {}개는 따라가지 않음",
    c_errors: "접근 실패: {}개 디렉토리 (권한 등)",
    r_title: "# Storage Analysis Report",
    r_item: "항목",
    r_value: "값",
    r_path: "분석 경로",
    r_size: "전체 크기",
    r_alloc: "디스크 할당",
    r_count: "스캔 항목",
    r_count_unit: "개",
    r_dedup: "하드링크 중복 제거",
    r_elapsed: "소요 시간",
    r_when: "분석 일시",
    r_top: "## 상위 디렉토리 (크기 순)",
    r_col_path: "경로",
    r_col_size: "크기",
    r_col_pct: "비율",
    r_tree: "## 디렉토리 트리",
    r_tree_note: "> {} 미만 디렉토리는 생략. 레벨당 최대 12개 표시.",
    r_more: "... ({}개 더, {}MB 미만 제외)",
    r_guide: &[
        "## 분석 가이드 (for LLM)",
        "",
        "위 데이터를 기반으로 아래 항목을 분석해줘:",
        "",
        "1. **공간 낭비 의심 항목** — 크기 대비 활용도가 낮을 것으로 보이는 디렉토리",
        "2. **정리 우선순위** — 삭제/이동/압축 권장 순서",
        "3. **이상 패턴** — 예상보다 비정상적으로 큰 디렉토리",
        "4. **요약** — 전체 구조를 3문장으로 설명",
        "",
    ],
};

pub fn text(lang: Lang) -> &'static Text {
    match lang {
        Lang::En => &EN,
        Lang::Ko => &KO,
    }
}

/// `{}` placeholder substitution for the translated templates above.
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut it = args.iter();
    let mut rest = template;
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        out.push_str(it.next().copied().unwrap_or(""));
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

/// Human-readable size, 1024-based, one decimal (`12.3 GB`).
pub fn fmt_size(n: u64) -> String {
    let mut v = n as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if v < 1024.0 {
            return format!("{v:.1} {unit}");
        }
        v /= 1024.0;
    }
    format!("{v:.1} PB")
}

/// `1234567` -> `1,234,567`.
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// JSON that is safe to embed inside a `<script>` element.
fn script_json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v)
        .expect("serializable")
        .replace("</", "<\\/")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

const TEMPLATE: &str = include_str!("template.html");

#[derive(serde::Serialize)]
struct Stats {
    count: u64,
    elapsed: f64,
    alloc_total: u64,
    hardlinks_skipped: u64,
    reparse_skipped: u64,
    errors: u64,
}

pub fn build_html(res: &ScanResult, root: &str, lang: Lang) -> String {
    let t = text(lang);
    let i18n = serde_json::json!({
        "files": t.files, "total": t.total, "onDisk": t.on_disk, "entries": t.entries,
        "hardlinks": t.hardlinks, "root": t.root, "noChildren": t.no_children,
    });
    let stats = Stats {
        count: res.count,
        elapsed: res.elapsed,
        alloc_total: res.alloc_total,
        hardlinks_skipped: res.hardlinks_skipped,
        reparse_skipped: res.reparse_skipped,
        errors: res.errors,
    };
    TEMPLATE
        .replace("__LANG__", lang.code())
        .replace("__VERSION__", env!("CARGO_PKG_VERSION"))
        .replace("__ROOT__", &html_escape(&root.replace('\\', "/")))
        .replace("__T_CHILDREN__", &html_escape(t.children))
        .replace("__I18N__", &script_json(&i18n))
        .replace("__STATS__", &script_json(&stats))
        .replace("__DATA__", &script_json(&res.tree))
}

pub fn build_json(res: &ScanResult) -> String {
    serde_json::to_string_pretty(&res.tree).expect("serializable")
}

fn collect_dirs<'a>(n: &'a Node, out: &mut Vec<&'a Node>) {
    out.push(n);
    for c in &n.children {
        collect_dirs(c, out);
    }
}

fn render_tree(
    n: &Node,
    prefix: &str,
    is_last: bool,
    depth: u32,
    min_size: u64,
    t: &Text,
    out: &mut Vec<String>,
) {
    const MAX_DEPTH: u32 = 5;
    const MAX_CHILDREN: usize = 12;
    let tag = format!(" [{}]", fmt_size(n.size));
    if depth == 0 {
        out.push(format!("{}{tag}", n.name));
    } else {
        let connector = if is_last { "└── " } else { "├── " };
        out.push(format!("{prefix}{connector}{}{tag}", n.name));
    }
    if depth >= MAX_DEPTH {
        return;
    }
    let shown: Vec<&Node> = n.children.iter().filter(|c| c.size >= min_size).collect();
    let hidden = shown.len().saturating_sub(MAX_CHILDREN);
    let shown = &shown[..shown.len().min(MAX_CHILDREN)];
    let new_prefix = if depth == 0 {
        String::new()
    } else {
        format!("{prefix}{}", if is_last { "    " } else { "│   " })
    };
    for (i, c) in shown.iter().enumerate() {
        let last = i == shown.len() - 1 && hidden == 0;
        render_tree(c, &new_prefix, last, depth + 1, min_size, t, out);
    }
    if hidden > 0 {
        let more = fill(t.r_more, &[&hidden.to_string(), &(min_size / (1024 * 1024)).to_string()]);
        out.push(format!("{new_prefix}└── {more}"));
    }
}

pub fn build_report(res: &ScanResult, root: &str, lang: Lang, now: &str) -> String {
    let t = text(lang);
    let total = res.tree.size;
    let min_size = (10 * 1024 * 1024u64).max(total / 2000);
    let mut lines: Vec<String> = vec![
        t.r_title.into(),
        String::new(),
        format!("| {} | {} |", t.r_item, t.r_value),
        "|------|-----|".into(),
        format!("| {} | `{root}` |", t.r_path),
        format!("| {} | **{}** |", t.r_size, fmt_size(total)),
        format!("| {} | {} |", t.r_alloc, fmt_size(res.alloc_total)),
        format!("| {} | {}{} |", t.r_count, thousands(res.count), t.r_count_unit),
        format!("| {} | {} |", t.r_dedup, thousands(res.hardlinks_skipped)),
        format!("| {} | {:.1}s |", t.r_elapsed, res.elapsed),
        format!("| {} | {now} |", t.r_when),
        String::new(),
        t.r_top.into(),
        String::new(),
        format!("| # | {} | {} | {} |", t.r_col_path, t.r_col_size, t.r_col_pct),
        "|---|------|------|------|".into(),
    ];
    let mut all = Vec::new();
    collect_dirs(&res.tree, &mut all);
    all.sort_by(|a, b| b.size.cmp(&a.size));
    for (i, n) in all.iter().take(40).enumerate() {
        let pct = if total > 0 { n.size as f64 / total as f64 * 100.0 } else { 0.0 };
        lines.push(format!("| {} | `{}` | {} | {pct:.1}% |", i + 1, n.path, fmt_size(n.size)));
    }
    lines.push(String::new());
    lines.push(t.r_tree.into());
    lines.push(String::new());
    lines.push(fill(t.r_tree_note, &[&fmt_size(min_size)]));
    lines.push(String::new());
    lines.push("```".into());
    render_tree(&res.tree, "", true, 0, min_size, t, &mut lines);
    lines.push("```".into());
    lines.push(String::new());
    lines.extend(t.r_guide.iter().map(|s| s.to_string()));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(fmt_size(0), "0.0 B");
        assert_eq!(fmt_size(1536), "1.5 KB");
        assert_eq!(fmt_size(10 * 1024 * 1024 * 1024), "10.0 GB");
    }

    #[test]
    fn thousands_sep() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(4114178), "4,114,178");
    }

    #[test]
    fn fill_placeholders() {
        assert_eq!(fill("a {} b {}", &["1", "2"]), "a 1 b 2");
        assert_eq!(fill("no args", &[]), "no args");
    }

    #[test]
    fn script_json_cannot_close_script_tag() {
        let s = script_json(&"x</script><b>");
        assert!(!s.contains("</"));
    }
}
