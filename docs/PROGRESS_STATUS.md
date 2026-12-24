# SkyfSnap (`ss`) — Trạng thái tiến độ dự án (Progress Status)

> **Ngôn ngữ / Language:** **Tiếng Việt** | [English](en/PROGRESS_STATUS.md)  
> **Cập nhật lần cuối:** 2026-12-23 (GMT+7)  
> **Phiên bản hiện tại:** `v0.1.3` — **Windows x64 hoàn tất 100% từ M0 → M7 (Ready to distribute!)**; còn lại **macOS Native Bridge & Apple Signing/Notarization**.

---

## 1. Chỉ số đo thực tế cuối cùng (Windows x64 Release)

| Chỉ số | Mục tiêu v1.0 | Đạt được hiện tại | Trạng thái |
| :--- | :--- | :--- | :--- |
| **Dung lượng `skyfSnap.exe`** | < 5 MB | **`797.50 KB` (`0.779 MB`)** | ✅ Nhỏ hơn mục tiêu ~6.4x (0 MB FFmpeg, 0 WebView) |
| **Bộ phân phối Portable ZIP (`dist\`)** | < 5 MB | **`414.24 KB` (`0.40 MB`)** | ✅ Nhẹ hơn ShareX ~460 lần |
| **RAM chạy nền — Private Memory** | — | **`1.94 MB`** | ✅ Siêu nhẹ |
| **RAM chạy nền — Working Set** | < 8 MB | **`5.51 MB`** (`193` handles) | ✅ Đạt chuẩn |
| **Single-instance IPC (`ss` / `--ping`)** | < 20 ms | **`4 ms`** | ✅ Tức thì |
| **Kiểm thử & Hardening** | 0 warning, 0 leak | **`71/71` tests PASS**, 0 GDI/USER/Handle leak qua 100 vòng stress test, vượt chuẩn 4K UHD | ✅ Xanh 100% |

---

## 2. Đã hoàn thành toàn bộ trên Windows x64 (M0 → M7)

- [x] **M0 — Nền móng & Chạy nền siêu nhẹ:** Clean Architecture 4 tầng (`#![forbid(unsafe_code)]`), Tray + `WH_KEYBOARD_LL` chặn `PrintScreen` khỏi Win11 Snipping Tool, alias `ss`, Single-instance IPC, `Win32MemoryTrimmer`.
- [x] **M1 — Chụp tức thì & Smart Region:** Multi-monitor HiDPI PerMonitorV2 (`5760×1440`+), Smart Window Detect, Kính lúp 11×11, Color Picker (`C`), `CaptureLastRegion`, **Unified `PrintScreen` Mode Pill Bar** (chỉ cần nhớ 1 phím `PrintScreen` cho toàn bộ app).
- [x] **M2 — Preview & Vector Editor (Light Mode, 2-Row Toolbar):** `Pen`, `Highlight`, `Arrow`, `Box`, `Text` tiếng Việt, `1-2-3`, `Blur`, `Spotlight`, **Paint-style Size Slider (`1px`–`24px`)** kéo/cuộn chuột, 6 ô màu nền BG trực tiếp 1-click, Undo/Redo, Auto-Sync Clipboard, mặc định bo tròn 4 góc `14px`.
- [x] **M3 — Vũ khí tiện ích:** Showcase Background Beautifier (6 preset loang màu/Trong suốt + đổ bóng + responsive 4K), **Pin to Screen + Ghost Click-Through Mode (`G` / giữ `Alt`)**, **Offline OCR tiếng Việt (`Windows.Media.Ocr`) + 1-Click Smart Redact (`Che PII`)**, **Pure-Rust QR Scanner (`rqrr`)**, **Quick History (`history.jsonl`)**, **Shell Drag & Drop Toast (`SHDoDragDrop`)**.
- [x] **M4 — Quay Video Hardware Siêu Nhẹ & Compact GIF:** Windows Media Foundation H.264 Main Profile + **WASAPI Loopback System Audio + AAC 128kbps muxing** + FastStart MP4 + Adaptive VFR + Pure-Rust Compact GIF + Auto-copy MP4/GIF vào Clipboard (`CF_HDROP`) + Floating HUD ẩn khỏi video (`WDA_EXCLUDEFROMCAPTURE`).
- [x] **M5 — Scrolling Capture & Power Tools:** Scrolling Capture tự cuộn + tự bỏ header/footer dính (`PureRustScrollStitcher`), External CLI Action Hook (`post_action_command`), Control Hub Live Reload + đổi phím tắt trực tiếp trong UI.
- [x] **M6 — Hardening & Stress Tests:**
  - `win32_hardening_stress.rs`: 100 vòng capture/crop/clipboard/trim liên tục — **0 GDI leak, 0 USER leak, 0 handle leak, RAM ổn định**.
  - `hardening_4k_tests.rs`: 4K UHD (`3840×2160`) Rasterizer + Rounded Corners + Mesh Backdrop Beautifier + WebP encoder.
  - `win32_video_contract.rs`: Media Foundation H.264 + AAC Audio muxing thật trên Windows.
- [x] **M7 (Windows) — Đóng gói & Phân phối:**
  - `dist/skyfSnap-v0.1.0-windows-x64-portable.zip` (**`414.24 KB`**) kèm `skyfSnap.exe`, `Install-skyfSnap.ps1`, `Uninstall-skyfSnap.ps1`, `README.txt`.
  - `dist/SHA256SUMS.txt` (`40bdbf34e02fe5d1047524ddf067e3e306a3e4d9ab40d8f6677085381ca3227b`).
  - `packaging/windows/skyfSnap.iss` (Inno Setup 6 per-user installer, tự đăng ký `ss` không cần Admin).
  - `packaging/windows/build_release.ps1` + tích hợp vào `.github/workflows/ci.yml`.

---

## 3. Chặng cuối duy nhất trước khi publish đa nền tảng v1.0

- [ ] **macOS Native Bridge (`crates/skyfsnap-infra-mac`) & Apple Developer Signing/Notarization:**
  - Hiện thực native bridge cho macOS 12.3+ (`ScreenCaptureKit`, `AppKit` Overlay/Editor/Pin, `VideoToolbox` H.264/AAC, `Vision` Offline OCR).
  - Đóng gói Universal `.app` (Apple Silicon + Intel) + ký số Developer ID + Notarization + `.dmg`.
