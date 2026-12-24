<p align="center">
  <img src="assets/skyfSnap_icon.png" alt="SkyfSnap Icon" width="128" height="128" />
</p>

<h1 align="center">SkyfSnap (<code>ss</code>)</h1>

<p align="center">
  <strong>Ultra-fast, ultra-lightweight native screenshot &amp; screen-recording tool for Windows 10/11</strong> (macOS version in development)<br/>
  Built with strict <strong>Clean Architecture</strong> in <strong>Rust + Native OS APIs</strong> — <em>0 MB FFmpeg &bull; 0 Electron / WebView</em>
</p>

<p align="center">
  <strong>English</strong> &nbsp;|&nbsp; <a href="README.vi.md">Tiếng Việt</a>
</p>

<p align="center">
  <code>~980 KB EXE</code> &bull; <code>~568 KB Portable ZIP</code> &bull; <code>~1.9 MB Private RAM</code> &bull; <code>4 ms IPC</code> &bull; <code>90/90 Tests</code>
</p>

<p align="center">
  <img src="docs/images/en/editor.png" alt="Preview editor with a highlighted title, box, step badges, arrow, text and blurred emails" width="860" />
</p>

---

## Why SkyfSnap (`ss`)?

| Metric | **SkyfSnap (`ss`)** | Windows Snipping Tool | ShareX |
| :--- | :---: | :---: | :---: |
| **Binary / Installer Size** | **~980 KB EXE / ~568 KB ZIP** | Heavy UWP / WinAppSDK | ~100 MB + ~90 MB FFmpeg |
| **Idle Memory (RAM)** | **~1.9 MB Private / ~5.5 MB WS** | 50–120 MB | 25–60 MB (150+ MB active) |
| **Win11 `PrintScreen` Hijack** | **Yes (1 key for everything)** | Default | Complex setup |
| **Hardware H.264 + Audio** | **Native GPU/AAC (0 MB FFmpeg)** | Slow, large files | Requires ~90 MB FFmpeg |
| **Instant Chat Sharing** | **Auto-copy PNG &amp; MP4 (`CF_HDROP`)** | Images only | Manual workflow setup |

---

## Key Features (Only 1 Hotkey to Remember: `PrintScreen`)

- **Unified `PrintScreen` Mode Bar:** Press `PrintScreen` (or `Alt+A`, or type `ss` in Windows Search / `Win+R`) to switch in 1 click between **Capture**, **Record Video/GIF**, **Scrolling Capture**, **OCR / QR**, **Pin Clipboard**, and **Settings**.
- **Instant Multi-Monitor 4K Capture (HiDPI PerMonitorV2):** Shadow-free Smart Window detection, 11×11 pixel magnifier loupe, live Color Picker (`C` copies `#RRGGBB`), and Capture Last Region (`Ctrl+Shift+L`).
- **Preview &amp; Vector Editor (Light / Dark Mode):**
  - **Everything you draw stays editable:** drag to move, resize with handles, recolor, double-click text to edit, `Delete` to remove; `Select` tool (`V`).
  - 8 markup tools: `Pen`, `Highlight`, `Arrow`, `Box`, **Unicode/Vietnamese `Text`**, auto-incrementing **`1-2-3` step badges**, `Blur` mosaic, and `Spotlight`.
  - **Paint-Style Stroke Size Slider (`1px`–`24px`)** via drag, mouse wheel, or `[` / `]`.
  - **1-Click Showcase Background Beautifier:** 5 mesh gradients (Aurora, Sunset, Ocean, Mist, Midnight) &amp; Transparent + layered soft shadow + smooth `14px` rounded corners by default.
  - Infinite Undo/Redo + **Auto-Sync Clipboard** after every edit.
- **Ultra-Small, Crisp Hardware Video &amp; Compact GIF:**
  - **Windows Media Foundation H.264 Main Profile (GPU)** + **WASAPI Loopback System Audio (AAC 128 kbps)** + **FastStart MP4** (`moov` before `mdat`) + **Adaptive VFR** (skips static frames for razor-sharp UI text at minimal file size).
  - **Pure-Rust Compact GIF** + **Auto-copy MP4/GIF to Clipboard (`CF_HDROP`)** so you can `Ctrl+V` videos straight into Discord, Slack, Telegram, or Zalo.
  - Floating Mini-Bar HUD excluded from recordings (`WDA_EXCLUDEFROMCAPTURE`).
