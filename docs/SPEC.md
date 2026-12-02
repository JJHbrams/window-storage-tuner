# WinSTun 기능 명세 (v0.2.0)

> 대상 독자: WinSTun을 유지보수·확장하는 개발자.
> 사용법은 [MANUAL.md](MANUAL.md)에 있다.

| 항목 | 내용 |
|---|---|
| 제품 | WinSTun (Windows Storage Tuner) |
| 형태 | Windows용 단일 실행 파일 `winstun.exe` (x86-64, 약 0.5 MB, 런타임 의존성 없음) |
| 소스 | `winstun-rs/` (Rust, 기본) · `analyzer.py` (Python, 레거시 프론트엔드) |
| 라이선스 | MIT |

---

## 1. 목적과 범위

**목적:** 디스크 공간을 어떤 폴더가 차지하는지 **빠르고 정확하게** 보여준다. 결과는 사람이 탐색할 HTML과 LLM에 넘길 Markdown으로 낸다.

| 범위 안 | 범위 밖 |
|---|---|
| 로컬·UNC 디렉토리 트리의 크기 집계 | 파일 삭제·이동 등 정리 작업 자체 |
| 인터랙티브 선버스트 HTML, Markdown 리포트, JSON 내보내기 | GUI 설치 프로그램, 상주 모니터링 |
| NTFS 하드링크 중복 제거, 링크 순환 방지 | 파일 단위 목록(디렉토리 단위까지만) |
| 한국어·영어 UI | 시간에 따른 변화 추적(스냅샷 비교) |

---

## 2. 요구사항

### 2.1 기능 요구사항

| ID | 요구사항 | 수용 기준 |
|---|---|---|
| FR-1 | 지정한 디렉토리 아래 모든 파일 크기를 디렉토리별로 합산한다 | 노드 `size` = 직속 파일 합 + 자식 노드 `size` 합 |
| FR-2 | `--depth N`까지는 트리 노드를 만들고, 그보다 깊은 곳은 크기만 합산한다 | 깊이 N의 노드는 `children: []`이고 `size`는 하위 전체 합 |
| FR-3 | 크기가 0인 디렉토리는 결과에서 뺀다 | `children` 안에 `size == 0`인 노드가 없음 |
| FR-4 | 자식은 크기 내림차순으로 정렬한다 | 모든 노드에서 `children[i].size >= children[i+1].size` |
| FR-5 | 하드링크로 묶인 파일은 한 번만 센다(기본값). `--no-dedup`이면 링크마다 센다. 중복 제거는 **NTFS 볼륨에서만** 켠다(`GetVolumeInformationW`로 판별) | 같은 NTFS 파일 ID는 전체 스캔에서 한 번만 합산. ID가 0인 항목은 중복 제거 대상에서 뺌 |
| FR-6 | 이름 대리(name-surrogate) 재분석 지점(정션, 심볼릭 링크, 마운트 지점)은 따라가지 않는다 | 순환 없음. 건너뛴 개수는 `reparse_skipped`에 집계 |
| FR-7 | 열 수 없는 디렉토리는 건너뛰고 계속 진행한다 | `errors`에 개수가 집계되고 종료 코드는 0 |
| FR-8 | 단독 실행되는 인터랙티브 HTML을 생성한다 | 줌 가능한 선버스트, 경로 표시줄, 사이드바, 툴팁 |
| FR-9 | `-r` 옵션은 LLM 분석용 Markdown 리포트를 생성한다 | 요약표, 상위 40개 디렉토리, 트리, 분석 가이드 포함 |
| FR-10 | `-j` 옵션은 트리 JSON을 생성한다 | §4.1 스키마 |
| FR-11 | `--scan-json`은 스캔 결과와 통계만 기록하고 종료한다 | §4.2 스키마. HTML은 만들지 않음 |
| FR-12 | 생성이 끝나면 기본 브라우저로 HTML을 연다. `--no-browser`이면 열지 않는다 | `ShellExecuteW("open")` |
| FR-13 | Windows UI 언어가 한국어면 `ko`, 아니면 `en`을 쓴다. `--lang`으로 강제할 수 있다 | 콘솔, HTML, 리포트 문자열이 모두 같은 언어 |
| FR-14 | 탐색기에서 더블클릭이나 드래그 앤 드롭으로 실행하면, 끝난 뒤 Enter를 누를 때까지 창을 유지한다 | `GetConsoleProcessList() == 1`일 때만 대기 |

