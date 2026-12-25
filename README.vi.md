<p align="center">
  <img src="assets/skyfSnap_icon.png" alt="SkyfSnap Icon" width="128" height="128" />
</p>

<h1 align="center">SkyfSnap (<code>ss</code>)</h1>

<p align="center">
  <strong>Phần mềm chụp ảnh &amp; quay video màn hình siêu tốc, siêu nhẹ cho Windows 10/11</strong> (bản macOS đang phát triển)<br/>
  Xây dựng theo <strong>Clean Architecture</strong> bằng <strong>Rust + Native OS APIs</strong> — <em>0 MB FFmpeg &bull; 0 Electron / WebView</em>
</p>

<p align="center">
  <a href="README.md">English</a> &nbsp;|&nbsp; <strong>Tiếng Việt</strong>
</p>

<p align="center">
  <code>~640 KB EXE</code> &bull; <code>~380 KB Portable ZIP</code> &bull; <code>~2 MB Private RAM</code> &bull; <code>4 ms IPC</code> &bull; <code>93/93 Tests</code>
</p>

<p align="center">
  <img src="docs/images/editor.png" alt="Màn hình preview với tiêu đề tô sáng, khung, đánh số, mũi tên, chữ và email đã làm mờ" width="860" />
</p>

---

## Tại sao chọn SkyfSnap (`ss`)?

| | **SkyfSnap (`ss`)** |
| :--- | :--- |
| **App** | ~1,1 MB, một file `.exe` duy nhất, không cần cài thêm gì |
| **File tải** | zip ~790 KB, không cần quyền Admin |
| **RAM chạy nền** | ~3,4 MB riêng (~2,2 MB khi tắt báo bản mới) |
| **Quay video** | H.264 + âm thanh máy tính bằng Windows Media Foundation, không cần FFmpeg |
| **Gửi nhanh** | Ảnh và video tự sao chép: bấm `Ctrl+V` trong Zalo, Discord, Slack |
| **Riêng tư** | Ảnh chụp không rời khỏi máy bạn; đọc chữ và che thông tin đều chạy offline. App chỉ dùng mạng để hỏi GitHub mỗi ngày một lần xem có bản mới không, tắt được trong Cài đặt |
| **Giấy phép** | Miễn phí, mã nguồn mở (MIT) |


---

## Tính năng nổi bật (Chỉ cần nhớ đúng 1 phím `PrintScreen`)

- **Unified `PrintScreen` Mode Bar:** Bấm `PrintScreen` (hoặc `Alt+A`, hoặc gõ `ss` trong Windows Search / `Win+R`) để chọn tức thì: **Chụp ảnh**, **Quay Video**, **Cuộn trang**, **OCR / QR**, **Ghim ảnh**, **Cài đặt**.
- **Chụp màn hình siêu tốc đa màn hình 4K (HiDPI PerMonitorV2):** Smart Window auto-snap không viền bóng thừa, kính lúp soi pixel 11×11, Color Picker (`C` copy `#RRGGBB`), chụp lại vùng cũ (`Ctrl+Shift+L`).
- **Preview &amp; Edit (Light / Dark Mode):**
  - **Vẽ xong vẫn sửa được:** kéo để di chuyển, kéo chấm tròn để đổi cỡ, đổi màu, bấm đúp để sửa chữ, `Delete` để xóa; công cụ **Chọn** (`V`).
  - 8 công cụ vẽ vector: `Pen`, `Highlight`, `Arrow`, `Box`, **`Text` phụ đề tiếng Việt có dấu**, **`1-2-3` tự tăng**, `Blur` Mosaic, `Spotlight`.
  - **Thanh trượt độ dày nét giống Paint (`1px`–`24px`)** kéo chuột / lăn con lăn / phím `[` `]`.
  - **Showcase Background Beautifier:** 5 nền loang màu (Cực quang, Hoàng hôn, Đại dương, Sương mai, Nửa đêm) &amp; Trong suốt chọn 1-click + đổ bóng mềm + mặc định tự bo tròn 4 góc `14px` cực sạch.
  - Undo/Redo vô hạn + **Auto-Sync Clipboard** sau mỗi nét vẽ.
