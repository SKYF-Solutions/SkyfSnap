# SkyfSnap (`ss`) — Testing Strategy

> **Ngôn ngữ / Language:** **Tiếng Việt** | [English](en/TESTING_STRATEGY.md)  
> Tài liệu quy định chiến lược kiểm thử, tiêu chuẩn coverage và cổng kiểm tra chất lượng (Quality Gates) cho từng Milestone của **SkyfSnap**.
> **Nguyên tắc:** Không hoàn thành Milestone nào nếu chưa có test tương ứng và toàn bộ test suite chưa xanh 100%.

---

## 1. Kim tự tháp kiểm thử (5-Layer Test Pyramid)

Nhờ cấu trúc **Clean Architecture**, phần lớn logic ứng dụng (~80%) được kiểm thử hoàn toàn độc lập với hệ điều hành:

```mermaid
flowchart TD
    L5["Layer 5: Performance, Binary Size & Memory Leak Tests (M6+)"]
    L4["Layer 4: OS Infra Contract Tests (Windows & macOS Runners)"]
    L3["Layer 3: Adapter & Golden Image Tests (skyfsnap-adapters)"]
    L2["Layer 2: Application Use Case Tests with Fakes (skyfsnap-application + testkit)"]
    L1["Layer 1: Domain Unit Tests (skyfsnap-domain — Zero IO, < 50ms)"]

    L1 --> L2 --> L3 --> L4 --> L5
```

---

## 2. Chi tiết từng tầng kiểm thử

### Layer 1 — Domain Unit Tests (`skyfsnap-domain`)
- **Vị trí:** Inline `#[cfg(test)] mod tests` trong từng module + `crates/skyfsnap-domain/tests/`.
- **Phạm vi:**
  - Hình học đa màn hình & tọa độ âm (màn hình phụ đặt bên trái/phía trên màn hình chính), chuẩn hóa `Rect` khi kéo ngược chuột, quy đổi `DpiScale` (100%, 125%, 150%, 200% Retina).
  - Bảng màu (`ColorRgba` ↔ `#RRGGBB`, `rgb(r,g,b)`).
  - `AnnotationCanvas`: thêm/chọn/di chuyển/resize/xóa đối tượng, cơ chế `Undo`/`Redo` nhiều bước, tự động tăng/giảm số thứ tự `StepBadge` (`1 -> 2 -> 3`), giới hạn biên (clamping).
  - `HotkeyBinding`: parse/format tổ hợp phím, phát hiện xung đột phím tắt.
  - `AppSettings` & `FilenameTemplate`: kiểm tra template hợp lệ, sanitize ký tự cấm của Windows/macOS (`\ / : * ? " < > |`).
- **Yêu cầu:** Chạy < 50ms, deterministic 100%, không phụ thuộc thời gian thật hay file system.

### Layer 2 — Application Use Case Tests (`skyfsnap-application` + `skyfsnap-testkit`)
- **Vị trí:** `crates/skyfsnap-application/tests/`.
- **Cơ chế:** Dùng `skyfsnap-testkit` cung cấp **In-Memory Fakes** cho toàn bộ Outbound Ports:
  - `FakeScreenCapture`, `FakeOverlayUi`, `FakeRasterizer`, `FakeClipboard`, `FakeStorage`, `FakeConfigRepo`, `FakeOcr`, `FakeVideoRecorder`, `FakePinWindow`, `FakeSingleInstance`, `FakeMemoryTrimmer`, `FakeClock`.
- **Phạm vi kịch bản (Behavior-driven):**
  - **BootstrapUseCase:** Khởi chạy lần đầu → tải config → đăng ký hotkeys → vào event loop; khởi chạy lần 2 → chuyển tiếp `AppAction` sang instance cũ và thoát ngay.
  - **CaptureRegionUseCase:**
    - Kịch bản Cancel (`Esc`) → không ghi clipboard, không lưu file, vẫn gọi `trim_working_set()`.
    - Kịch bản Copy + Auto-save bật → crop đúng vùng, rasterize annotations, ghi clipboard, lưu file đúng tên template, bắn Toast, lưu History, gọi `trim_working_set()`.
    - Kịch bản lỗi disk đầy → vẫn đảm bảo copy clipboard thành công và trả về lỗi có ngữ cảnh rõ ràng.
  - **RunOcrUseCase:** OCR có text → copy vào clipboard; ảnh chứa QR code → ưu tiên/trả kèm payload QR; OCR rỗng → xử lý êm không crash.
  - **PinImageUseCase:** Ghim ảnh từ capture & từ clipboard; zoom/opacity bị clamp trong biên an toàn `[0.2..=5.0]` và `[0.15..=1.0]`.
  - **RecordVideoUseCase:** Chuyển trạng thái hợp lệ (`Idle -> Recording -> Paused -> Recording -> Stopped -> Trimming -> Exported`), cấm gọi `pause` khi chưa `recording`.
