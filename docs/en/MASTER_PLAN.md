# SkyfSnap (`ss`) — Master Plan (Windows & macOS)

> **Language:** **English** | [Tiếng Việt](../MASTER_PLAN.md)  
> **Core Mission:** Build an ultra-fast, ultra-lightweight cross-platform screenshot and screen-recording utility inheriting the best of ShareX, Snipaste, and CleanShot X while eliminating the sluggishness of Windows Snipping Tool and the friction of macOS Screenshot. Targets **Windows 10/11** and **macOS 12.3+**, completing each milestone thoroughly before publishing **v1.0**.

---

## 1. Tech Stack Selection (Lightest & Cross-Platform Native)

To simultaneously hit **< 16 ms overlay launch**, **minimal idle RAM**, **< 5–8 MB installer size**, and **maximum shared cross-platform code**, the optimal architecture is **Rust Core + Thin Native OS Bridges**.

### Stack Comparison

| Criterion | **Rust + Native OS APIs (Chosen)** | C++20 + Native OS APIs | Tauri (Rust + WebView) | Electron / .NET (ShareX) |
| :--- | :--- | :--- | :--- | :--- |
| **Binary / Installer Size** | **~1–4 MB (Win) / ~5–7 MB (Mac)** | ~2–4 MB / ~5–7 MB | ~8–15 MB | 80–150+ MB |
| **Idle Memory (RAM)** | **~2–8 MB (Win) / ~10–15 MB (Mac)** | ~4–8 MB / ~10–15 MB | ~40–100 MB (WebView open) | 80–250+ MB |
| **Overlay Launch Speed** | **< 16 ms (instant, 1 frame)** | < 16 ms | 80–250 ms (DOM init) | 200–800 ms |
| **60fps Video Recording** | Hardware native (**0 MB FFmpeg**) | Hardware native | Native plugin / FFmpeg | Bundles FFmpeg (~90 MB) |
| **Win + Mac Maintainability** | **Excellent** (`cargo` workspace, `windows-rs`, `objc2`) | Complex (CMake + Xcode + Obj-C++) | Good for UI, weak for real-time graphics | Heavy, fails size/RAM goals |

**Core Principle:** ZERO WebView/Electron and ZERO bundled FFmpeg. Leverage built-in OS GPU capture, hardware H.264/AAC video encoding, pure-Rust codecs, and built-in offline OCR engines directly.

---

## 2. System Architecture (Clean Architecture)

The entire codebase enforces **Clean Architecture** at compile time via Cargo workspace boundaries and a 5-layer test pyramid. Related docs:
- Master Plan: [MASTER_PLAN.md](MASTER_PLAN.md)
- Clean Architecture & Code Structure: [ARCHITECTURE.md](ARCHITECTURE.md)
- 5-Layer Testing Strategy: [TESTING_STRATEGY.md](TESTING_STRATEGY.md)
- ShareX Analysis & Feature Proposals: [SHAREX_ANALYSIS_AND_PROPOSALS.md](SHAREX_ANALYSIS_AND_PROPOSALS.md)
- Progress & Benchmarks: [PROGRESS_STATUS.md](PROGRESS_STATUS.md)

```text
SkyfSnap/
├── Cargo.toml                  # Workspace manifest + release size/LTO profile
├── docs/                       # Project documentation (Vietnamese + en/ English)
├── crates/
│   ├── skyfsnap-domain/        # [Layer 1] Entities, Value Objects (0 external deps)
│   ├── skyfsnap-application/   # [Layer 2] Use Cases & Outbound Port Traits
│   ├── skyfsnap-adapters/      # [Layer 3] Pure Rust Cross-Platform Adapters (INI, Storage, Rasterizer, Codecs, QR, Stitcher)
│   ├── skyfsnap-infra-win/     # [Layer 4] Native Windows (Win32, DXGI, Direct2D, Media Foundation, WASAPI, WinRT OCR)
│   ├── skyfsnap-infra-mac/     # [Layer 4] Native macOS (AppKit, ScreenCaptureKit, Metal, VideoToolbox, Vision)
│   └── skyfsnap-testkit/       # [Test Only] Shared Fakes, Mocks & Fixtures
├── apps/
│   └── skyfsnap/               # [Composition Root] DI wiring, build.rs icon embedding & entry point
├── assets/                     # Master 1024px squircle icon & multi-res Windows ICO
├── packaging/
│   ├── windows/                # Inno Setup 6 (.iss), PowerShell Install/Uninstall, release packager
│   └── macos/                  # Info.plist, AppIcon.png, signing & notarization scripts
└── .github/workflows/          # CI (fmt, clippy, test, build) & automated Release workflow
```

