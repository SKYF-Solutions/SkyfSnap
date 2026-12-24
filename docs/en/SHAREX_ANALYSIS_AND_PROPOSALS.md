# ShareX Feature Analysis & Product Proposals for SkyfSnap (`ss`)

> **Language:** **English** | [Tiếng Việt](../SHAREX_ANALYSIS_AND_PROPOSALS.md)  
> **References:** [MASTER_PLAN.md](MASTER_PLAN.md) · [ARCHITECTURE.md](ARCHITECTURE.md)  
> **Objective:** Dissect ShareX's feature set, benchmark it against Windows Snipping Tool, macOS Screenshot, Snipaste, and CleanShot X, and define a disciplined **Tier 1 (Must-Build)**, **Tier 2 (Differentiators)**, and **Tier 3 (Explicitly Dropped)** matrix that keeps SkyfSnap under **< 5–8 MB** and **< 8–15 MB idle RAM**.

---

## Executive Summary

ShareX is the legendary Swiss-army knife of Windows screen capture, but a decade of feature accumulation turned it into a heavyweight **~100 MB .NET 9.0 self-contained runtime + ~70–120 MB FFmpeg** package with deeply nested settings menus and Windows-only roots.

Meanwhile, a clear gap exists across modern screenshot tools:
- **Windows Snipping Tool:** Built-in, but sluggish UWP startup, no Pin-to-Screen, no Beautifier, limited annotations.
- **macOS Screenshot:** Clean, but awkward for fast annotation, no Scrolling Capture, no Pin-to-Screen, poor system audio/GIF UX.
- **Snipaste:** Best-in-class Pin-to-Screen and speed, but closed-source, freemium, no video/OCR/Beautifier.
- **CleanShot X:** Gold-standard UX (Quick Overlay, Drag & Drop Toast, Beautifier, Scrolling, Video), but **macOS-only and paid (\$29+)**.

**SkyfSnap (`ss`) Winning Positioning:**  
*Snipaste-grade speed & Pin-to-Screen + CleanShot X polish & Drag-Drop Toast + ShareX's core power features (Step 1-2-3, Smart Scrolling, Last Region, External CLI Hook) — compiled to a **< 1 MB native Rust binary** with **0 MB FFmpeg** and **0 MB WebView**.*

---

## 1. Competitor Comparison Matrix

| Criterion | **ShareX** | **Windows Snipping Tool** | **macOS Screenshot** | **Snipaste** | **CleanShot X** | **SkyfSnap (`ss`)** |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Platforms** | Windows *(Mac/Linux preview)* | Windows 10/11 | macOS | Win / Mac / Linux | macOS only | **Windows 10/11 & macOS 12.3+** |
| **License** | Free, Open Source | Built-in | Built-in | Free / Paid Pro | Paid (\$29+) | **Free, Open Source (MIT)** |
| **Install Footprint** | ~100 MB + ~90 MB FFmpeg | Built-in (heavy UWP) | Built-in | ~25–45 MB | ~50–70 MB | **~894 KB EXE / ~510 KB ZIP** |
| **Idle Memory (RAM)** | 25–60 MB (150+ MB active) | 50–120 MB | ~15–30 MB | 20–45 MB | 50–120 MB | **~1.9 MB Private / ~5.5 MB WS** |
| **Overlay Latency** | 50–150 ms | 250–600 ms | ~30 ms | < 20 ms | < 25 ms | **Instant (< 16 ms / 1 frame)** |
| **Annotation & Step 1-2-3** | Rich but cluttered | Basic separate window | Basic Preview | Good vector | Excellent | **2-Row Direct2D Editor + Paint Slider + Step 1-2-3** |
| **Pin to Screen** | Basic | None | None | Best in class | Good | **Zoom / Opacity / Ghost Click-Through (`G`)** |
| **1-Click Beautifier** | Manual effects | None | None | None | Best in class | **6 Mesh-gradient/Transparent Presets + Default 14px Rounding** |
| **Offline OCR + Smart Redact** | WinOCR / heavy PaddleOCR | WinOCR | Live Text / Vision | None | Vision | **0 MB Native OCR (VN/EN) + 1-Click `Che PII`** |
| **Hardware Video & GIF** | Requires ~90 MB FFmpeg | Basic MP4 | Basic MOV | None | Excellent | **Native H.264 + WASAPI AAC + Adaptive VFR + Compact GIF** |
| **Scrolling Capture** | Strong (auto-ignore edge) | None | None | None | Very good | **Smart Scrolling + Auto-ignore sticky header/footer** |
| **Automation / Upload** | 80+ uploaders | None | Minimal | Minimal | Cloud | **Local-First + External CLI Action Hook (0 KB bloat)** |

