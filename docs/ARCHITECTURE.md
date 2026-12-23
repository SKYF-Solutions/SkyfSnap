# skyfSnap — Clean Architecture & Code Structure

> Tài liệu này quy định kiến trúc tổng thể, quy tắc phụ thuộc (Dependency Rule), cấu trúc thư mục/crate, và tiêu chuẩn viết code cho **skyfSnap** (Windows 10/11 & macOS 12.3+).
> **Trạng thái:** Chờ duyệt (Pending Approval) — chưa khởi tạo mã nguồn cho đến khi chốt xong tài liệu này.

---

## 1. Nguyên tắc Clean Architecture trong Rust

Thay vì chỉ tách tầng bằng quy ước đặt tên, **skyfSnap** dùng **Cargo Workspace Multi-Crate** để **Rust Compiler ép buộc Dependency Rule ngay lúc biên dịch (Compile-Time Enforcement)**:
- Tầng trong **tuyệt đối không thể** `use` hay phụ thuộc vào tầng ngoài (khai báo trong `Cargo.toml` cấm hoàn toàn phụ thuộc ngược).
- Toàn bộ mã `unsafe` (Win32 FFI, COM, DirectX, Objective-C/Metal/ScreenCaptureKit) **bị cô lập 100%** ở tầng ngoài cùng (`infra-win` và `infra-mac`). Các tầng `domain`, `application`, `adapters` bật `#![forbid(unsafe_code)]`.

```mermaid
flowchart TB
    subgraph Composition["Composition Root (apps/skyfsnap)"]
        Main["main.rs & DI Wiring"]
    end

    subgraph Infra["Layer 4: Frameworks & Drivers (Native OS + unsafe boundary)"]
        Win["skyfsnap-infra-win (Win32, DXGI, D2D, MediaFoundation, WinRT OCR)"]
        Mac["skyfsnap-infra-mac (AppKit, ScreenCaptureKit, Metal, VideoToolbox, Vision)"]
    end

    subgraph Adapters["Layer 3: Interface Adapters (Pure Rust, Cross-Platform)"]
        Adapt["skyfsnap-adapters (INI Config, FS Storage, Rasterizer, PNG/WebP/GIF, QR, Stitcher, CLI)"]
    end

    subgraph Application["Layer 2: Application Business Rules (Use Cases & Ports)"]
        App["skyfsnap-application (Use Cases + Outbound Port Traits)"]
    end

    subgraph Domain["Layer 1: Enterprise Business Rules (Entities & Value Objects)"]
        Dom["skyfsnap-domain (Zero dependencies, Pure Rust)"]
    end

    Main --> Win
    Main --> Mac
    Main --> Adapt
    Main --> App
    Main --> Dom

    Win --> App
    Win --> Dom
    Mac --> App
    Mac --> Dom
    Adapt --> App
    Adapt --> Dom
    App --> Dom
```

### Quy tắc phụ thuộc (Dependency Rule)

| Tầng | Crate | Được phép phụ thuộc | Cấm tuyệt đối | `unsafe` |
| :--- | :--- | :--- | :--- | :--- |
| **1. Domain** | `skyfsnap-domain` | Chỉ Rust `std` (0 crate ngoài) | OS API, File I/O, Network, UI | `#![forbid(unsafe_code)]` |
| **2. Application** | `skyfsnap-application` | `skyfsnap-domain` | OS API, File I/O, UI framework | `#![forbid(unsafe_code)]` |
| **3. Adapters** | `skyfsnap-adapters` | `domain`, `application`, codec thuần Rust | Win32 / Cocoa / GUI APIs | `#![forbid(unsafe_code)]` |
| **4. Infra (Win)** | `skyfsnap-infra-win` | `domain`, `application`, `windows` | `skyfsnap-infra-mac` | Chỉ trong module FFI có comment `// SAFETY:` |
| **4. Infra (Mac)** | `skyfsnap-infra-mac` | `domain`, `application`, `objc2` / Swift bridge | `skyfsnap-infra-win` | Chỉ trong module FFI có comment `// SAFETY:` |
| **5. Composition** | `apps/skyfsnap` | Tất cả (theo `#[cfg(target_os)]`) | Business logic | `#![forbid(unsafe_code)]` |
| **Test Utilities** | `skyfsnap-testkit` | `domain`, `application` | Code production (chỉ dùng ở `[dev-dependencies]`) | `#![forbid(unsafe_code)]` |

---

## 2. Cây thư mục chi tiết (Project & Code Structure)

