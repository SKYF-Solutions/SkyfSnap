# SkyfSnap (`ss`) — Clean Architecture & Code Structure

> **Language:** **English** | [Tiếng Việt](../ARCHITECTURE.md)  
> This document defines the architectural layers, compile-time dependency rules, crate layout, and coding standards for **SkyfSnap** (Windows 10/11 & macOS 12.3+).

---

## 1. Compile-Time Clean Architecture in Rust

Rather than relying on folder conventions alone, **SkyfSnap** uses a **Cargo Multi-Crate Workspace** so the **Rust compiler strictly enforces the Dependency Rule**:
- Inner crates **cannot** import or depend on outer crates (forbidden in `Cargo.toml`).
- All `unsafe` OS interop (Win32 FFI, COM, DXGI, Direct2D, Media Foundation, WASAPI, Objective-C/Metal/ScreenCaptureKit) is **100% isolated** in the outermost infrastructure crates (`skyfsnap-infra-win` and `skyfsnap-infra-mac`). Every inner crate (`domain`, `application`, `adapters`, `testkit`, and `apps/skyfsnap`) enforces `#![forbid(unsafe_code)]`.

```mermaid
flowchart TB
    subgraph Composition["Composition Root (apps/skyfsnap)"]
        Main["main.rs & DI Wiring"]
    end

    subgraph Infra["Layer 4: Frameworks & Drivers (Native OS + unsafe boundary)"]
        Win["skyfsnap-infra-win (Win32, DXGI, D2D, MediaFoundation, WASAPI, WinRT OCR)"]
        Mac["skyfsnap-infra-mac (AppKit, ScreenCaptureKit, Metal, VideoToolbox, Vision)"]
    end

    subgraph Adapters["Layer 3: Interface Adapters (Pure Rust, Cross-Platform)"]
        Adapt["skyfsnap-adapters (INI Config, Storage, Rasterizer, Beautifier, PNG/WebP/GIF, QR, Stitcher, CLI)"]
    end

    subgraph Application["Layer 2: Application Business Rules (Use Cases & Ports)"]
        App["skyfsnap-application (Use Cases + Outbound Port Traits)"]
    end

    subgraph Domain["Layer 1: Enterprise Business Rules (Entities & Value Objects)"]
        Dom["skyfsnap-domain (Zero external dependencies, Pure Rust)"]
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

### Dependency Rule Matrix

| Layer | Crate | Allowed Dependencies | Strictly Forbidden | `unsafe` Policy |
| :--- | :--- | :--- | :--- | :--- |
| **1. Domain** | `skyfsnap-domain` | Rust `std` only (0 external crates) | OS APIs, File I/O, Network, UI | `#![forbid(unsafe_code)]` |
| **2. Application** | `skyfsnap-application` | `skyfsnap-domain` | OS APIs, File I/O, UI frameworks | `#![forbid(unsafe_code)]` |
| **3. Adapters** | `skyfsnap-adapters` | `domain`, `application`, lightweight pure-Rust codecs | Win32 / Cocoa / GUI APIs | `#![forbid(unsafe_code)]` |
| **4. Infra (Win)** | `skyfsnap-infra-win` | `domain`, `application`, `windows` | `skyfsnap-infra-mac`, `skyfsnap-adapters` | Isolated in FFI modules with `// SAFETY:` comments & RAII `Drop` guards |
| **4. Infra (Mac)** | `skyfsnap-infra-mac` | `domain`, `application`, `objc2` / Swift bridge | `skyfsnap-infra-win`, `skyfsnap-adapters` | Isolated in FFI modules with `// SAFETY:` comments & RAII `Drop` guards |
| **5. Composition** | `apps/skyfsnap` | All layers (per `#[cfg(target_os)]`) | Business logic | `#![forbid(unsafe_code)]` |
| **Test Utilities** | `skyfsnap-testkit` | `domain`, `application` | Production code (`[dev-dependencies]` only) | `#![forbid(unsafe_code)]` |

---

## 2. Workspace Structure