---

## 2. Six Pain Points of ShareX (Why We Don't Copy Blindly)

1. **Feature Bloat & Cognitive Overload:** Hundreds of nested checkboxes and unrelated utilities (DNS Changer, Hash Check, Directory Indexer, Monitor Test, IRC).
2. **Heavy Footprint:** .NET 9.0 self-contained (~100 MB) + FFmpeg (~90 MB) + optional local AI OCR models (~150 MB) = 200–350 MB on disk.
3. **RAM Spikes & GC Retention:** Managed WinForms/GDI+ heap lingers at 25–60 MB idle and spikes to 150–250 MB after HiDPI captures.
4. **Fragmented UX:** Separate Image Editor breaks flow; Beautifier requires manual tuning; Toast lacks smooth Drag & Drop.
5. **Windows-Centric Legacy:** Built around 15+ years of WinForms/GDI+ rather than modern GPU-native bridges.
6. **Accidental Public Auto-Upload Risk:** New users accidentally uploading screenshots containing passwords or API keys to public image hosts. SkyfSnap is strictly **Local-First** with 1-Click **Smart Redact**.

---

## 3. Feature Decision Matrix for SkyfSnap (`ss`)

### Tier 1 — Must-Build (Core Power Inherited & Refined)
- **Instant Region Capture + Smart Window Detect** (`< 16 ms`, Per-Monitor DPI V2, multi-monitor 4K)
- **11×11 Magnifier & Live Color Picker (`C`)**
- **Capture Last Region (`Ctrl+Shift+L`)**
- **Vector Annotation + Auto Step `1-2-3` + Mosaic Blur + Spotlight**
- **Hardware Screen Recording (Media Foundation / VideoToolbox) + System Audio + Compact GIF (0 MB FFmpeg)**
- **Smart Scrolling Capture** (auto-ignores static top headers & bottom footers)
- **Local-First After-Capture Presets + `FilenameTemplate` + External CLI Action Hook (`{file}`)**

### Tier 2 — High-Value Differentiators (Where SkyfSnap Outperforms ShareX)
- **Unified `PrintScreen` Mode Pill Bar** — 1 hotkey controls the entire application.
- **Snipaste-Grade Pin to Screen** — Always-on-top, scroll zoom, `Ctrl+scroll` opacity, **Ghost Click-Through Mode (`G`)** with `Alt`-hold peek.
- **1-Click Showcase Background Beautifier** — 6 mesh-gradient & transparent presets, soft drop shadow, default `14px` rounded corners.
- **1-Click Smart Redact (`Che PII`)** — Zero-regex O(n) domain scanner over native OCR word boxes automatically blurring Emails, Phones, IPv4, JWTs, API keys (`sk-`, `ghp_`, `AKIA`, `Bearer ...`), and card numbers (fully undoable!).
- **Native Shell Drag & Drop Toast** — Drag captured thumbnails straight into Zalo, Discord, Slack, Telegram, or Chrome (`SHDoDragDrop`).
- **Native Offline Vietnamese/English OCR + Pure-Rust QR Scanner (`rqrr`)** — 0 MB model weights.
- **Disk-Backed Quick History (`history.jsonl`)** — Zero idle RAM footprint (no SQLite C library bloat).

### Tier 3 — Explicitly Dropped (Protecting the < 5 MB & < 8 MB RAM Budgets)
- **80+ Built-in Cloud Uploaders & URL Shorteners** → Replaced by zero-bloat **External CLI Action Hook** (`rclone`, `curl`, `aws s3 cp`, etc.).
- **Bundled FFmpeg & Video Converter** → Replaced by native OS hardware encoders (Media Foundation / VideoToolbox).
- **Bundled Local AI OCR Models (PaddleOCR / Tesseract / ONNX)** → Replaced by native `Windows.Media.Ocr` & Apple `Vision` (0 MB).
- **Unrelated OS Utilities** (DNS Changer, Hash Check, Directory Indexer, Monitor Test, Webpage Headless Browser Capture, Surveillance Auto-Capture).

---

## 4. Architecture Alignment

Every Tier 1 & Tier 2 capability maps cleanly into SkyfSnap's compile-time Clean Architecture (`skyfsnap-domain` 0 deps → `skyfsnap-application` ports & use cases → `skyfsnap-adapters` pure-Rust beautifier/rasterizer/codecs/QR/stitcher/history/hook → `skyfsnap-infra-win` / `skyfsnap-infra-mac` thin native bridges), achieving a real-world **~894 KB** Windows executable and **~1.9 MB** private idle RAM.