- **Everyday Power Utilities:**
  - **Pin to Screen + Ghost Click-Through Mode:** Always-on-top floating screenshots with wheel zoom, `Ctrl+wheel` opacity, and **`G`** for click-through Ghost mode (hold **`Alt`** to grab/un-ghost).
  - **Offline Native OCR (`Windows.Media.Ocr`) + 1-Click Smart Redact (`Che PII`):** Automatically detects and blurs emails, phone numbers, IPv4 addresses, JWTs, API keys (`sk-`, `ghp_`, `AKIA`, `Bearer ...`), and 16-digit card numbers.
  - **Pure-Rust QR Scanner (`rqrr`)**, **Smart Scrolling Capture** (auto-ignores sticky top headers &amp; bottom footers), **Disk-Backed Quick History (`history.jsonl`, 0 MB idle RAM)**, **Native Shell Drag &amp; Drop Toast**, and **External CLI Action Hook (`post_action_command`)**.

---

## Screenshots

> The report shown is sample data. The interface is available in English and Vietnamese: **Settings → System → Language**.

### One key, every capture mode

`PrintScreen` freezes the screen and shows the mode bar: capture, record video, scroll, OCR / QR, pin and settings. Drag to select; the magnifier shows the exact pixel and its color.

<p align="center">
  <img src="docs/images/en/mode-bar.png" alt="Mode bar with the six capture modes" width="620" />
</p>
<p align="center">
  <img src="docs/images/en/capture.png" alt="Selecting a chart on screen, with the size label and pixel magnifier" width="760" />
</p>

### Backdrops

Aurora, Sunset, Ocean, Mist, Midnight and Transparent. Off by default; press `G` in the editor to add one.

<p align="center">
  <img src="docs/images/backdrops.png" alt="The same screenshot on each of the six backdrops" width="860" />
</p>

### Settings, light and dark

<p align="center">
  <img src="docs/images/en/settings-backdrop.png" alt="Backdrop settings in the light theme" width="49%" />
  <img src="docs/images/en/settings-hotkeys.png" alt="Shortcut settings in the dark theme" width="49%" />
</p>

---

## Quick Install (Windows 10/11)

1. Download `skyfSnap-v0.1.2-windows-x64-portable.zip` (or `skyfSnap-v0.1.2-windows-x64-setup.exe`) from **Releases**.
2. Extract and right-click **`Install-skyfSnap.ps1` → Run with PowerShell** (per-user, no Admin required; registers `ss` alias &amp; login startup) — or launch `skyfSnap.exe` directly in Portable mode.
3. Press **`PrintScreen`** and snap away!

---

## Build &amp; Test from Source

```powershell
# Format check, strict clippy (-D warnings), and full 90-test suite (incl. 100x leak & 4K stress tests)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Build optimized release binary & assemble dist\ distribution artifacts
.\packaging\windows\build_release.ps1
```

## Documentation

| Document | English | Tiếng Việt |
| :--- | :--- | :--- |
| **Master Plan (M0–M7)** | [docs/en/MASTER_PLAN.md](docs/en/MASTER_PLAN.md) | [docs/MASTER_PLAN.md](docs/MASTER_PLAN.md) |
| **Clean Architecture &amp; Structure** | [docs/en/ARCHITECTURE.md](docs/en/ARCHITECTURE.md) | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) |
| **5-Layer Testing Strategy** | [docs/en/TESTING_STRATEGY.md](docs/en/TESTING_STRATEGY.md) | [docs/TESTING_STRATEGY.md](docs/TESTING_STRATEGY.md) |
| **ShareX Analysis &amp; Feature Proposals** | [docs/en/SHAREX_ANALYSIS_AND_PROPOSALS.md](docs/en/SHAREX_ANALYSIS_AND_PROPOSALS.md) | [docs/SHAREX_ANALYSIS_AND_PROPOSALS.md](docs/SHAREX_ANALYSIS_AND_PROPOSALS.md) |
| **Current Progress &amp; Benchmarks** | [docs/en/PROGRESS_STATUS.md](docs/en/PROGRESS_STATUS.md) | [docs/PROGRESS_STATUS.md](docs/PROGRESS_STATUS.md) |

---

<p align="center">
  <strong>Copyright © 2027 <a href="https://skyf.vn">@skyf.vn</a></strong> &bull; Licensed under the <a href="LICENSE">MIT License</a>
</p>