- **Yêu cầu:** Chạy hoàn toàn offline trên mọi OS (`cargo test --workspace`).

### Layer 3 — Adapter & Golden Snapshot Tests (`skyfsnap-adapters`)
- **Vị trí:** `crates/skyfsnap-adapters/tests/`.
- **Phạm vi:**
  - `IniConfigRepository`: đọc/ghi round-trip, giữ nguyên giá trị mặc định khi file thiếu key hoặc bị lỗi 1 dòng.
  - `FsStorageAdapter`: tạo thư mục tự động, chống ghi đè file trùng tên (tự thêm `_1`, `_2`), giới hạn tối đa N file trong Quick History cache.
  - `VectorRasterizer` (**Golden Pixel Tests**): vẽ các đối tượng mẫu (Arrow, Rect, Blur, Step `1`) lên buffer cố định (VD: 128×128) và khẳng định pixel đầu ra khớp chính xác vùng vẽ & hiệu ứng làm mờ.
  - `ImageEncoderAdapter`: encode PNG/JPEG/WebP/GIF ra bytes hợp lệ (kiểm tra magic header & decode ngược lại đúng kích thước).
  - `QrDecoderAdapter`: giải mã ảnh QR mẫu.
  - `ImageStitcher`: ghép 2–3 frame giả lập cuộn trang với độ chồng lấn biết trước và kiểm tra chiều cao & độ khớp ảnh kết quả.

### Layer 4 — OS Infrastructure Contract Tests (`skyfsnap-infra-win`, `skyfsnap-infra-mac`)
- **Vị trí:** `crates/skyfsnap-infra-win/tests/` & `crates/skyfsnap-infra-mac/tests/`.
- **Phạm vi:** Kiểm tra hợp đồng thực tế với OS API:
  - **Single-Instance & IPC:** Mở listener giả lập → gửi `AppAction::Ping` → xác nhận nhận đúng action trong < 20ms.
  - **Clipboard Round-Trip:** Ghi text/ảnh xuống OS clipboard → đọc ngược lại đúng dữ liệu.
  - **Alias Registry (Sandboxed):** Kiểm tra logic sinh đường dẫn Registry/Shortcut mà không phá cấu hình người dùng khi chạy test tự động.
  - **Capture & OCR Smoke Test:** Đánh dấu `#[ignore]` cho môi trường headless CI không có màn hình; chạy tường minh bằng `cargo test -- --ignored` trên máy Windows/Mac thật trước khi chốt mỗi Milestone.

### Layer 5 — Performance, Size & Memory Regression Checks (Từ M0 → M6)
- **Binary Size Check:** Script kiểm tra sau `cargo build --release`:
  - Windows `skyfSnap.exe` < **5 MB**.
  - macOS Universal binary < **8 MB**.
- **Memory & Handle Leak Check:**
  - Stress test lặp 100 chu kỳ Capture → Render → Dispose và kiểm tra Working Set (Win) / Resident Memory (Mac) quay lại ngưỡng idle (< 8 MB Win / < 15 MB Mac), số GDI/Win32 Handles không tăng tuyến tính.
- **Latency Benchmark:** Đo thời gian từ lúc nhận trigger đến lúc đóng băng khung hình < **16 ms**.

---

## 3. Yêu cầu Testing cho từng Milestone

| Milestone | Bắt buộc phải pass trước khi qua Milestone kế tiếp |
| :--- | :--- |
| **M0** | Unit tests `domain` (action, hotkey, settings) + Use Case tests `bootstrap` & `manage_alias` (với Fakes) + `IniConfigRepository` tests + Windows Single-Instance IPC contract test + kiểm tra RAM idle thực tế < 8 MB. |
| **M1** | Unit tests `geometry` (multi-monitor, DPI) & `color` + Use Case tests `capture_region` + Image encoder tests + Smoke test DXGI/SCK capture thật trên máy. |
| **M2** | Unit tests `AnnotationCanvas` (Undo/Redo, Step `1-2-3`, move/resize) + Golden Pixel Tests cho `VectorRasterizer` (Arrow, Box, Blur, Text). |
| **M3** | Use Case tests `pin_image` & `run_ocr` + `QrDecoder` tests + `DiskHistoryRepository` tests + Smoke test OCR tiếng Việt thật. |
| **M4** | State-machine tests `record_video` + GIF quantization tests + Smoke test quay 60fps & audio sync trên máy thật. |
| **M5** | `ImageStitcher` tests (nhiều mức overlap) + `manage_settings` tests. |
| **M6** | Full Stress Test 100x capture (0 memory/handle leak) + Size & Latency Benchmark pass toàn bộ KPI. |
| **M7** | End-to-end cài đặt sạch trên máy Windows & macOS (sign + notarize pass Gatekeeper). |

---

## 4. Cổng kiểm tra tự động (CI Quality Gates)

Mọi lần commit / push đều phải vượt qua 4 bước bắt buộc trên cả `windows-latest` và `macos-latest`:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release
```
