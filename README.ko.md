<p align="center">
  <img src="assets/banner.png" alt="WinSTun — 디스크를 먹는 범인을 몇 초 만에." width="100%">
</p>

<p align="center">
  <a href="https://github.com/JJHbrams/window-storage-tuner/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/JJHbrams/window-storage-tuner?color=f0a030"></a>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4">
  <img alt="Size" src="https://img.shields.io/badge/exe-~0.5%20MB-2ea44f">
  <img alt="Rust" src="https://img.shields.io/badge/built%20with-Rust-b7410e">
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-MIT-blue"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <b>한국어</b>
</p>

---

**WinSTun**은 폴더나 드라이브 전체를 스캔해서 공간이 어디에 쓰였는지 계산하고, 결과를 브라우저에서 확대할 수 있는 선버스트 지도로 보여줍니다. 설치할 것 없이 0.5 MB짜리 exe 하나로 동작합니다. 하드링크는 한 번만 세기 때문에 합계가 디스크의 실제 사용량과 맞습니다.

<p align="center">
  <img src="assets/screenshot.png" alt="WinSTun 인터랙티브 선버스트 리포트" width="100%">
</p>

## 왜 WinSTun인가

| | |
|---|---|
| ⚡ **빠름** | 64만 항목을 **2.1초**, 411만 항목을 1분 안에 스캔합니다(캐시가 찬 상태 기준). 폴더 목록을 64 KB 단위로 한 번에 읽고, 모든 코어에서 병렬로 탐색합니다. |
| 🎯 **정확함** | **하드링크는 한 번만** 세서 conda, pnpm, WinSxS가 부풀려지지 않습니다. **정션과 심볼릭 링크는 따라가지 않아서** 같은 데이터를 두 번 세거나 순환에 빠지지 않습니다. 1.8 TB 볼륨에서 Windows가 보고한 사용량과의 오차는 0.05%였습니다. |
| 🗺️ **시각적** | 확대 가능한 선버스트, 경로 표시줄, 크기순 사이드바, 툴팁을 HTML 파일 하나에 담았습니다. |
| 🤖 **LLM 친화적** | `-r` 옵션을 주면 상위 40개 표, 트리, 분석 요청 문구가 담긴 Markdown 리포트를 만듭니다. Claude나 ChatGPT에 붙여넣으면 정리 방안을 받을 수 있습니다. |
| 📦 **설치 불필요** | C 런타임을 정적으로 링크한 exe 하나입니다. .NET, VC++ 재배포 패키지, Python이 없어도 동작합니다. |
| 🌐 **2개 언어** | Windows UI 언어에 맞춰 한국어와 영어 중 하나를 자동으로 고릅니다. |

## 빠른 시작