```text
d:\AI\skyfSnap\
├── Cargo.toml                              # Workspace manifest + release size/LTO profiles
├── rustfmt.toml                            # Quy chuẩn format thống nhất
├── clippy.toml                             # Quy chuẩn lint nghiêm ngặt
├── README.md
├── docs\                                   # Toàn bộ tài liệu dự án
│   ├── MASTER_PLAN.md                      # Lộ trình tổng thể M0 → M7
│   ├── ARCHITECTURE.md                     # Tài liệu này (Clean Architecture & Structure)
│   └── TESTING_STRATEGY.md                 # Chiến lược kiểm thử 5 tầng
│
├── crates\
│   ├── skyfsnap-domain\                    # [LAYER 1] Entities, Value Objects, Domain Rules
│   │   ├── Cargo.toml
│   │   └── src\
│   │       ├── lib.rs                      # #![forbid(unsafe_code)]
│   │       ├── error.rs                    # DomainError
│   │       ├── geometry.rs                 # Point, Size, Rect, MonitorBounds, DpiScale
│   │       ├── color.rs                    # ColorRgba, HEX/RGB formatting
│   │       ├── image.rs                    # PixelBuffer, ImageFormat, CaptureRegion
│   │       ├── annotation\                 # Vector Annotation Entity & Invariants
│   │       │   ├── mod.rs
│   │       │   ├── shape.rs                # Arrow, Rect, Ellipse, Line, Highlight, Text, StepBadge, Blur
│   │       │   ├── canvas.rs               # AnnotationCanvas + Command History (Undo/Redo)
│   │       │   └── style.rs                # StrokeStyle, FontStyle, BlurMode
│   │       ├── action.rs                   # AppAction, LaunchCommand
│   │       ├── hotkey.rs                   # Modifiers, KeyCode, HotkeyBinding
│   │       ├── recording.rs                # RecordingConfig, RecordingState, TrimRange
│   │       ├── pin.rs                      # PinnedWindowState (zoom, opacity, bounds)
│   │       └── settings.rs                 # AppSettings + FilenameTemplate validation
│   │
│   ├── skyfsnap-application\               # [LAYER 2] Use Cases & Port Traits
│   │   ├── Cargo.toml
│   │   └── src\
│   │       ├── lib.rs                      # #![forbid(unsafe_code)]
│   │       ├── error.rs                    # ApplicationError
│   │       ├── ports\                      # Outbound Port Traits (Dependency Inversion)
│   │       │   ├── mod.rs
│   │       │   ├── capture.rs              # ScreenCapturePort, WindowDetectorPort
│   │       │   ├── overlay.rs              # OverlayUiPort
│   │       │   ├── rasterizer.rs           # CanvasRasterizerPort
│   │       │   ├── encoder.rs              # ImageEncoderPort, GifEncoderPort
│   │       │   ├── recorder.rs             # VideoRecorderPort, AudioCapturePort
│   │       │   ├── ocr.rs                  # OcrPort, QrDecoderPort
│   │       │   ├── pin.rs                  # PinWindowPort
│   │       │   ├── clipboard.rs            # ClipboardPort
│   │       │   ├── storage.rs              # StoragePort, HistoryRepositoryPort, ConfigRepositoryPort
│   │       │   ├── system.rs               # TrayHostPort, HotkeyPort, SingleInstancePort, AliasRegistryPort, MemoryTrimmerPort, ClockPort
│   │       │   └── toast.rs                # PreviewToastPort
│   │       └── use_cases\                  # Application Interactors (1 file = 1 Use Case)
│   │           ├── mod.rs
│   │           ├── bootstrap.rs            # Startup, SingleInstance check, load config, register hotkeys
│   │           ├── capture_region.rs       # Chụp → Overlay → Annotate → Copy/Save/Toast/History
│   │           ├── annotate_canvas.rs      # Xử lý thao tác vẽ, chọn, di chuyển, undo/redo, step 1-2-3
│   │           ├── pin_image.rs            # Ghim ảnh từ capture hoặc clipboard
│   │           ├── run_ocr.rs              # Quét OCR + phát hiện QR → Copy clipboard
│   │           ├── record_video.rs         # Start/Pause/Resume/Stop → Quick Trim → MP4/GIF
│   │           ├── scroll_capture.rs       # Vòng lặp chụp cuộn & ghép ảnh
│   │           ├── manage_settings.rs      # Đọc/cập nhật cài đặt & hotkeys
│   │           └── manage_alias.rs         # Đăng ký / gỡ alias 'ss'
│   │
│   ├── skyfsnap-adapters\                  # [LAYER 3] Pure Rust Cross-Platform Adapters
│   │   ├── Cargo.toml
│   │   └── src\
│   │       ├── lib.rs                      # #![forbid(unsafe_code)]
│   │       ├── cli.rs                      # CLI Parser → LaunchCommand
│   │       ├── config_ini.rs               # IniConfigRepository (implements ConfigRepositoryPort)
│   │       ├── fs_storage.rs               # FsStorageAdapter + DiskHistoryRepository
│   │       ├── rasterizer.rs               # VectorRasterizer (vẽ mũi tên, chữ, 1-2-3, blur lên PixelBuffer)
│   │       ├── image_codec.rs              # PNG / JPEG / WebP / GIF encoder
│   │       ├── qr_decoder.rs               # QR code scanner thuần Rust
│   │       └── stitcher.rs                 # Thuật toán ghép ảnh cho Scrolling Capture
│   │
│   ├── skyfsnap-infra-win\                 # [LAYER 4 - Windows] Native Win32/DXGI/Direct2D/MF/WinRT
│   │   ├── Cargo.toml                      # Chỉ compile trên #[cfg(target_os = "windows")]
│   │   └── src\
│   │       ├── lib.rs
│   │       ├── tray_hotkey.rs              # Win32 Hidden Message Window + Shell_NotifyIcon + RegisterHotKey
│   │       ├── single_instance.rs          # Named Mutex + WM_COPYDATA / custom WM_APP IPC
│   │       ├── alias_registry.rs           # App Paths 'ss.exe' + Start Menu skyfSnap.lnk
│   │       ├── memory.rs                   # EmptyWorkingSet / SetProcessWorkingSetSizeEx
│   │       ├── clipboard.rs                # Win32 CF_DIBV5 / CF_UNICODETEXT
│   │       ├── capture_dxgi.rs             # DXGI Desktop Duplication / WGC + Multi-monitor DPI
│   │       ├── window_detect.rs            # EnumWindows + DwmGetWindowAttribute (Smart Region)
│   │       ├── overlay_d2d.rs              # Borderless Overlay + Direct2D + DirectComposition
│   │       ├── pin_window.rs               # Always-on-Top Layered/D2D Pin Window
│   │       ├── toast_window.rs             # Floating Preview Toast hỗ trợ Ole DoDragDrop
│   │       ├── ocr_winrt.rs                # Windows.Media.Ocr (Offline, hỗ trợ tiếng Việt)
│   │       └── recorder_mf.rs              # Media Foundation H.264/HEVC + WASAPI Loopback/Mic
│   │
│   ├── skyfsnap-infra-mac\                 # [LAYER 4 - macOS] Native AppKit/SCK/Metal/VideoToolbox/Vision
│   │   ├── Cargo.toml                      # Chỉ compile trên #[cfg(target_os = "macos")]
│   │   └── src\
│   │       ├── lib.rs
│   │       ├── tray_hotkey.rs              # NSStatusItem + Global Hotkey (Carbon/CGEventTap)
│   │       ├── single_instance.rs          # DistributedNotificationCenter / Unix Domain Socket IPC
│   │       ├── alias_registry.rs           # Spotlight Metadata + Optional /usr/local/bin/ss CLI
│   │       ├── clipboard.rs                # NSPasteboard (PNG / String)
│   │       ├── capture_sck.rs              # ScreenCaptureKit (GPU Zero-Copy, Retina 2x)
│   │       ├── window_detect.rs            # CGWindowListCopyWindowInfo (Smart Region)
│   │       ├── overlay_appkit.rs           # NSPanel (canJoinAllSpaces, fullScreenAuxiliary) + CoreGraphics/Metal
│   │       ├── pin_window.rs               # Floating Always-on-Top NSPanel
│   │       ├── toast_window.rs             # Floating Preview Panel hỗ trợ NSDraggingSource
│   │       ├── ocr_vision.rs               # Apple Vision Framework (VNRecognizeTextRequest)
│   │       └── recorder_vt.rs              # SCStream + VideoToolbox / AVAssetWriter + SCK Audio
│   │
│   └── skyfsnap-testkit\                   # [TEST ONLY] Shared Fakes, Mocks & Fixture Builders
│       ├── Cargo.toml
│       └── src\
│           ├── lib.rs
│           ├── fakes.rs                    # In-memory Fake implementations cho mọi Outbound Port
│           └── fixtures.rs                 # Tạo ảnh mẫu, monitor layout mẫu, canvas mẫu
│
├── apps\
│   └── skyfsnap\                           # [COMPOSITION ROOT]
│       ├── Cargo.toml
│       └── src\
│           ├── main.rs                     # Entry point cực gọn: parse CLI → wire DI → run
│           └── di.rs                       # Composition Root (nối Win hoặc Mac adapters theo target_os)
│
├── packaging\
│   ├── windows\                            # NSIS/Inno Setup installer + manifest DPI PerMonitorV2
│   └── macos\                              # Info.plist, Entitlements.plist, sign & notarize scripts
│
└── .github\
    └── workflows\
        └── ci.yml                          # fmt + clippy + test + build trên Windows & macOS
```

