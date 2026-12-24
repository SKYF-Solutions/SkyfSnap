# SkyfSnap (`ss`) — 5-Layer Testing Strategy

> **Language:** **English** | [Tiếng Việt](../TESTING_STRATEGY.md)  
> **Rule:** No milestone is marked complete until its corresponding tests are implemented and the entire test suite passes 100% with zero Clippy warnings.

---

## 1. 5-Layer Test Pyramid

Thanks to **Clean Architecture**, ~80% of SkyfSnap's business logic runs completely offline and OS-independently:

```mermaid
flowchart TD
    L5["Layer 5: Performance, Binary Size & 100x Memory/Handle Leak Stress Tests"]
    L4["Layer 4: Real OS Infra Contract Tests (Win32 / Media Foundation / WinRT OCR / IPC)"]
    L3["Layer 3: Adapter, Codec, Stitcher & Golden Pixel Tests (skyfsnap-adapters)"]
    L2["Layer 2: Application Use Case Tests with In-Memory Fakes (skyfsnap-application + testkit)"]
    L1["Layer 1: Pure Domain Unit Tests (skyfsnap-domain — Zero IO, < 50ms)"]

    L1 --> L2 --> L3 --> L4 --> L5
```

---

## 2. Layer Details

### Layer 1 — Domain Unit Tests (`skyfsnap-domain`)
- Multi-monitor negative coordinates, reversed-drag `Rect` normalization, HiDPI scale conversions.
- `ColorRgba` ↔ `#RRGGBB` formatting and malformed input rejection.
- `AnnotationCanvas`: Undo/Redo stack invariants, auto-incrementing & rollback of `StepBadge` (`1 → 2 → 3`).
- `HotkeyBinding`: parsing, formatting, and duplicate-binding conflict detection.
- `FilenameTemplate`: illegal path character rejection and timestamp rendering.
- `BeautifierConfig`: preset round-trips and proportional 4K padding calculations.
- `RecordingSession`: H.264 YUV420p even-dimension alignment and recording state-machine transition guards.
- `PinnedWindowState`: zoom/opacity clamping and Ghost mode opacity save/restore.
- `pii`: linear zero-regex detection of Email, Vietnamese/Intl phone numbers, IPv4, JWT, API keys (`sk-`, `ghp_`, `AKIA`, `Bearer ...`), and 16-digit card numbers.

### Layer 2 — Application Use Case Tests (`skyfsnap-application` + `skyfsnap-testkit`)
Uses in-memory fakes (`FakeScreenCapture`, `FakeOverlayUi`, `FakeClipboard`, `FakeStorage`, `FakeVideoRecorder`, `FakePinWindow`, `FakeOcrEngine`, `FakeQrDecoder`, `FakeScrollCapturer`, `FakeMemoryTrimmer`, etc.) to verify:
- `BootstrapUseCase`: single-instance forwarding vs. primary tray launch, config conflict rejection, alias register/unregister.
- `CaptureRegionUseCase`: cancel hygiene, color picker HEX copy, active window, last region reuse, Editor vs. Toast routing, Beautifier invocation.
- `ManageSettingsUseCase`: persistence + OS login startup sync + rollback on conflicting hotkeys.
- `RecordVideoUseCase`: even-dimension alignment, `.mp4` `CF_HDROP` clipboard copy, `.gif` preset, cancel cleanup.
- `PinImageUseCase`: clipboard image pin + empty clipboard handling + RAM trimming.
- `RunOcrUseCase`: interactive OCR copy, 1-Click Smart Redact bounding boxes, QR decode & copy.
- `ScrollCaptureUseCase`: multi-frame capture → stitch → RAM trimming.

### Layer 3 — Adapter & Golden Pixel Tests (`skyfsnap-adapters`)
- `IniConfigRepository`: full settings round-trip and resilient fallback on malformed lines.
- `FsStorageAdapter`: collision-safe unique naming (`_1`, `_2`).
- `PureRustCanvasRasterizer`: **Golden Pixel Tests** verifying arrows, mosaic blur, and spotlight darkening on deterministic pixel buffers.
- `PureRustImageBeautifier`: rounded transparent corners when BG is off, transparent shadow preset, and mesh gradient backdrop preservation.
- `PureRustImageEncoder` & `PureRustGifEncoder`: valid PNG, WebP, JPEG, and multi-frame GIF89a headers.
- `PureRustQrDecoder`, `JsonlHistoryStore`, `ShellPostActionHook`, and `PureRustScrollStitcher` (verifying sticky top header & bottom footer stripping without duplication).
- `hardening_4k_tests`: full **3840×2160 4K UHD** capture through Rasterizer + Rounded Corners + Mesh Backdrop Beautifier + WebP encoding.

### Layer 4 — Real OS Infrastructure Contract Tests (`skyfsnap-infra-win` / `skyfsnap-infra-mac`)
- `win32_ipc_contract`: real Win32 Named Mutex + `PostMessageW` forwarding verified `< 20 ms`.
- `win32_capture_contract`: real Win32 Clipboard text & image write.
- `win32_ocr_contract`: real offline `Windows.Media.Ocr` execution + Win32 Clipboard DIB write/read pixel round-trip.
- `win32_video_contract`: real Windows Media Foundation **H.264 MP4** AND **H.264 + AAC Audio MP4** muxing verifying ISO `ftyp` container validity.

### Layer 5 — Hardening, Binary Size & Leak Regression Checks
- `win32_hardening_stress`: 100 consecutive capture/crop/clipboard/trim cycles verifying **0 GDI object leaks**, **0 USER object leaks**, **0 handle leaks**, and bounded private memory via `GetGuiResources`, `GetProcessHandleCount`, and `GetProcessMemoryInfo`.
- Automated CI binary size gate: **< 5 MB** on Windows, **< 8 MB** on macOS.

---

## 3. Automated CI Quality Gates

Every push and pull request runs on both `windows-latest` and `macos-latest`:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release
```