---

## 3. Instant `ss` Quick-Launch Alias (Windows & macOS)

- **Windows:**
  1. CamelCase product name **`SkyfSnap`** (Windows Search natively matches `S` + `S` = `ss`).
  2. Start Menu shortcut with `ss` keyword metadata.
  3. Per-user Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\ss.exe` pointing to `skyfSnap.exe` (instant launch via `Win+R` → `ss` or Windows Search).
- **macOS:**
  1. `CFBundleDisplayName = SkyfSnap` (Spotlight matches CamelCase `S` + `S` = `ss`).
  2. `MDItemKeywords` in `Info.plist` containing `ss`, `screenshot`, `snip`, `SkyfSnap`.
  3. Optional CLI symlink `/usr/local/bin/ss` (or `/opt/homebrew/bin/ss`).

---

## 4. Milestone Roadmap (Definition of Done)

| Milestone | Phase | Status | Definition of Done & Verified Results |
| :--- | :--- | :--- | :--- |
| **M0** | Foundation & Ultra-Light Tray Daemon | ✅ Done | Tray + Global Hotkeys + `WH_KEYBOARD_LL` Win11 `PrintScreen` hook + Single-Instance IPC (`4 ms`) + `ss` alias + Win/Mac CI. |
| **M1** | Instant Capture & Smart Region | ✅ Done | Multi-monitor HiDPI PerMonitorV2 capture + Direct2D/DirectWrite overlay + Smart Window Detect + Instant Copy on Release (`CF_DIB` + `PNG`) + Capture Last Region + 11×11 Magnifier & Color Picker (`C`) + Pure-Rust PNG/WebP/JPEG. |
| **M2** | Preview & Vector Annotation Editor | ✅ Done | Light/Dark Mode HiDPI 4K Editor (Direct2D/DirectWrite + WIC 1:1 Export): `Pen`, `Highlight`, `Arrow`, `Box`, Unicode/Vietnamese `Text`, auto `1-2-3` step badges, Mosaic `Blur`, `Spotlight`, Paint-style size slider (`1–24px`), infinite Undo/Redo, Auto-Sync Clipboard, default `14px` rounded corners. |
| **M3** | Power Utilities (Pin, OCR, Smart Redact, Beautifier) | ✅ Done (Win) | 6-preset Mesh-gradient/Transparent Showcase Beautifier, Pin to Screen + Ghost Click-Through (`G` / hold `Alt`), Offline Vietnamese OCR (`Windows.Media.Ocr`) + 1-Click Smart Redact (`Che PII`), Pure-Rust QR Scanner (`rqrr`), Disk-Backed Quick History (`history.jsonl`), Native Shell Drag & Drop Toast (`SHDoDragDrop`). |
| **M4** | High-Quality Ultra-Small Video & Compact GIF | ✅ Done (Win) | Windows Media Foundation H.264 Main Profile GPU encoding + WASAPI Loopback System Audio (AAC 128 kbps) + FastStart MP4 + Adaptive VFR + Pure-Rust Compact GIF + Auto-copy MP4/GIF to Clipboard (`CF_HDROP`) + `WDA_EXCLUDEFROMCAPTURE` HUD (0 MB FFmpeg). |
| **M5** | Scrolling Capture, CLI Hook & Unified UX | ✅ Done (Win) | Unified `PrintScreen` Mode Pill Bar (1 key for the entire app) + 2-Row Preview Editor + Live Control Hub & Interactive Hotkey Editor + Automated Scrolling Capture (auto-ignores sticky top/bottom headers) + External CLI Action Hook (`post_action_command`). |
| **M6** | Hardening, Profiling & Leak Verification | ✅ Done (Win) | **`894.50 KB`** EXE with embedded multi-res icon (< 5 MB budget), **`1.94 MB`** Private / **`5.51 MB`** Working Set idle RAM (< 8 MB budget); **`71/71` tests PASS** including 100-cycle zero-leak stress test, 4K UHD stress test, and H.264+AAC MP4 contract test. |
| **M7** | Packaging, Signing & Publish v1.0 | 🔄 Win Done / Mac Next | ✅ Windows: **`skyfSnap-v0.1.0-windows-x64-portable.zip` (`510 KB`)**, standalone EXE, Inno Setup `skyfSnap.iss`, PowerShell Install/Uninstall, `SHA256SUMS.txt`, automated `.github/workflows/release.yml`. ⬜ macOS: Native bridge (`ScreenCaptureKit`/`AppKit`/`VideoToolbox`/`Vision`) + Apple Developer ID Signing & Notarization + Universal `.dmg`. |