```text
SkyfSnap/
├── Cargo.toml                              # Workspace manifest + opt-level="z" / LTO / strip release profile
├── rustfmt.toml                            # Formatting standard
├── clippy.toml                             # Strict lint configuration
├── LICENSE                                 # MIT License (Copyright © 2027 @skyf.vn)
├── README.md / README.vi.md                # Bilingual documentation entry points
├── assets/
│   ├── skyfSnap_icon.png                   # 1024×1024 master squircle icon
│   └── skyfSnap.ico                        # Multi-resolution Windows icon (16..256px)
├── docs/                                   # Vietnamese docs + docs/en/ English docs
│
├── crates/
│   ├── skyfsnap-domain/                    # [LAYER 1] Zero-dependency entities & value objects
│   │   └── src/
│   │       ├── action.rs                   # AppAction, LaunchCommand
│   │       ├── annotation/                 # AnnotationCanvas, shapes, Undo/Redo, Step 1-2-3
│   │       ├── beautifier.rs               # BackgroundPreset, responsive 4K padding & corner radii
│   │       ├── color.rs                    # ColorRgba, HEX/RGB formatting
│   │       ├── error.rs                    # DomainError
│   │       ├── geometry.rs                 # Point, Rect, multi-monitor & DPI math
│   │       ├── hotkey.rs                   # Modifiers, KeyCode, HotkeyBinding, conflict validation
│   │       ├── image.rs                    # PixelBuffer, CapturedDesktop, OverlaySelection, Smart Window
│   │       ├── pii.rs                      # O(n) zero-regex PII/Secret detector (Email, Phone, IP, JWT, API keys)
│   │       ├── pin.rs                      # PinnedWindowState (zoom, opacity, Ghost click-through)
│   │       ├── recording.rs                # VideoPreset, RecordingConfig, even-dimension alignment, state machine
│   │       └── settings.rs                 # AppSettings, AppTheme, ImageFormat, FilenameTemplate
│   │
│   ├── skyfsnap-application/               # [LAYER 2] Use Cases & Outbound Port Traits
│   │   └── src/
│   │       ├── ports/                      # capture.rs, recording.rs, system.rs, utilities.rs
│   │       └── use_cases/                  # bootstrap, capture_region, manage_alias, manage_settings,
│   │                                       # pin_image, record_video, run_ocr, scroll_capture
│   │
│   ├── skyfsnap-adapters/                  # [LAYER 3] Pure-Rust Cross-Platform Adapters
│   │   └── src/
│   │       ├── beautifier.rs               # SDF anti-aliased rounded corners, gradients & drop shadows
│   │       ├── cli.rs                      # Zero-dependency argv parser
│   │       ├── clock.rs                    # Local timestamp adapter
│   │       ├── config_ini.rs               # Human-readable INI ConfigRepositoryPort
│   │       ├── fs_storage.rs               # Collision-safe file writer
│   │       ├── gif_codec.rs                # Compact VFR GIF89a encoder
│   │       ├── history_store.rs            # Zero-idle-RAM disk-backed history.jsonl
│   │       ├── image_codec.rs              # Pure-Rust PNG, WebP, JPEG encoder
│   │       ├── post_hook.rs                # External CLI action runner ({file} placeholder)
│   │       ├── qr_decoder.rs               # Pure-Rust QR decoder (rqrr, no heavy image deps)
│   │       ├── rasterizer.rs               # Cross-platform vector annotation rasterizer
│   │       └── stitcher.rs                 # Vertical scroll stitcher with sticky header/footer removal
│   │
│   ├── skyfsnap-infra-win/                 # [LAYER 4 - Windows 10/11] Native Win32/DXGI/D2D/MF/WASAPI/WinRT
│   │   └── src/
│   │       ├── alias_registry.rs           # HKCU App Paths 'ss.exe' + Start Menu COM shortcut
│   │       ├── audio_wasapi.rs             # WASAPI Loopback System Audio (16-bit stereo PCM)
│   │       ├── capture_dxgi.rs             # Multi-monitor HiDPI virtual desktop capture
│   │       ├── clipboard.rs                # CF_DIB + registered PNG + CF_UNICODETEXT + CF_HDROP + read_image
│   │       ├── editor_d2d.rs               # Direct2D + WIC 1:1 2-Row Preview & Vector Editor
│   │       ├── memory.rs                   # EmptyWorkingSet memory trimmer
│   │       ├── ocr_winrt.rs                # Offline Windows.Media.Ocr (Vietnamese + English + word boxes)
│   │       ├── overlay_d2d.rs              # Unified PrintScreen Mode Bar + Smart Window + Magnifier
│   │       ├── pin_window.rs               # Always-on-Top Layered Pin Window + Ghost Click-Through
│   │       ├── recorder_mf.rs              # Media Foundation H.264/AAC FastStart MP4 + Adaptive VFR + HUD
│   │       ├── scroll_win.rs               # Automated SendInput wheel scrolling + BitBlt frame capturer
│   │       ├── settings_d2d.rs             # Native Direct2D Control Hub + Live Hotkey Customizer
│   │       ├── single_instance.rs          # Named Mutex + PostMessageW IPC (< 5 ms)
│   │       ├── startup_registry.rs         # HKCU\...\Run auto-start manager
│   │       ├── toast_window.rs             # Floating Preview & Status Toasts + Shell SHDoDragDrop
│   │       ├── tray_hotkey.rs              # System Tray + Global Hotkeys + WH_KEYBOARD_LL PrintScreen hook
│   │       └── window_detect.rs            # DWM shadow-free top-level window detector
│   │
│   ├── skyfsnap-infra-mac/                 # [LAYER 4 - macOS 12.3+] AppKit/SCK/Metal/VideoToolbox/Vision bridges
│   └── skyfsnap-testkit/                   # [TEST ONLY] Shared in-memory fakes & domain fixtures
│
├── apps/skyfsnap/                          # [COMPOSITION ROOT] main.rs, di.rs, build.rs (Windows icon + VersionInfo)
├── packaging/                              # Windows Inno Setup / PowerShell scripts & macOS Info.plist / AppIcon
└── .github/workflows/                      # ci.yml & release.yml
```

