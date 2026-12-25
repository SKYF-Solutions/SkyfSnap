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
  <code>~640 KB EXE</code> &bull; <code>~380 KB Portable ZIP</code> &bull; <code>~2 MB Private RAM</code> &bull; <code>4 ms IPC</code> &bull; <code>93/93 Tests</code>
</p>

<p align="center">
  <img src="docs/images/en/editor.png" alt="Preview editor with a highlighted title, box, step badges, arrow, text and blurred emails" width="860" />
</p>

---

## Why SkyfSnap (`ss`)?

| | **SkyfSnap (`ss`)** |
| :--- | :--- |
| **App** | ~1.1 MB, a single `.exe` with nothing else to install |
| **Download** | ~790 KB zip, no admin rights needed |
| **Idle memory** | ~3.4 MB private (~2.2 MB with version notices off) |
| **Video** | H.264 + system audio through Windows Media Foundation, no FFmpeg |
| **Sharing** | Images and videos are copied automatically: press `Ctrl+V` in your chat app |
| **Privacy** | Screenshots never leave your computer; OCR and redaction run offline. The only network use is asking GitHub once a day for a new version, which you can turn off |
| **License** | Free and open source (MIT) |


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
- **Screen Recording to MP4 or GIF** (`Ctrl+Shift+R`, [see how it works](#record-your-screen)):
  - **Windows Media Foundation H.264 Main Profile (GPU)** + **WASAPI Loopback System Audio (AAC 128 kbps)** + **FastStart MP4** (`moov` before `mdat`) + **Adaptive VFR** (skips static frames for razor-sharp UI text at minimal file size).
  - **Pure-Rust Compact GIF** + **Auto-copy MP4/GIF to Clipboard (`CF_HDROP`)** so you can `Ctrl+V` videos straight into Discord, Slack, Telegram, or Zalo.
  - Floating Mini-Bar HUD excluded from recordings (`WDA_EXCLUDEFROMCAPTURE`).
- **Everyday Power Utilities:**
  - **Pin to Screen + Ghost Click-Through Mode:** Always-on-top floating screenshots with wheel zoom, `Ctrl+wheel` opacity, and **`G`** for click-through Ghost mode (hold **`Alt`** to grab/un-ghost).
  - **Offline OCR, Vietnamese included + 1-Click `Auto redact`:** Automatically detects and blurs emails, phone numbers, IPv4 addresses, JWTs, API keys (`sk-`, `ghp_`, `AKIA`, `Bearer ...`), and 16-digit card numbers. Check the image before sending, as some text can be missed. Windows has no Vietnamese OCR, so the app brings its own small reader; other languages use the ones installed in Windows.
  - **Pure-Rust QR Scanner (`rqrr`)**, **Smart Scrolling Capture** (auto-ignores sticky top headers &amp; bottom footers), **Capture Log (`history.jsonl`; no viewer in the app yet)**, **Native Shell Drag &amp; Drop Toast**, and **External CLI Action Hook (`post_action_command`)**.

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

### Record your screen

Press `Ctrl+Shift+R`, or `PrintScreen` and choose **Record video**, then drag over the area to record.

<p align="center">
  <img src="docs/images/en/record-select.png" alt="Selecting an area to record, with an orange-red frame" width="760" />
</p>

A small bar shows the time and lets you pause, stop or cancel. It never appears in the video. Keys: `Space` pauses, `Enter` or `F9` stops, `Esc` cancels.

<p align="center">
  <img src="docs/images/en/record-bar.png" alt="Recording bar with time, format, size and the Pause, Stop and Cancel buttons" width="500" />
</p>

When you stop, the file is saved and copied, so `Ctrl+V` sends it in Zalo, Discord or Slack.

| Style | Best for |
| :--- | :--- |
| **For chat**: MP4, 30 fps | Small files with sharp on-screen text |
| **Smooth 60fps**: MP4, 60 fps | Demos and fast motion |
| **Animated GIF**: 12 fps, no sound | Short loops inside a chat |

MP4 records what your speakers play; the microphone is not recorded. The mouse pointer can be shown or hidden.

<p align="center">
  <img src="docs/images/en/settings-video.png" alt="Record video settings with the three styles" width="760" />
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

1. Download `skyfSnap-v0.1.4-windows-x64-portable.zip` from [**Releases**](https://github.com/SKYF-Solutions/SkyfSnap/releases/latest). v0.1.4 has no `setup.exe`, because Microsoft Defender still flags the installer by mistake; updating with the zip works over any earlier version.
2. Extract and right-click **`Install-skyfSnap.ps1` → Run with PowerShell** (per-user, no Admin required; registers `ss` alias &amp; login startup) — or launch `skyfSnap.exe` directly in Portable mode.
3. Press **`PrintScreen`** and snap away!

---

### Antivirus says it is dangerous?

When the v0.1.4 `.exe` was scanned on VirusTotal on 25 December 2026, 3 of 69 engines flagged it: Bkav Pro, SecureAge and Trapmine. Microsoft Defender did not. We believe these are false positives: the app is new and unsigned, and it captures the screen and registers global hotkeys, which can look suspicious. The source is public, GitHub builds the files from it, and you can check them against `SHA256SUMS.txt`. If your antivirus blocks the app and you are not comfortable with that, do not turn the antivirus off: wait for a later version or build it from source.

Microsoft Defender has flagged v0.1.3 as `Trojan:Win32/Wacatac.B!ml`. The `!ml` ending means a machine-learning guess, not a match with a known virus, and it is common for new unsigned apps. You can check for yourself: each release is built from this source code by GitHub Actions, `SHA256SUMS.txt` lists the exact files, and you can scan them on [VirusTotal](https://www.virustotal.com). If you would rather not trust a flagged file, wait for a version Defender accepts or build it from source.

---

## Build &amp; Test from Source

```powershell
# Format check, strict clippy (-D warnings), and full 134-test suite (incl. 100x leak & 4K stress tests)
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
  <strong>Copyright © 2027 <a href="https://skyf.vn">@skyf.vn</a></strong> &bull; Licensed under the <a href="LICENSE">MIT License</a>. Vietnamese text model from <a href="https://github.com/tesseract-ocr/tessdata_fast">Tesseract</a>, <a href="crates/skyfsnap-ocr/model/LICENSE">Apache 2.0</a>
</p>