### 2.2 비기능 요구사항

| ID | 요구사항 | 목표 | 측정 (v0.2.0) |
|---|---|---|---|
| NFR-1 | 캐시가 찬 상태의 스캔 속도 | Python 기본 엔진 대비 5배 이상 | 6~10배 (§6) |
| NFR-2 | 하드링크 중복 제거 비용 | 끈 상태와 비교해 +10% 이내 | 차이 없음 (0.34 s 대 0.35 s) |
| NFR-3 | 정확도 | 볼륨 사용량과 할당 합계의 오차 0.1% 이내 | 1.82 TB 볼륨에서 1 GB 이내 (0.05%) |
| NFR-4 | 배포 | 단일 exe, 설치나 런타임이 필요 없음 | CRT 정적 링크. 의존 DLL은 OS 기본뿐 |
| NFR-5 | 실행 파일 크기 | 1 MB 미만 | 약 459 KB |
| NFR-6 | 긴 경로 | 260자 넘는 경로도 스캔 | 모든 열기에 `\\?\` 접두사 사용 |
| NFR-7 | HTML 안전성 | 파일 이름으로 스크립트나 HTML이 주입되지 않음 | JSON의 `</`를 이스케이프, innerHTML 출력은 `esc()` 처리 |

---

## 3. CLI 인터페이스

```
winstun [PATH] [OPTIONS]
```

| 옵션 | 기본값 | 설명 |
|---|---|---|
| `PATH` | `.` | 분석할 디렉토리. 상대 경로는 절대 경로로 바꾸고 끝의 `\`를 뗀다(드라이브 루트는 유지) |
| `-d, --depth N` | `4` | 트리 노드를 만들 깊이 |
| `-o, --output FILE` | `.\winstun-reports\<이름>_<YYYYMMDD_HHMM>.html` | HTML 경로. `.md`/`.json`은 같은 경로에서 확장자만 바꾼다 |
| `-r, --report` | 끔 | Markdown 리포트 |
| `-j, --json` | 끔 | 트리 JSON(들여쓰기 포함) |
| `--no-browser` | 끔 | 브라우저 자동 실행 끔 |
| `--no-dedup` | 끔 | 하드링크를 링크마다 계산 |
| `--threads N` | 논리 CPU 수 | rayon 워커 수 |
| `--lang en\|ko` | 자동 | 출력 언어 |
| `--scan-json FILE` | — | 스캔 결과와 통계만 기록하고 종료 |
| `-q, --quiet` | 끔 | 진행률과 요약 출력 끔 |
| `-V`, `-h` | — | 버전, 도움말 |

**기본 이름 규칙:** 폴더 이름의 공백은 `_`로 바꾼다. 드라이브 루트는 `C_drive`처럼 붙인다.

**종료 코드:** 성공 `0`. 인자 오류, 경로 없음, 쓰기 실패는 `1`. 접근 거부는 오류로 치지 않는다(FR-7).

---

## 4. 데이터 형식

### 4.1 트리 노드 (`-j`, HTML 내장 데이터)

```json
{ "name": "Windows", "path": "C:\\Windows", "size": 38029314598,
  "children": [ { "name": "WinSxS", "path": "C:\\Windows\\WinSxS", "size": 12805475736, "children": [] } ] }
```

| 필드 | 타입 | 의미 |
|---|---|---|
| `name` | string | 폴더 이름. 루트가 드라이브면 전체 경로 |
| `path` | string | 절대 경로(`\\?\` 없음) |
| `size` | u64 | **논리 크기**(EndOfFile) 합, 바이트 |
| `children` | Node[] | 크기 내림차순, `size > 0`만 |

레거시 Python `Scanner.scan()`의 출력과 형식이 같다.

### 4.2 스캔 결과 (`--scan-json`)

```json
{ "tree": { ... }, "count": 106654, "elapsed": 0.34, "alloc_total": 9894000000,
  "hardlinks_skipped": 153, "reparse_skipped": 0, "errors": 0 }