1. **[Releases](https://github.com/JJHbrams/window-storage-tuner/releases/latest)** 에서 `winstun-<버전>-x86_64-windows.zip`을 받아 압축을 풉니다.
2. 아래처럼 실행합니다.

```powershell
# 폴더를 winstun.exe 위로 드래그하거나:
winstun C:\Users\me

# 드라이브 전체를 깊이 5로 분석하고 LLM 리포트도 만들기 (브라우저는 열지 않음)
winstun D:\ --depth 5 --report --no-browser
```

결과는 `.\winstun-reports\<폴더명>_<YYYYMMDD_HHMM>.html`에 저장됩니다. 옵션을 주면 같은 이름으로 `.md`, `.json`도 함께 저장됩니다.

## 옵션

| 옵션 | 기본값 | 설명 |
|---|---|---|
| `PATH` | `.` | 분석할 폴더 또는 드라이브 |
| `-d, --depth N` | `4` | 차트에 그릴 깊이. 더 깊은 폴더도 크기 합산에는 포함됩니다 |
| `-o, --output FILE` | 자동 | HTML 저장 경로 |
| `-r, --report` | 끔 | LLM 분석용 Markdown 리포트 |
| `-j, --json` | 끔 | 디렉토리 트리 원본 JSON |
| `--no-browser` | 끔 | 브라우저를 열지 않음 |
| `--no-dedup` | 끔 | 하드링크를 링크마다 따로 셈 |
| `--threads N` | CPU 수 | 작업 스레드 수. HDD 부하를 줄이려면 낮추세요 |
| `--lang en\|ko` | 자동 | 출력 언어 |
| `-q, --quiet` | 끔 | 진행률 출력 숨김 |

## 벤치마크

캐시가 찬 상태에서 3회씩 측정했습니다. 측정 환경은 NVMe와 SATA HDD, 24 논리 CPU이고, 비교 대상은 이 도구의 원래 Python 버전입니다.

| 대상 | 항목 수 | Python | Python + 하드링크 중복 제거 | **WinSTun** |
|---|---:|---:|---:|---:|
| 프로젝트 폴더 | 10.7만 | 1.5–2.2 s | 111.8 s | **0.34 s** |
| 작업 폴더 | 80.6만 | 34–37 s | — | **3.3 s** |
| 데이터 HDD 전체 | 64만 | 20–26 s | — | **2.1 s** |
| 시스템 SSD 전체 | 411만 | — | — | **56 s** |

> 재부팅 직후 HDD를 처음 스캔할 때는 디스크 헤드 탐색 때문에 느립니다(64만 항목에 약 100초). 두 번째 실행부터는 OS 캐시를 써서 빨라집니다.

## 동작 원리

```mermaid
flowchart LR
    A[winstun PATH] --> B["폴더마다<br/>GetFileInformationByHandleEx<br/>(FileIdBothDirectoryInfo)"]
    B --> C{항목}
    C -->|정션 / 심볼릭 링크| D[건너뜀]
    C -->|폴더| E[병렬 탐색<br/>rayon work-stealing]
    C -->|파일| F{이미 본 파일 ID?}
    F -->|예| G[하드링크 → 0]
    F -->|아니오| H[크기 합산]
    E --> I[크기 트리]
    H --> I
    I --> J[HTML 선버스트]
    I --> K[Markdown 리포트]
    I --> L[JSON]
```

폴더 목록을 읽을 때 각 파일의 NTFS 파일 ID가 함께 오기 때문에, 하드링크를 판별하는 데 시스템 호출이 추가로 들지 않습니다. 같은 작업을 Python의 `os.stat()`으로 하면 약 300배 느렸습니다.

## 문서

- 📘 **[사용 설명서](docs/MANUAL.md)**: 차트 읽는 법, 논리 크기와 할당 크기, 하드링크, 문제 해결
- 📐 **[기능 명세](docs/SPEC.md)**: 요구사항, 데이터 형식, 설계 결정, 검증
- 📝 **[변경 이력](CHANGELOG.md)**

## 소스에서 빌드

```powershell
git clone https://github.com/JJHbrams/window-storage-tuner
cd window-storage-tuner\winstun-rs
cargo build --release      # → target\release\winstun.exe
```

원래의 단일 파일 Python 버전(`analyzer.py`)도 함께 들어 있습니다. `winstun.exe`가 빌드돼 있으면 Python 버전도 그 스캐너를 씁니다.

## 한계

- Windows 전용입니다. 하드링크 중복 제거는 NTFS 볼륨에만 적용됩니다. FAT/exFAT에는 하드링크가 없고, ReFS는 스캔은 되지만 아직 하드링크를 중복으로 셉니다.
- HTML 리포트를 열 때 D3.js를 CDN에서 불러오므로 인터넷 연결이 필요합니다.
- 중복 제거가 켜져 있으면, 여러 폴더가 공유하는 하드링크 파일이 어느 폴더에 계산될지는 실행마다 달라질 수 있습니다. 전체 합계는 변하지 않습니다.

## 라이선스

[MIT](LICENSE)
