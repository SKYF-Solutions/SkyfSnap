# SkyfSnap (`ss`) — Project Progress & Benchmarks

> **Language:** **English** | [Tiếng Việt](../PROGRESS_STATUS.md)  
> **Last Updated:** 2026-12-23  
> **Current Version:** `v0.1.1` — **Windows x64 complete from M0 → M7 (Release-ready!)**; macOS native bridge & Apple Developer signing/notarization up next.

---

## 1. Latest Measured Benchmarks (Windows x64 Release)

| Metric | v1.0 Target | Verified Result | Status |
| :--- | :--- | :--- | :--- |
| **`skyfSnap.exe` Release Binary (with embedded multi-res icon)** | < 5 MB | **`894.50 KB` (`0.87 MB`)** | ✅ ~5.7x under budget (0 MB FFmpeg, 0 WebView) |
| **Portable Distribution ZIP (`dist/`)** | < 5 MB | **`510.17 KB` (`0.50 MB`)** | ✅ ~380x lighter than ShareX + FFmpeg |
| **Idle RAM — Private Memory** | — | **`1.94 MB`** | ✅ Ultra-light |
| **Idle RAM — Working Set** | < 8 MB | **`5.51 MB`** (`193` handles) | ✅ Under budget |
| **Single-Instance IPC (`ss` / `--ping`)** | < 20 ms | **`4 ms`** | ✅ Instant |
| **Test & Quality Gates** | 0 warnings, 0 leaks | **`71/71` tests PASS**, `clippy -D warnings` clean, 0 GDI/USER/Handle leaks across 100 stress cycles, 4K UHD verified | ✅ 100% Green |

---

## 2. Completed on Windows x64 (M0 → M7)

- [x] **M0 — Foundation & Ultra-Light Tray Daemon:** 4-layer Clean Architecture (`#![forbid(unsafe_code)]`), System Tray, Global Hotkeys, `WH_KEYBOARD_LL` Win11 `PrintScreen` interceptor, `ss` alias (`App Paths` + Start Menu), `4 ms` IPC, `Win32MemoryTrimmer`.
- [x] **M1 — Instant Capture & Smart Region:** Multi-monitor HiDPI PerMonitorV2 (`5760×1440`+), DWM shadow-free Smart Window Detect, 11×11 Magnifier, Color Picker (`C`), `CaptureLastRegion`, **Unified `PrintScreen` Mode Pill Bar** (1 key for every mode).
- [x] **M2 — Preview & Vector Editor (Light/Dark Mode, 2-Row Toolbar):** `Pen`, `Highlight`, `Arrow`, `Box`, Unicode/Vietnamese `Text`, `1-2-3` badges, `Blur`, `Spotlight`, **Paint-style Stroke Slider (`1px`–`24px`)** (drag / wheel / `[` `]`), 6 direct BG color swatches, infinite Undo/Redo, Auto-Sync Clipboard, default `14px` rounded corners.
- [x] **M3 — Power Utilities:** 6-preset Mesh-gradient/Transparent Showcase Beautifier, **Pin to Screen + Ghost Click-Through (`G` / hold `Alt`)**, **Offline Vietnamese/English OCR (`Windows.Media.Ocr`) + 1-Click `Che PII` Smart Redact**, **Pure-Rust QR Scanner (`rqrr`)**, **Quick History (`history.jsonl`)**, **Native Shell Drag & Drop Toast (`SHDoDragDrop`)**.
- [x] **M4 — Hardware Video & Compact GIF:** Windows Media Foundation H.264 Main Profile + **WASAPI Loopback System Audio (AAC 128 kbps)** + FastStart MP4 + Adaptive VFR + Pure-Rust Compact GIF + Auto-copy MP4/GIF to Clipboard (`CF_HDROP`) + `WDA_EXCLUDEFROMCAPTURE` HUD.
- [x] **M5 — Scrolling Capture & Power Tools:** Automated Scrolling Capture with sticky header/footer removal (`PureRustScrollStitcher`), External CLI Action Hook (`post_action_command`), Live Control Hub & interactive Hotkey Editor.
- [x] **M6 — Hardening & Stress Tests:** 100-cycle zero-leak stress test (`win32_hardening_stress.rs`), 4K UHD pipeline stress test (`hardening_4k_tests.rs`), real Media Foundation H.264 + AAC MP4 contract test (`win32_video_contract.rs`).
- [x] **M7 (Windows) — Branding, Icon & Packaging:**
  - 4×4 MSAA Squircle icon (`assets/skyfSnap_icon.png`, multi-res `assets/skyfSnap.ico`, `packaging/macos/AppIcon.png`) embedded into `skyfSnap.exe`, Title Bars, Taskbar, Tray, and Installer.
  - Official metadata & copyright (`ProductName = SkyfSnap`, `CompanyName = @skyf.vn`, `Copyright © 2027 @skyf.vn`, `LICENSE`).
  - Release artifacts: `SkyfSnap-v0.1.0-windows-x64.exe`, `skyfSnap-v0.1.0-windows-x64-portable.zip`, `SHA256SUMS.txt`, `skyfSnap.iss` (Inno Setup 6), `Install-skyfSnap.ps1` / `Uninstall-skyfSnap.ps1`, automated `.github/workflows/release.yml`.

---

## 3. Final Remaining Track Before Cross-Platform v1.0

- [ ] **macOS Native Bridge (`crates/skyfsnap-infra-mac`) & Apple Developer Signing/Notarization:**
  - Implement native bridges for macOS 12.3+ (`ScreenCaptureKit`, `AppKit` Overlay/Editor/Pin, `VideoToolbox` H.264/AAC, `Vision` Offline OCR).
  - Package Universal `.app` (Apple Silicon + Intel) + Developer ID Signing + Apple Notarization + `.dmg`.
