# SkyfSnap (`ss`) — Master Plan (Windows & macOS)

> **Ngôn ngữ / Language:** **Tiếng Việt** | [English](en/MASTER_PLAN.md)  
> **Mục tiêu cốt lõi:** Xây dựng một ứng dụng chụp ảnh & quay video màn hình siêu tốc, siêu nhẹ, kế thừa tinh hoa của ShareX/Snipaste/CleanShot X, khắc phục hoàn toàn sự nặng nề của Windows Snipping Tool và sự bất tiện của macOS Screenshot. Chạy mượt trên cả **Windows 10/11** và **macOS 12.3+**, dứt điểm từng Milestone rồi mới publish **v1.0**.

---

## 1. Lựa chọn Tech Stack (Nhẹ nhất & Chuẩn Cross-platform)

Để đạt đồng thời **tốc độ < 16ms**, **RAM chạy nền cực thấp**, **bộ cài < 5–8 MB**, và **dùng chung tối đa code giữa Windows & macOS**, lựa chọn tối ưu nhất là **Rust Core + Thin Native OS Bridges**.

### So sánh nhanh các lựa chọn

| Tiêu chí | **Rust + Native OS APIs (Đề xuất)** | C++20 + Native OS APIs | Tauri (Rust + WebView) | Electron / .NET (ShareX) |
| :--- | :--- | :--- | :--- | :--- |
| **Dung lượng bộ cài** | **~2–4 MB (Win) / ~5–7 MB (Mac)** | ~2–4 MB (Win) / ~5–7 MB (Mac) | ~8–15 MB | 80–150+ MB |
| **RAM khi chạy nền (Idle)** | **~4–8 MB (Win) / ~10–15 MB (Mac)** | ~4–8 MB / ~10–15 MB | ~40–100 MB (khi mở WebView) | 80–250+ MB |
| **Tốc độ mở Overlay** | **< 16ms (tức thì, 1 frame)** | < 16ms | 80–250ms (khởi tạo DOM/WebView) | 200–800ms |
| **Quay video 60fps** | Hardware native (**0 MB FFmpeg**) | Hardware native | Cần native plugin/FFmpeg | Cần FFmpeg (~80 MB) |
| **Khả năng làm Win + Mac** | **Rất tốt** (`cargo` workspace, `windows-rs`, `objc2`/Swift bridge) | Phức tạp (CMake + Xcode + Obj-C++) | Tốt cho UI, yếu cho đồ họa real-time | Nặng, không đạt mục tiêu nhẹ |

**Nguyên tắc cốt lõi:** KHÔNG dùng WebView/Electron và KHÔNG bundle FFmpeg. Tận dụng trực tiếp GPU Capture, Hardware Video Encoder (H.264/HEVC), Image Codec, và Offline OCR Engine có sẵn của Windows & macOS.

---

## 2. Kiến trúc hệ thống (Clean Architecture)

Toàn bộ codebase tuân thủ **Clean Architecture** (Dependency Rule ép ở mức Cargo Workspace compiler) và có hệ thống kiểm thử 5 tầng. Xem chi tiết đầy đủ tại:
- Kế hoạch tổng thể: [MASTER_PLAN.md](MASTER_PLAN.md)
- Kiến trúc & cấu trúc thư mục: [ARCHITECTURE.md](ARCHITECTURE.md)
- Chiến lược kiểm thử: [TESTING_STRATEGY.md](TESTING_STRATEGY.md)
- Phân tích ShareX & Đề xuất tính năng cho `ss`: [SHAREX_ANALYSIS_AND_PROPOSALS.md](SHAREX_ANALYSIS_AND_PROPOSALS.md)
- Trạng thái tiến độ hiện tại: [PROGRESS_STATUS.md](PROGRESS_STATUS.md)

```text
d:\AI\skyfSnap\
├── Cargo.toml                  # Workspace manifest + cấu hình tối ưu release size
├── docs\                       # Toàn bộ tài liệu & kế hoạch dự án
│   ├── MASTER_PLAN.md
│   ├── ARCHITECTURE.md
│   └── TESTING_STRATEGY.md
├── crates\
│   ├── skyfsnap-domain\        # [Layer 1] Entities, Value Objects (0 external deps)
│   ├── skyfsnap-application\   # [Layer 2] Use Cases & Outbound Port Traits
│   ├── skyfsnap-adapters\      # [Layer 3] Pure Rust Cross-Platform Adapters (Config, Storage, Rasterizer, Codec, QR, Stitcher)
│   ├── skyfsnap-infra-win\     # [Layer 4] Native Windows (Win32, DXGI, Direct2D, Media Foundation, WinRT OCR)
│   ├── skyfsnap-infra-mac\     # [Layer 4] Native macOS (AppKit, ScreenCaptureKit, Metal, VideoToolbox, Vision)
│   └── skyfsnap-testkit\       # [Test Only] Shared Fakes, Mocks & Fixtures
├── apps\
│   └── skyfsnap\               # [Composition Root] DI wiring & entry point
├── packaging\
│   ├── windows\                # Installer script (NSIS/Inno) + đăng ký alias 'ss'
│   └── macos\                  # Info.plist, Entitlements, Signing & Notarization script (.dmg)
└── .github\
    └── workflows\              # CI (fmt, clippy, test, release build) cho Windows & macOS
```

---

## 3. Cơ chế gõ `ss` mở nhanh trên cả 2 hệ điều hành