---

## 3. Example Data Flow (Clean Architecture in Action)

Example: **"User presses `PrintScreen` → drags a region → edits in Preview → auto-copies to Clipboard"**:

```mermaid
sequenceDiagram
    participant OS as Infra (Win32/AppKit Tray)
    participant UC as Application (CaptureRegionUseCase)
    participant Cap as Port: ScreenCapturePort
    participant UI as Port: OverlayUiPort
    participant Beau as Adapter: PureRustImageBeautifier
    participant Enc as Adapter: PureRustImageEncoder
    participant Clip as Port: ClipboardPort
    participant Mem as Port: MemoryTrimmerPort

    OS->>UC: execute_interactive_with_hooks(settings, hooks)
    UC->>Cap: capture_virtual_desktop()
    Cap-->>UC: CapturedDesktop (Domain)
    UC->>UI: select_region(desktop, windows)
    UI-->>UC: OverlaySelection::CopyRegion(rect)
    UC->>Beau: apply_beautifier(cropped, config)
    Beau-->>UC: Rounded / Styled PixelBuffer
    UC->>Enc: encode(buffer, ImageFormat::Png)
    UC->>Clip: write_image(buffer, png_bytes)
    UC->>Mem: trim_working_set()
```

---

## 4. Coding Standards

1. **Error Handling:** No `.unwrap()` or `.expect()` in production code (allowed only in `#[cfg(test)]`). Use typed `DomainError` and `ApplicationError` with `Result<T, E>` throughout.
2. **Memory & `unsafe` Safety:** `#![forbid(unsafe_code)]` on every crate except `skyfsnap-infra-win` and `skyfsnap-infra-mac`. Every `unsafe` block must document `// SAFETY:` invariants and wrap OS handles in RAII `Drop` guards.
3. **Zero-Bloat Dependencies:** `skyfsnap-domain` and `skyfsnap-application` keep **0 external dependencies** for sub-second compile & test loops. Every adapter dependency is vetted for binary-size impact.
4. **Mandatory CI Gates:** Every commit must pass `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