---

## 3. Luồng dữ liệu mẫu theo Clean Architecture

Ví dụ luồng **"Người dùng bấm phím tắt chụp vùng → vẽ mũi tên → bấm Copy"**:

```mermaid
sequenceDiagram
    participant OS as Infra (Win32/AppKit Tray)
    participant UC as Application (CaptureRegionUseCase)
    participant Cap as Port: ScreenCapturePort
    participant UI as Port: OverlayUiPort
    participant Rast as Adapter: VectorRasterizer
    participant Clip as Port: ClipboardPort
    participant Mem as Port: MemoryTrimmerPort

    OS->>UC: execute(AppAction::CaptureRegion)
    UC->>Cap: capture_virtual_desktop()
    Cap-->>UC: PixelBuffer (Domain Entity)
    UC->>UI: run_selection_session(PixelBuffer, WindowRects)
    UI-->>UC: SessionResult(Region, AnnotationCanvas, Action::Copy)
    UC->>Rast: render(PixelBuffer, Region, AnnotationCanvas)
    Rast-->>UC: FinalPixelBuffer
    UC->>Clip: write_image(&FinalPixelBuffer)
    UC->>Mem: trim_working_set()
```

- Toàn bộ logic điều phối nằm ở `CaptureRegionUseCase` (**Layer 2**), hoàn toàn không biết đang chạy trên Windows hay macOS.
- `OverlayUiPort` chỉ cần vẽ preview & nhận thao tác chuột/phím, còn việc kết xuất nét vẽ cuối cùng dùng chung `VectorRasterizer` (**Layer 3**) nên ảnh xuất ra giống hệt nhau 100% giữa Windows và macOS.