- **Windows:**
  1. Tên chuẩn CamelCase **`skyfSnap`** (Windows Search tự bắt viết tắt `s` + `S` = `ss`).
  2. Shortcut Start Menu `skyfSnap.lnk` kèm Description chứa từ khóa `ss`.
  3. Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\ss.exe` trỏ về `skyfSnap.exe` (chạy tức thì qua `Win + R` → `ss` → Enter hoặc Windows Search).
- **macOS:**
  1. `CFBundleDisplayName = skyfSnap` (Spotlight bắt CamelCase `s` + `S` = `ss`).
  2. `MDItemKeywords` trong `Info.plist` chứa `ss`, `screenshot`, `snip`, `skyfSnap`.
  3. Tùy chọn CLI symlink `/usr/local/bin/ss` (hoặc `/opt/homebrew/bin/ss`).

---

## 4. Lộ trình từng Milestone (Dứt điểm từng bước trước khi publish v1.0)

| Milestone | Tên giai đoạn | Trạng thái | Tiêu chí nghiệm thu (DoD) |
| :--- | :--- | :--- | :--- |
| **M0** | Nền móng & Chạy nền siêu nhẹ | ✅ Done | Tray + Global Hotkeys + Single-instance IPC (3ms) + alias `ss` + CI Win/Mac; **173.5 KB** `.exe`, **1.55 MB** Private / **5.59 MB** Working Set RAM; 22/22 tests pass. |
| **M1** | Chụp màn hình tức thì & Smart Region | ✅ Done | Multi-monitor HiDPI PerMonitorV2 capture + Direct2D/DirectWrite overlay + Smart Window Detect + **Instant Copy on Release** (`CF_DIB` + `PNG` dán thẳng Zalo/Discord/Slack) + **Capture Last Region** + Kính lúp 11×11 & Color Picker (`C`) + Pure-Rust PNG/WebP/JPEG; **`339 KB`** `.exe`, **`1.79 MB`** Private / **`5.61 MB`** Working Set RAM; **36/36 tests pass**. |
| **M2** | Inline Vector Annotation & Preview Editor | ✅ Done | Cửa sổ **Preview & Edit** (Light/Dark Mode, HiDPI 4K) Direct2D/DirectWrite + WIC Offscreen 1:1 Export: Pen, **Highlight**, Arrow, Box, **Text phụ đề tiếng Việt**, **Auto Step `1-2-3`**, **Mosaic Blur**, **Spotlight**, Undo/Redo vô hạn, **Auto-Sync Clipboard**, **Default Rounded Corners (14px)**; **`435 KB`** `.exe`, **`1.79 MB`** Private / **`5.59 MB`** Working Set RAM; **47/47 tests pass**. |
| **M3** | Vũ khí tiện ích (Pin, OCR, Smart Redact, Beautifier) | ✅ Done (Win) | **Showcase Beautifier** (6 preset loang màu/Transparent + bo góc ngoài + đổ bóng + default bo góc 14px), **Pin to Screen + Ghost Click-Through Mode** (`G`, `Alt` giữ để bắt lại), **Offline OCR tiếng Việt** (`Windows.Media.Ocr`) + **Smart Redact 1-click** (`PII` tự che Email/SĐT/IP/JWT/API Key), **Pure-Rust QR Scanner**, **Quick History (`history.jsonl`)** & **Shell Drag-Drop Toast**. |
| **M4** | Quay Video chất lượng cao / dung lượng cực thấp & GIF | ✅ Done (Win) | Media Foundation H.264 Main Profile Hardware Encoding + **WASAPI Loopback System Audio + AAC 128kbps muxing** (0 MB FFmpeg) + **FastStart MP4** + **Adaptive VFR** + **Pure-Rust Compact GIF** + **Auto-copy file MP4/GIF vào Clipboard (`CF_HDROP`)** + **Floating HUD ẩn khỏi video (`WDA_EXCLUDEFROMCAPTURE`)**. |
| **M5** | Scrolling Capture, CLI Hook & Settings UI | ✅ Done (Win) | **Unified `PrintScreen` Mode Pill Bar** (1 phím duy nhất cho mọi tính năng) + **2-Row Preview Editor** (Paint-style Slider `1..24px`, 6 ô màu nền BG trực tiếp) + **Control Hub** Live Reload + Đổi phím tắt trực tiếp + **Scrolling Capture tự loại header/footer dính** + **External CLI Action Hook (`post_action_command`)** + alias `ss`. |
| **M6** | Hardening, Profiling & Size Optimization | ✅ Done (Win) | Windows **`797.50 KB`** `.exe` (< 5 MB), RAM idle **`1.94 MB` Private / `5.51 MB` Working Set** (< 8 MB); **71/71 tests PASS** gồm **100-cycle leak stress test** (0 GDI/USER/handle leak), **4K UHD stress test**, và **H.264 + AAC MP4 contract test**. |
| **M7** | Packaging, Signing & Publish v1.0 | 🔄 Win Done / Mac Next | ✅ Windows: **`dist/skyfSnap-v0.1.0-windows-x64-portable.zip` (`414.24 KB`)** + `Install-skyfSnap.ps1` / `Uninstall-skyfSnap.ps1` + Inno Setup `skyfSnap.iss` + `SHA256SUMS.txt` + CI tự động đóng gói. ⬜ macOS: Native bridge (`ScreenCaptureKit`/`AppKit`/`VideoToolbox`/`Vision`) + Apple Developer ID Signing + Notarization + `.dmg`. |