```

| 필드 | 의미 |
|---|---|
| `count` | 만난 디렉토리 항목 수(파일, 폴더, 건너뛴 링크 포함. `.`과 `..` 제외) |
| `elapsed` | 스캔 시간(초) |
| `alloc_total` | 집계한 파일들의 **디스크 할당 크기**(AllocationSize) 합. 압축 파일이나 스파스 파일은 논리 크기보다 작다 |
| `hardlinks_skipped` | 이미 센 파일 ID라서 0으로 처리한 항목 수 |
| `reparse_skipped` | 따라가지 않은 정션, 심볼릭 링크, 마운트 지점 수 |
| `errors` | 열거나 나열하지 못한 디렉토리 수 |

---

## 5. 동작 설계

### 5.1 스캔 흐름

```mermaid
flowchart TD
    A[루트 경로 정규화] --> B[scan_dir root, depth 0]
    B --> C["CreateFileW(\\?\path, FILE_LIST_DIRECTORY, BACKUP_SEMANTICS)"]
    C -->|실패| E[errors += 1, 빈 결과]
    C --> D["GetFileInformationByHandleEx(FileIdBothDirectoryInfo) 64KB 단위 반복"]
    D --> F{항목 종류}
    F -->|. / ..| D
    F -->|reparse + name-surrogate 태그| G[reparse_skipped += 1]
    F -->|디렉토리| H[subdirs에 추가]
    F -->|파일| I{dedup 켜짐 and FileId 이미 봄?}
    I -->|예| J[hardlinks_skipped += 1]
    I -->|아니오| K[size += EndOfFile, alloc += AllocationSize]
    H --> L{depth < max_depth?}
    L -->|예| M[rayon par_iter: scan_dir 자식, depth+1]
    L -->|아니오| N[rayon par_iter: size_only 자식]
    M --> O[size 0 제거, 크기 내림차순 정렬]
    N --> O