---

## 4. Quy chuẩn Code (Coding Standards)

1. **Error Handling:**
   - Tuyệt đối không dùng `.unwrap()` / `.expect()` trong mã production (chỉ được phép trong `#[cfg(test)]`).
   - Mỗi tầng định nghĩa kiểu Error rõ ràng (`DomainError`, `ApplicationError`), dùng `Result<T, E>` xuyên suốt.
2. **An toàn bộ nhớ & `unsafe`:**
   - `#![forbid(unsafe_code)]` ở tất cả các crate trừ `skyfsnap-infra-win` và `skyfsnap-infra-mac`.
   - Mọi khối `unsafe` trong tầng `infra-*` phải bọc trong wrapper RAII (`Drop`) để tự giải phóng handle Win32/COM/CoreFoundation (tránh rò rỉ handle/RAM) và có chú thích `// SAFETY: ...`.
3. **Zero-Bloat Dependencies:**
   - `skyfsnap-domain` và `skyfsnap-application` giữ **0 dependency ngoài** để compile tức thì và test trong vài chục mili-giây.
   - Mọi crate bên ngoài thêm vào `adapters` hoặc `infra-*` phải cân nhắc tác động tới kích thước binary.
4. **Module ngắn gọn & Single Responsibility:**
   - Mỗi Use Case nằm trong 1 file riêng, mỗi Port nhóm theo capability rõ ràng.
   - Không tạo "God struct" hay file dài hàng nghìn dòng.
5. **Format & Lint bắt buộc:**
   - Mọi code phải pass `cargo fmt --check` và `cargo clippy --workspace --all-targets -- -D warnings`.

---

## 5. Điểm chốt macOS Bridge

Trong `skyfsnap-infra-mac`:
- Ưu tiên dùng **thuần Rust (`objc2` + `objc2-app-kit` + `objc2-foundation` + `objc2-screen-capture-kit` + `objc2-vision`)** để giữ 1 ngôn ngữ duy nhất và build pipeline siêu gọn.
- Nếu có API Apple nào thuần Swift (không expose tốt qua Obj-C runtime), chỉ tách 1 file Swift mỏng trong `crates/skyfsnap-infra-mac/swift/` gọi qua C ABI, nhưng vẫn ẩn hoàn toàn đằng sau Trait của `skyfsnap-application`.