- **Quay màn hình ra MP4 hoặc GIF** (`Ctrl+Shift+R`, [xem cách dùng](#quay-màn-hình)):
  - **Windows Media Foundation H.264 Main Profile (GPU)** + **WASAPI Loopback System Audio (AAC 128 kbps)** + **FastStart MP4** + **Adaptive VFR** (màn đứng yên tự bỏ frame thừa → chữ UI sắc nét mà dung lượng cực nhẹ).
  - **Pure-Rust Compact GIF** + **Auto-copy file MP4/GIF vào Clipboard (`CF_HDROP`)** để `Ctrl+V` dán thẳng vào khung chat.
  - Thanh HUD nổi tự ẩn khỏi video (`WDA_EXCLUDEFROMCAPTURE`).
- **Vũ khí tiện ích hàng ngày:**
  - **Pin to Screen + Ghost Click-Through Mode:** Ghim ảnh nổi Always-on-Top, lăn chuột Zoom, `Ctrl+Lăn` chỉnh độ mờ, phím **`G`** bật bấm xuyên chuột xuống IDE/Browser (giữ **`Alt`** để tóm lại).
  - **Đọc chữ offline, có tiếng Việt + 1-Click `Che tự động`:** Tự động tìm và làm mờ Email, SĐT, IPv4, JWT, API Key (`sk-`, `ghp_`, `AKIA`, `Bearer ...`), số thẻ 16 số. Hãy xem lại ảnh trước khi gửi vì có thể sót. Windows không có OCR tiếng Việt nên app mang theo bộ đọc nhỏ của riêng mình; các tiếng khác dùng ngôn ngữ đã cài trong Windows.
  - **Pure-Rust QR Scanner**, **Scrolling Capture** (tự cuộn &amp; tự loại header/footer dính), **Nhật ký chụp (`history.jsonl`, chưa có màn hình xem lại)**, **Shell Drag &amp; Drop Toast**, và **External CLI Action Hook (`post_action_command`)**.

---

## Hình ảnh

> Báo cáo trong ảnh là dữ liệu mẫu. Giao diện có tiếng Việt và tiếng Anh: **Cài đặt → Hệ thống → Ngôn ngữ**.

### Một phím cho mọi kiểu chụp

Bấm `PrintScreen`, màn hình đứng yên và hiện thanh chọn: chụp ảnh, quay video, cuộn trang, OCR / QR, ghim ảnh, cài đặt. Kéo chuột để chọn vùng; kính lúp cho thấy đúng từng pixel và mã màu.

<p align="center">
  <img src="docs/images/mode-bar.png" alt="Thanh chọn sáu chế độ" width="620" />
</p>
<p align="center">
  <img src="docs/images/capture.png" alt="Đang chọn một biểu đồ trên màn hình, có nhãn kích thước và kính lúp" width="760" />
</p>

### Quay màn hình

Bấm `Ctrl+Shift+R`, hoặc bấm `PrintScreen` rồi chọn **Quay Video**, sau đó kéo chọn vùng muốn quay.

<p align="center">
  <img src="docs/images/record-select.png" alt="Đang chọn vùng quay, khung màu cam đỏ" width="760" />
</p>

Một thanh nhỏ hiện thời gian và các nút tạm dừng, dừng, hủy. Thanh này không lọt vào video. Phím tắt: `Space` tạm dừng, `Enter` hoặc `F9` dừng, `Esc` hủy.

<p align="center">
  <img src="docs/images/record-bar.png" alt="Thanh điều khiển quay với thời gian, định dạng, kích thước và các nút Tạm dừng, Dừng, Hủy" width="500" />
</p>

Dừng xong, file được lưu và sao chép sẵn, bấm `Ctrl+V` là gửi được qua Zalo, Discord, Slack.

| Kiểu quay | Hợp với |
| :--- | :--- |
| **Gửi chat**: MP4, 30 fps | File nhẹ mà chữ trên màn hình vẫn nét |
| **Mượt 60fps**: MP4, 60 fps | Demo và chuyển động nhanh |
| **Ảnh động GIF**: 12 fps, không tiếng | Đoạn ngắn tự lặp trong khung chat |

MP4 thu tiếng đang phát ra loa, không thu micro. Có thể hiện hoặc ẩn con trỏ chuột.

<p align="center">
  <img src="docs/images/settings-video.png" alt="Trang cài đặt Quay video với ba kiểu quay" width="760" />
</p>

### Khung nền

Cực quang, Hoàng hôn, Đại dương, Sương mai, Nửa đêm và Trong suốt. Mặc định tắt; nhấn `G` trong màn hình preview để thêm.

<p align="center">
  <img src="docs/images/backdrops.png" alt="Cùng một ảnh trên sáu loại khung nền" width="860" />
</p>

### Cài đặt, giao diện sáng và tối

<p align="center">
  <img src="docs/images/settings-backdrop.png" alt="Trang Khung nền ở giao diện sáng" width="49%" />
  <img src="docs/images/settings-hotkeys.png" alt="Trang Phím tắt ở giao diện tối" width="49%" />
</p>

---

## Cài đặt nhanh (Windows 10/11)

1. Tải `skyfSnap-v0.1.4-windows-x64-portable.zip` từ mục [**Releases**](https://github.com/SKYF-Solutions/SkyfSnap/releases/latest). Bản v0.1.4 chưa có `setup.exe` vì Microsoft Defender còn báo nhầm bộ cài; dùng bản zip cập nhật đè lên bản cũ nào cũng được.
2. Giải nén và chuột phải **`Install-skyfSnap.ps1` → Run with PowerShell** (không cần quyền Admin; tự đăng ký alias `ss`, tự khởi động cùng Windows) — hoặc chạy thẳng `skyfSnap.exe` ở chế độ Portable.
3. Bấm **`PrintScreen`** để bắt đầu!

---

### Phần mềm diệt virus báo app nguy hiểm?

Khi quét file `.exe` v0.1.4 trên VirusTotal ngày 25/12/2026, 3/69 hãng có cảnh báo: Bkav Pro, SecureAge và Trapmine. Microsoft Defender không báo. Bọn mình cho rằng đây là nhận nhầm: app còn mới, chưa có chữ ký số, lại cần chụp màn hình và đăng ký phím tắt toàn hệ thống nên dễ bị nghi. Mã nguồn công khai, file do GitHub build từ chính mã nguồn đó, và bạn có thể đối chiếu bằng `SHA256SUMS.txt`. Nếu máy bạn chặn app và bạn chưa yên tâm, đừng tắt diệt virus: hãy chờ bản sau hoặc tự build từ mã nguồn.

Microsoft Defender từng gắn nhãn `Trojan:Win32/Wacatac.B!ml` cho bản v0.1.3. Đuôi `!ml` nghĩa là máy học đoán, không phải trùng với virus nào đã biết, và app mới chưa ký số hay gặp chuyện này. Bạn có thể tự kiểm tra: mỗi bản đều do GitHub Actions build từ chính mã nguồn này, `SHA256SUMS.txt` ghi mã của từng file, và bạn quét được file trên [VirusTotal](https://www.virustotal.com). Nếu chưa yên tâm với file bị báo, hãy chờ bản được Defender chấp nhận hoặc tự build từ mã nguồn.

---

## Build &amp; Kiểm thử từ mã nguồn

```powershell
# Kiểm tra format, strict clippy và chạy toàn bộ 134 tests (gồm 100x leak test & 4K stress test)
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Build release & đóng gói bản phân phối trong dist\
.\packaging\windows\build_release.ps1
```

## Tài liệu dự án

| Tài liệu | Tiếng Việt | English |
| :--- | :--- | :--- |
| **Kế hoạch tổng thể (M0–M7)** | [docs/MASTER_PLAN.md](docs/MASTER_PLAN.md) | [docs/en/MASTER_PLAN.md](docs/en/MASTER_PLAN.md) |
| **Kiến trúc Clean Architecture** | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | [docs/en/ARCHITECTURE.md](docs/en/ARCHITECTURE.md) |
| **Chiến lược kiểm thử 5 tầng** | [docs/TESTING_STRATEGY.md](docs/TESTING_STRATEGY.md) | [docs/en/TESTING_STRATEGY.md](docs/en/TESTING_STRATEGY.md) |
| **Phân tích ShareX &amp; Đề xuất** | [docs/SHAREX_ANALYSIS_AND_PROPOSALS.md](docs/SHAREX_ANALYSIS_AND_PROPOSALS.md) | [docs/en/SHAREX_ANALYSIS_AND_PROPOSALS.md](docs/en/SHAREX_ANALYSIS_AND_PROPOSALS.md) |
| **Trạng thái tiến độ &amp; Benchmark** | [docs/PROGRESS_STATUS.md](docs/PROGRESS_STATUS.md) | [docs/en/PROGRESS_STATUS.md](docs/en/PROGRESS_STATUS.md) |

---

<p align="center">
  <strong>Copyright © 2027 <a href="https://skyf.vn">@skyf.vn</a></strong> &bull; Giấy phép <a href="LICENSE">MIT License</a>
</p>