```

### 5.2 핵심 결정

| 결정 | 이유 | 대안과 기각 사유 |
|---|---|---|
| `FileIdBothDirectoryInfo`로 나열 | 한 번 호출로 약 64 KB 분량 항목과 **파일 ID**를 받는다. 하드링크를 판별하려고 파일을 따로 열 필요가 없다 | `FindFirstFileW`는 ID가 없어 파일마다 `CreateFile`을 해야 함 (Python 기준 10배 느림) |
| 재귀 + rayon `par_iter` | work-stealing으로 깊고 불균형한 트리도 고르게 나눈다 | 단일 스레드는 7.4 s로 Python보다 느렸음. 디렉토리 열기 지연이 병목 |
| 파일 ID 전역 집합(64 shard Mutex) | 경합을 줄이면서 구현이 단순하다 | 락 프리 집합은 복잡도에 비해 이득이 작음 |
| nlink를 보지 않고 모든 ID를 집합에 넣음 | 디렉토리 나열 정보에 링크 수가 없다. 항목당 8바이트라 400만 개도 약 64 MB | — |
| 정션을 따라가지 않음 | 순환과 중복 집계를 막는다 | Python 엔진은 정션을 따라가서 1.8 TB 볼륨을 2.96 TB로 집계했음 |
| 논리 크기를 트리에, 할당 크기를 합계에 | 사용자가 기대하는 "파일 크기"는 논리 크기다. 볼륨 대조용으로 할당 크기를 별도 제공 | 노드마다 할당 크기를 넣으면 JSON 크기가 2배 |
| HTML 템플릿을 `include_str!`로 내장 | 단일 exe 유지 | — |

### 5.3 비결정성

중복 제거가 켜져 있으면 여러 폴더에 링크된 파일의 크기는 **먼저 탐색된 폴더**에 붙는다. 병렬 탐색이라 실행마다 순서가 달라질 수 있다.

- **전체 합계는 항상 같다.**
- 폴더별 크기는 실행마다 링크된 파일 크기만큼 달라질 수 있다.
- 폴더 간 결과를 정확히 비교해야 하면 `--no-dedup`을 쓴다. 이 모드는 결정적이다.

---

## 6. 성능 기준선

측정 환경: NVMe SSD + SATA HDD, 24 논리 CPU, Windows 11. 캐시가 찬 상태에서 3회씩 측정.

| 트리 | 항목 수 | Python 기본 | Python `--dedup-hardlinks` | **winstun** |
|---|---:|---:|---:|---:|
| 프로젝트 트리 | 107k | 1.5–2.2 s | 111.8 s | **0.34 s** |
| 작업 폴더 | 806k | 34–37 s | — | **3.3 s** |
| HDD 볼륨 전체 | 640k | 20–26 s | — | **2.1 s** |
| 시스템 SSD 전체 | 4.1M | — | — | **56 s** (캐시 빈 상태 71–80 s) |

| 스레드 수 (HDD, 캐시 찬 상태) | 1 | 4 | 자동(24) |
|---|---:|---:|---:|
| 시간 | 25.0 s | 6.9 s | 2.2 s |

**한계:** HDD에서 캐시가 빈 첫 스캔은 디스크 헤드 탐색이 병목이다. 640k 항목에 약 104 s가 걸리고, 이 부분은 코드로 줄일 수 없다. → §9의 MFT 모드.

---

## 7. 검증

| 검증 | 방법 | 결과 (v0.2.0) |
|---|---|---|
| Python 엔진과 일치 | 같은 트리를 `--no-dedup`과 Python 기본 엔진으로 스캔한 뒤 노드 경로, 크기, 자식 수, 정렬을 모두 비교 | 노드 3,446개 **완전 일치** |
| 볼륨 대조 | 드라이브 루트 `alloc_total`과 `볼륨 크기 − 여유 공간` 비교 | 1,818.9 GB 대 1,819.9 GB |
| 단위 테스트 | `cargo test` — 크기 포맷, 천 단위 구분, 문자열 치환, `</script>` 이스케이프 | 4/4 통과 |
| HTML | 브라우저에서 렌더링, 클릭 드릴다운, 툴팁, 언어 확인 | 콘솔 오류 없음 |
| 배포 | `dumpbin /dependents` | kernel32, shell32, ntdll, OS API set만 사용 |

---

## 8. 모듈 구성

| 파일 | 책임 |
|---|---|
| `winstun-rs/src/main.rs` | CLI 파싱, 경로 정규화, 출력 경로, 콘솔 출력, 브라우저 실행, 탐색기 실행 시 대기 |
| `winstun-rs/src/scan.rs` | 병렬 스캐너, `Node`·`ScanResult` |
| `winstun-rs/src/output.rs` | 언어별 문자열, HTML·Markdown·JSON 생성, 포맷 유틸 |
| `winstun-rs/src/template.html` | D3 v7 선버스트 템플릿 (`__LANG__`, `__ROOT__`, `__DATA__`, `__STATS__`, `__I18N__` 등 치환) |
| `winstun-rs/.cargo/config.toml` | MSVC CRT 정적 링크 |
| `analyzer.py` | 레거시 Python 프론트엔드. `--engine auto`일 때 `winstun.exe --scan-json` 사용 |

---

## 9. 알려진 한계와 향후 과제

| 항목 | 현재 | 계획 |
|---|---|---|
| HDD 캐시가 빈 첫 스캔 | 디스크 탐색이 병목 | **MFT 직접 읽기 모드**: 관리자 권한으로 `$MFT`를 순차로 읽으면 수백만 파일도 몇 초 |
| D3 로딩 | 리포트를 열 때 `d3js.org` CDN 필요 | 선택 옵션으로 D3 내장(오프라인 리포트) |
| ReFS | 스캔은 되지만 하드링크 중복 제거는 꺼짐 (64비트 ID를 신뢰할 수 없음) | `FileIdExtdDirectoryInfo`(128비트)로 전환 |
| 하드링크 귀속 | 비결정적 (§5.3) | 2패스로 귀속 규칙 고정 (예: 경로 사전순 첫 위치) |
| 비교 | 스냅샷 1개 | 이전 JSON과 차이를 비교하는 리포트 |
