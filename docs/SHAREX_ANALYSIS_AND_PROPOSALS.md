# Phân tích hệ tính năng ShareX & Đề xuất sản phẩm cho `SkyfSnap` (`ss`)

> **Ngôn ngữ / Language:** **Tiếng Việt** | [English](en/SHAREX_ANALYSIS_AND_PROPOSALS.md)  
> **Tài liệu tham chiếu:** [MASTER_PLAN.md](MASTER_PLAN.md) · [ARCHITECTURE.md](ARCHITECTURE.md)  
> **Mục tiêu tài liệu:** Giải phẫu toàn diện hệ tính năng của ShareX, đối chiếu với Windows Snipping Tool, macOS Screenshot, Snipaste và CleanShot X; từ đó chốt danh mục tính năng **Nên làm (Tier 1)**, **Nên vượt trội (Tier 2)**, và **Cố tình cắt bỏ (Tier 3)**, đồng thời ánh xạ chi tiết vào Clean Architecture 5 tầng và lộ trình M1–M7 của `skyfSnap` (`ss`) mà vẫn giữ vững kỷ luật **bộ cài < 5–8 MB**, **RAM idle < 8–15 MB**, **mở overlay < 16 ms**.

---

## Tóm tắt điều hành (Executive Summary)

ShareX là "con dao Thụy Sĩ" vĩ đại nhất trên Windows cho chụp màn hình và tự động hóa, nhưng sau hơn một thập kỷ tích lũy tính năng, ShareX đã trở thành một nền tảng cồng kềnh (**~100 MB** bộ cài .NET 9.0 self-contained + **~70–120 MB** FFmpeg, giao diện nhiều tầng rối rắm, chỉ gắn chặt Windows).

Trong khi đó, thị trường tồn tại một **khoảng trống rõ rệt**:
- **Windows Snipping Tool** tiện sẵn có nhưng chậm, thiếu Pin, thiếu Beautifier, annotation nghèo nàn.
- **macOS Screenshot** gọn nhưng bất tiện khi muốn annotate nhanh, không có Scrolling Capture, không có Pin, không có GIF/Audio mượt.
- **Snipaste** xuất sắc ở Pin-to-Screen và tốc độ, nhưng đóng nguồn, bản miễn phí bị giới hạn, không quay video/OCR/Beautifier.
- **CleanShot X** là chuẩn mực UX/UI (Quick Overlay, Drag & Drop Toast, Beautifier, Scrolling, Video), nhưng **độc quyền macOS và trả phí (\$29+)**.

**Định vị chiến thắng của `skyfSnap` (`ss`):**  
*Tốc độ & Pin mượt như Snipaste + Thẩm mỹ & Toast kéo thả như CleanShot X + Sức mạnh cốt lõi (Workflow, Step 1-2-3, Smart Scrolling, Last Region, CLI Hook) của ShareX — nhưng chỉ nặng **< 5 MB (Win) / < 8 MB (Mac)**, chạy đa nền tảng thuần Native Rust, 0 MB FFmpeg, 0 MB WebView.*

---

## Phần 1: Bản đồ hệ tính năng của ShareX & So sánh đối thủ

### 1.1. Bản đồ 7 nhóm tính năng của ShareX

#### 1. Capture (Chụp màn hình)
| Tính năng | Mô tả chi tiết trong ShareX | Mức độ dùng thực tế |
| :--- | :--- | :--- |
| **Fullscreen / Active Monitor** | Chụp toàn bộ màn hình ảo hoặc màn hình chứa con trỏ. | Cao |
| **Active Window / Window Menu** | Chụp cửa sổ đang focus (tùy chọn bo viền/bóng DWM) hoặc chọn từ danh sách cửa sổ. | Cao |
| **Region Capture** | Đóng băng màn hình, phát hiện tự động cửa sổ/control UI (Smart Region), kính lúp (Magnifier), vẽ hình chữ nhật/ellipse/freehand/multi-region. | **Rất cao (Cốt lõi)** |
| **Region (Light / Transparent)** | Chế độ overlay siêu giản lược bỏ thanh công cụ, hoặc chọn vùng trong suốt không đóng băng màn hình. | Trung bình |
| **Last Region** | Chụp lại chính xác tọa độ vùng vừa chụp trước đó bằng 1 phím tắt. | Cao (Dev/QA/Docs) |
| **Scrolling Capture** | Tự động cuộn trang web/tài liệu dài và ghép ảnh. Từ **v16–v17** đã viết lại thuật toán edge-detection và bổ sung *Auto-ignore bottom edge* (bỏ qua thanh cuộn/footer cố định 50px). | Cao |
| **Text Capture (OCR)** | Chọn vùng để trích xuất chữ. Trước dùng Windows OCR / OCR.space API; các bản mới chuyển hướng sang AI OCR cục bộ (PaddleOCR). | Cao |
| **Auto Capture** | Hẹn giờ chụp tự động lặp lại theo chu kỳ N giây. | Rất thấp (Niche) |
| **Webpage Capture** | Nhập URL để render và chụp full trang web. | Rất thấp (Trình duyệt đã có) |

#### 2. Screen Recording & Motion (Quay màn hình & Video)
- **Screen Recording (MP4/MKV/WebM):** Dựa vào **FFmpeg** (từ v16 hỗ trợ `ddagrab` DXGI + GPU encoders NVENC / QuickSync / AMF / AV1). Hỗ trợ Pause/Resume từ tray menu, ghi System Audio + Micro. *(Ghi chú: các bản ShareX rất mới bắt đầu thử nghiệm bộ quay native để giảm phụ thuộc FFmpeg, nhưng hệ sinh thái video của ShareX vẫn gắn chặt với FFmpeg cho chuyển đổi/GIF).*
- **GIF Recording:** Quay trực tiếp vùng màn hình ra ảnh động GIF (2-pass palette via FFmpeg).
- **Video Converter & Video Thumbnailer:** Công cụ chuyển đổi định dạng video và tạo lưới ảnh preview (contact sheet) từ file video.

#### 3. Annotation / Image Editor (Chỉnh sửa & Chú thích)
- **Hình khối & Vẽ:** Rectangle, Ellipse, Freehand, Line, Arrow (tùy chỉnh đầu mũi tên, đường cong), Polygon.
- **Văn bản & Hướng dẫn:** Text (outline / background), Speech Balloon (bong bóng hội thoại), **Step (`1-2-3` tự tăng số thứ tự)**, Cursor icon, Sticker, Magnify (phóng to 1 vùng tròn/vuông trên ảnh).
- **Che mờ & Nhấn mạnh:** Blur, Pixelate, **Highlight** (bút dạ quang nhân màu/blend), **Spotlight** (làm tối toàn bộ ảnh trừ vùng được chọn), Smart Eraser (lấy màu nền xung quanh đè lên).
- **Thao tác ảnh:** Crop, Cut out (cắt bỏ dải ngang/dọc ở giữa ảnh), Resize, Canvas expand, Rotate/Flip, chèn ảnh phụ.
- **Image Effects & Beautifier:** Hệ thống hiệu ứng hậu kỳ đồ sộ (Drop Shadow, Border, Rounded Corners, Torn Edge, Watermark chữ/ảnh, Reflection, Skew, Color Filters) và công cụ **Beautify Image** (thêm khung nền gradient/padding cho ảnh).

#### 4. After-Capture Workflow & Automation (Tự động hóa sau chụp)
- **After-Capture Tasks Pipeline:** Chuỗi hành động nối tiếp chạy tự động sau khi chụp: *Show Quick Task Menu → Beautify / Add Image Effects → Open in Image Editor → Copy Image to Clipboard → Pin to Screen → Print → Save to File / Save As / Save Thumbnail → Perform External CLI Actions → Copy File / Path → Upload to Host*.
- **After-Upload Tasks:** Rút gọn URL, copy URL vào clipboard, mở trình duyệt, hiển thị QR của link.
- **File Naming Templates:** Đặt tên file tự động theo token (`%y-%mo-%d_%h-%mi-%s_%pn`, tên tiến trình, tiêu đề cửa sổ, số thứ tự).
- **External CLI Actions:** Chuyển đường dẫn file vừa chụp vào tool dòng lệnh bên ngoài (`pngquant`, script Python/PowerShell, v.v.).
- **Watch Folders:** Theo dõi thư mục bất kỳ để tự động xử lý/upload file mới xuất hiện.

#### 5. Productivity Tools (Bộ tiện ích rời)
ShareX nhồi gần 20 tiện ích vào menu `Tools`:
- **Liên quan trực tiếp màn hình/ảnh:** Screen Color Picker, Color Picker (bảng màu đầy đủ), Ruler (thước đo pixel/khoảng cách/góc), OCR, QR Code (tạo & đọc), Pin to Screen, Image Combiner (ghép nhiều ảnh ngang/dọc), Image Splitter (cắt ảnh thành lưới), Image Thumbnailer, Image Effects editor.
- **Tiện ích hệ thống/mạng không liên quan chụp ảnh:** Hash Check (MD5/SHA-256), Directory Indexer (xuất cây thư mục ra HTML/XML), DNS Changer, Monitor Test (test điểm chết màn hình), Video Converter, Video Thumbnailer, Tweet/IRC legacy tools.

#### 6. Upload & Destinations (Hệ sinh thái tải lên)
- Tích hợp sẵn **80+ dịch vụ** chia làm 4 nhóm: Image Uploaders (Imgur, Flickr, Chevereto...), Text Uploaders (Pastebin, GitHub Gist...), File Uploaders (Dropbox, Google Drive, OneDrive, AWS S3, Azure, Backblaze B2, FTP/SFTP, OwnCloud/Nextcloud...), URL Shorteners (Bitly, TinyURL...).
- Hỗ trợ **Custom Uploader (`.sxcu`)** cấu hình HTTP POST/JSON để gửi ảnh lên server tự host, upload qua Clipboard / Drag-drop / Windows Context Menu.

#### 7. Hotkeys & Custom Workflows
- Không giới hạn số phím tắt; **mỗi phím tắt có thể ghi đè toàn bộ cấu hình** (Capture mode, After-capture tasks, Image effects, Destination, File naming). Ví dụ: `Ctrl+1` chụp vùng → copy nhanh; `Ctrl+2` chụp vùng → mở editor + beautify → lưu file; `Ctrl+3` chụp vùng → OCR.
- Lịch sử chụp từ **v18** chuyển từ `History.json` sang **SQLite (`History.db`)** kèm Image History Viewer dạng lưới.

---

### 1.2. So sánh toàn diện với đối thủ hiện đại

| Tiêu chí | **ShareX** | **Windows Snipping Tool** | **macOS Screenshot** | **Snipaste** | **CleanShot X** | **`skyfSnap` (`ss`) (Mục tiêu)** |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Nền tảng** | Windows *(Mac/Linux mới preview)* | Windows 10/11 | macOS | Win / Mac / Linux | Chỉ macOS | **Windows 10/11 & macOS 12.3+** |
| **Chi phí / License** | Miễn phí, Open Source | Có sẵn trong OS | Có sẵn trong OS | Free (Pro trả phí) | Trả phí (\$29+) | **Miễn phí, Open Source** |
| **Dung lượng cài đặt** | ~100 MB + ~90 MB FFmpeg | Có sẵn (nhưng UWP nặng) | Có sẵn | ~25–45 MB | ~50–70 MB | **< 5 MB (Win) / < 8 MB (Mac)** |
| **RAM chạy nền (Idle)** | 25–60 MB (lên 150+ MB khi dùng) | 50–120 MB (khi mở) | ~15–30 MB | 20–45 MB | 50–120 MB | **< 8 MB (Win) / < 15 MB (Mac)** |
| **Tốc độ mở Overlay** | Trung bình (50–150 ms) | Chậm (250–600 ms) | Nhanh (~30 ms) | Rất nhanh (< 20 ms) | Rất nhanh (< 25 ms) | **Tức thì (< 16 ms / 1 frame)** |
| **Smart Region Detect** | Tốt (Window + UI controls) | Chỉ Window cơ bản | Chỉ Window | **Xuất sắc (từng UI element)** | Tốt (Window) | **Tốt (Window + DWM/CGWindow)** |
| **Inline Annotation** | Tách 2 bước (hoặc toolbar rối) | Mở cửa sổ riêng, sơ sài | Mở Preview, ít công cụ | **Tốt (Vector trực tiếp)** | **Xuất sắc (mượt & đẹp)** | **Inline Vector 60fps + Step 1-2-3** |
| **Pin to Screen** | Cơ bản | Không có | Không có | **Tốt nhất thị trường** | Tốt | **Đẳng cấp Snipaste (Zoom/Opacity/Ghost)** |
| **Background Beautifier** | Có, nhưng chỉnh thủ công rối | Không có | Không có | Không có | **Tốt nhất (1-click đẹp ngay)** | **1-Click Beautifier thuần Rust** |
| **Drag & Drop Toast** | Toast báo kết quả, kéo thả kém | Notification tĩnh | Có thumbnail góc phải | Không có | **Xuất sắc (Quick Access Overlay)** | **Floating Toast + Native Drag & Drop** |
| **Offline OCR tiếng Việt** | Tốt (WinOCR / PaddleOCR nặng) | Tốt (WinOCR) | Tốt (Live Text / Vision) | Không có | Tốt (Vision) | **Native 0 MB (WinRT OCR / Vision) + Smart Redact** |
| **Quay Video 60fps & GIF** | Rất mạnh (cần FFmpeg) | Cơ bản (MP4, thiếu GIF/Audio tốt) | Cơ bản (MOV, không system audio) | Không có | **Xuất sắc (MP4/GIF/Trim)** | **Hardware Native 60fps + GIF + Trim (0 MB FFmpeg)** |
| **Scrolling Capture** | Mạnh (v16–17 auto-ignore edge) | Không có | Không có | Không có | Rất tốt | **Smart Scrolling + Auto-ignore edge** |
| **Workflow & Upload** | **Vô đối (80+ host, custom flow)** | Không có | Rất ít | Rất ít | CleanShot Cloud | **Workflow Presets gọn + External CLI Hook** |

---

## Phần 2: Điểm yếu / Nỗi đau của ShareX & Lý do không nên copy mù quáng

Nếu bê nguyên mô hình của ShareX vào `skyfSnap`, dự án sẽ phá vỡ ngay lập tức các mục tiêu cốt lõi trong [MASTER_PLAN.md](MASTER_PLAN.md). Dưới đây là 6 "nỗi đau" lớn nhất của ShareX:

### 1. Feature Bloat & Quá tải nhận thức (Cognitive Overload)
- Menu chính, menu chuột phải tray và bảng `Task Settings` của ShareX có hàng trăm checkbox lồng qua 3–4 tầng cửa sổ.
- 80% người dùng chỉ sử dụng dưới 15% tính năng (chụp vùng, vẽ mũi tên/chữ/blur, copy/lưu, OCR, quay clip ngắn), nhưng phải trả giá bằng sự rối rắm mỗi khi tìm một tùy chọn đơn giản như "tắt tự động upload" hay "đổi thư mục lưu".
- Nhồi các công cụ không liên quan (DNS Changer, Hash Check, Directory Indexer, Monitor Test, IRC) làm mờ bản sắc sản phẩm.

### 2. Trọng lượng nặng nề: .NET Runtime + FFmpeg + AI Models
- Từ **ShareX v18**, việc chuyển sang **.NET 9.0 self-contained** đẩy bộ cài lên **~100–106 MB**.
- Để quay video/GIF, ShareX cần tải thêm **FFmpeg (~70–120 MB)**.
- Nếu đi theo hướng nhúng AI OCR cục bộ (PaddleOCR/ONNX), dung lượng cộng thêm dễ vượt **150–250 MB**.
- Tổng dấu chân trên đĩa lên tới **200–350 MB**, gấp **40–60 lần** ngân sách `< 5 MB` (Win) / `< 8 MB` (Mac) của `skyfSnap`.

### 3. RAM Idle, GC Spikes & Độ trễ khung hình
- Dù ShareX tối ưu khá tốt so với Electron, kiến trúc .NET + WinForms/GDI+ vẫn giữ mức RAM idle khoảng **25–60 MB**, và dễ vọt lên **120–250+ MB** sau khi chụp nhiều ảnh HiDPI, mở Image Editor, hoặc duyệt Image History (do Managed Heap / Garbage Collector giữ memory chưa trả OS ngay).
- Khởi động Overlay và đặc biệt là mở cửa sổ **Image Editor** rời có độ trễ nhận thấy được (không đạt cảm giác "tức thì 1 frame < 16ms" như GPU-accelerated Direct2D/Metal).

### 4. Trải nghiệm UX phân mảnh & Thẩm mỹ lỗi thời
- **Luồng bị gãy:** Mặc định ShareX chụp xong sẽ đẩy sang cửa sổ Image Editor rời (hoặc nhồi thanh công cụ dày đặc lên overlay). Thiếu sự liền mạch của bộ đôi **Inline Annotation tức thì** + **Floating Quick-Access Toast** (kéo thả trực tiếp vào Slack/Discord/GitHub mà không cần mở Explorer).
- **Beautifier khó tiếp cận:** ShareX có *Image Effects* và *Beautify*, nhưng mặc định tạo ảnh trông thô hoặc đòi hỏi cấu hình tham số dài dòng, kém xa trải nghiệm 1-click "ảnh đẹp sẵn sàng đăng bài" của CleanShot X.
- **Pin to Screen yếu hơn Snipaste:** Thiếu cảm giác tương tác mượt mà (chế độ click-through/ghost, thumbnail hóa bằng double-click, giữ nét trên màn hình Retina/HiDPI).

### 5. Độc quyền Windows lâu năm & Di sản WinForms
- Phần lớn hệ sinh thái ShareX được xây quanh Win32/WinForms/GDI+ suốt hơn 15 năm.
- Những nỗ lực cross-platform mới gần đây dùng .NET/Avalonia vẫn đánh đổi bằng runtime lớn và thiếu độ "bản địa" sâu như dùng trực tiếp **ScreenCaptureKit + Metal + VideoToolbox + Vision** trên macOS.

### 6. Rủi ro bảo mật từ triết lý "Auto-Upload mặc định"
- Một trong những tai nạn phổ biến nhất của người dùng mới ShareX là bấm chụp vùng chứa mật khẩu, API key, thông tin nội bộ rồi tính năng **Upload image to host** vô tình đẩy ảnh lên Imgur công khai và copy URL.
- Trong bối cảnh làm việc hiện đại (Slack, Teams, Discord, Jira, GitHub, Notion đều hỗ trợ dán ảnh trực tiếp `Ctrl+V` / kéo thả file), nhu cầu tải ảnh lên image host công khai đã giảm mạnh, trong khi nhu cầu **bảo vệ dữ liệu nhạy cảm (Smart Redact, Local-first)** tăng vọt.

---

## Phần 3: Ma trận quyết định cho `skyfSnap` (`ss`)

Mọi tính năng đều phải vượt qua "bộ lọc 3 câu hỏi" của `skyfSnap`:
1. *Người dùng có dùng ít nhất vài lần/tuần không?*
2. *Có giữ được bộ cài `< 5–8 MB` và RAM idle `< 8–15 MB` không?*
3. *Có thể hoạt động nhất quán trên cả Windows và macOS không?*

### Tier 1 — Must-Build (Kế thừa tinh hoa & Làm ngon hơn ShareX)

Đây là xương sống của `skyfSnap` — kế thừa các tính năng làm nên tên tuổi ShareX nhưng thiết kế lại gọn, nhanh và mượt hơn:

| # | Tính năng | Kế thừa từ ShareX | Cách `skyfSnap` làm ngon hơn |
| :--- | :--- | :--- | :--- |
| **1.1** | **Instant Region Capture + Smart Window Detect** | Region Capture, Active Window, Fullscreen | Đóng băng màn hình bằng DXGI/WGC & ScreenCaptureKit **< 16ms**, xử lý chuẩn Multi-monitor khác DPI/Retina 2x. |
| **1.2** | **Magnifier & Live Color Picker** | Kính lúp + Screen Color Picker | Tích hợp ngay trên Overlay khi rê chuột: phím `C` copy ngay HEX/RGB/HSL (hoặc chuyển định dạng bằng `Shift`), không cần mở tool rời. |
| **1.3** | **Capture Last Region** | Last Region hotkey | 1 phím tắt chụp lại chính xác khung hình trước đó — cực kỳ giá trị cho dev/QA chụp trước–sau khi sửa UI hoặc làm tài liệu. |
| **1.4** | **Vector Annotation cốt lõi + Auto Step `1-2-3` + Spotlight** | Arrow, Rect, Ellipse, Line, Highlight, Text, Step, Blur/Pixelate, Spotlight | Vẽ **inline 60fps ngay trên overlay**, mọi đối tượng là vector chỉnh/xóa/di chuyển được, Undo/Redo vô hạn, kết xuất đồng nhất 100% Win/Mac qua `VectorRasterizer`. |
| **1.5** | **Hardware Screen Recording 60fps & GIF + Quick Trim** | Screen Recorder, Pause/Resume, GIF | Dùng **Media Foundation (Win)** & **VideoToolbox (Mac)** — **0 MB FFmpeg**, quay System Audio + Mic, Highlight click chuột, cắt đầu/đuôi nhanh ngay sau khi dừng. |
| **1.6** | **Smart Scrolling Capture** | Thuật toán ghép ảnh mới & *Auto-ignore bottom edge* (ShareX v16–17) | Cài đặt thuật toán ghép ảnh (strip-matching + auto phát hiện header/footer tĩnh) thuần Rust trong `adapters`, hỗ trợ cả cuộn tự động và cuộn tay. |
| **1.7** | **After-Capture Preset & Filename Templates** | After-Capture Tasks + `%y-%mo-%d_%pn` | Đơn giản hóa thành preset trực quan (Copy / Save / Pin / Show Toast) + Template tên file linh hoạt, **Local-first (tuyệt đối không auto-upload ẩn)**. |
| **1.8** | **Workflow Hotkeys & External CLI Action Hook** | Custom Hotkey Workflows + External Actions | Cho phép gán nhiều phím tắt tương ứng hành động (Region, Window, Last Region, OCR, Record, Pin) + **1 cơ chế External CLI Hook** (truyền đường dẫn file cho script/tool ngoài như `pngquant`, `curl`, S3 CLI) — đáp ứng 100% power user với **0 KB bloat**. |

---

### Tier 2 — High-Value Additions (Bổ sung những thứ ShareX yếu/thiếu)

Đây là các tính năng tạo khác biệt vượt trội so với ShareX, biến `skyfSnap` thành lựa chọn số 1 trên cả Windows và macOS:

| # | Tính năng | Vấn đề của ShareX | Giá trị mang lại cho `skyfSnap` |
| :--- | :--- | :--- | :--- |
| **2.1** | **Inline Annotation tức thì (Zero-Window-Switch)** | Hay phải chuyển sang cửa sổ Image Editor rời, làm đứt mạch thao tác. | Chọn vùng xong, thanh công cụ nổi gọn ngay cạnh vùng chọn: bấm `A` (mũi tên), `1` (step), `B` (blur), `Enter` copy ngay trong < 3 giây. |
| **2.2** | **Pin to Screen đẳng cấp Snipaste** | ShareX Pin còn sơ sài, ít tùy chọn tương tác. | Ghim từ capture hoặc thẳng từ Clipboard (`Alt+P` / `F3`); cuộn chuột phóng to/thu nhỏ mượt, `Ctrl+Scroll` chỉnh opacity, Double-click thu gọn thành thumbnail, chế độ **Click-through (Ghost mode)** cho designer soi pixel đè lên IDE/Figma. |
| **2.3** | **1-Click Background Beautifier** | ShareX Image Effects phức tạp, cần cấu hình nhiều tham số thủ công. | 1 nút bấm ngay trên Toast/Overlay bọc ảnh chụp với **Gradient nền (5–8 preset đẹp sẵn), Auto-padding cân đối, Bo góc (Rounded Corners), Đổ bóng mềm (Soft Drop Shadow)** và tùy chọn tỷ lệ khung hình (Auto / 16:9 / 4:3) — ảnh sẵn sàng dán lên Slack, PR GitHub, Slide, X/LinkedIn. |
| **2.4** | **Smart Redact (Che thông tin nhạy cảm 1-click)** | ShareX & Snipaste phải tự kéo tay từng vùng blur; Windows Snipping Tool chỉ làm được trong cửa sổ editor chậm. | Tận dụng **chính Offline OCR có sẵn + tập Regex trong `domain`** để tự động nhận diện **Email, SĐT, API Key (`sk-...`, `ghp_...`, `AKIA...`), JWT, IPv4, số thẻ** trả về bounding-box và áp Blur/Pixelate tự động trong 1 click! **Tốn ~0 KB dependency ngoài**. |
| **2.5** | **Floating Drag & Drop Toast (Quick Access Overlay)** | Toast của ShareX chủ yếu để thông báo, kéo thả vào app khác kém mượt. | Ảnh/video chụp xong trượt nhẹ ra góc màn hình trong 4–6 giây: hỗ trợ **Native Drag & Drop** (`Ole DoDragDrop` / `NSDraggingSource`) thả thẳng vào Slack/Discord/Notion/Browser, kèm 5 nút hành động tức thì: *Copy · Pin · Beautify · Annotate · Delete*. |
| **2.6** | **Native Offline Vietnamese OCR + Instant QR Scan** | ShareX chuyển sang AI OCR nặng hoặc phụ thuộc API mạng. | Dùng thẳng `Windows.Media.Ocr` (Win) & Apple `Vision` (Mac) hỗ trợ tiếng Việt có dấu mượt mà (**0 MB model**), tự nhận diện đồng thời QR code (pure Rust) → nếu phát hiện URL/QR hiện nút mở/copy tức thì. |
| **2.7** | **Quick Pixel Ruler & Dimension Inspector** | ShareX tách Ruler thành công cụ rời riêng biệt. | Ngay trên Region Overlay, hiển thị kích thước `W × H`, tọa độ, và khi giữ phím bổ trợ (VD `Alt`) đo nhanh khoảng cách tới cạnh cửa sổ/phần tử gần nhất — cực tiện cho Frontend/UI dev. |
| **2.8** | **Disk-Backed Quick History (Zero Idle RAM)** | ShareX giữ nhiều bitmap/history dễ ăn RAM, cần cả SQLite engine. | Lưu tối đa 50–100 mục gần nhất xuống ổ đĩa + file metadata siêu nhẹ (JSONL/INI). **Chỉ nạp thumbnail khi người dùng mở cửa sổ History**, đóng lại là giải phóng ngay + gọi `trim_working_set()` → **0 MB RAM idle**. |

---

### Tier 3 — Explicitly Drop (Cố tình cắt bỏ để giữ `ss` < 5–8 MB & RAM < 10 MB)

Việc dám **nói KHÔNG** quan trọng ngang với việc chọn tính năng làm. Danh sách dưới đây bị loại bỏ dứt khoát khỏi `skyfSnap`:

| Nhóm tính năng của ShareX | Quyết định | Lý do cắt bỏ (Tác động Size / RAM / UX / Bảo mật) | Phương án thay thế cho Power User |
| :--- | :---: | :--- | :--- |
| **80+ Cloud Uploaders & URL Shorteners** *(Imgur, Dropbox, GDrive, OneDrive, S3, FTP/SFTP, Pastebin, Bitly...)* | **DROP** | Kéo theo HTTP client + TLS + OAuth + SDK nặng **+2–6 MB** binary; chi phí bảo trì API bị vỡ liên tục; nguy cơ cao rò rỉ dữ liệu nội bộ khi bấm nhầm. Đa số người dùng hiện đại dán trực tiếp ảnh vào chat/docs. | Dùng **External CLI Action Hook** (gọi `curl`, `rclone`, `aws s3 cp` hoặc script upload nội bộ). Tốn **0 KB**. |
| **Bundle FFmpeg & Video/Audio Converter, Video Thumbnailer** | **DROP** | Thêm **70–120 MB** dung lượng, phá vỡ hoàn toàn ngân sách `< 5–8 MB`. | Dùng Hardware Media Foundation (Win) & VideoToolbox (Mac) cho quay MP4/GIF + Quick Trim. |
| **Local AI OCR Models (PaddleOCR / Tesseract / ONNX)** | **DROP** | Thêm **30–150 MB** model weights & runtime, ăn hàng trăm MB RAM khi chạy. | Dùng **Native OS Offline OCR** (`Windows.Media.Ocr` / Apple `Vision`) — **0 MB**, hỗ trợ tiếng Việt tốt. |
| **Tiện ích hệ thống không liên quan chụp ảnh** *(DNS Changer, Hash Check, Directory Indexer, Monitor Test, IRC/Tweet)* | **DROP** | Bloat thuần túy, làm rối UI, không liên quan giá trị cốt lõi của ứng dụng chụp màn hình. | Đã có lệnh OS (`certutil`/`shasum`, Settings, trình duyệt). |
| **Webpage Capture (URL → Full-page screenshot)** | **DROP** | Cần nhúng engine trình duyệt / WebView (**+50–150 MB**) hoặc điều khiển headless Chrome phức tạp. | Dùng **Scrolling Capture** của `ss` hoặc DevTools của trình duyệt. |
| **Photo Editor nặng & Hiệu ứng phức tạp** *(Torn edges, Reflection, Skew, Stickers pack, Layer blending kiểu Photoshop)* | **DROP** | Làm phình UI & code rasterizer; 95% người dùng chỉ cần Annotation rõ ràng + Beautifier hiện đại. | Tập trung hoàn hảo vào Vector Annotation + 1-Click Beautifier. |
| **Watch Folders & Auto-Capture định kỳ (Surveillance)** | **DROP** | Cần background file watcher / timer chạy thường trực tốn RAM/pin, rất ít người dùng. | Có thể viết script 3 dòng gọi CLI `ss --capture-region --save ...` kết hợp Task Scheduler/cron. |
| **Image Splitter / Batch Image Combiner** | **DROP (hoặc Post-v1.0)** | Hiếm khi dùng hàng ngày; làm nặng menu Settings/Tools. | Xem xét tách làm lệnh CLI phụ ở Post-v1.0 nếu cộng đồng thực sự yêu cầu. |

---

## Phần 4: Đề xuất kỹ thuật & Ánh xạ vào Clean Architecture + Roadmap

### 4.1. Luồng dữ liệu mở rộng (Tích hợp Smart Redact, Beautifier & CLI Hook)

Kiến trúc Clean Architecture của `skyfSnap` ([ARCHITECTURE.md](ARCHITECTURE.md)) cho phép gắn toàn bộ các đề xuất Tier 1 & Tier 2 mà **không phá vỡ Dependency Rule** và giữ **100% logic cốt lõi ở Pure Rust** (`domain` + `application` + `adapters`):

```mermaid
flowchart LR
    subgraph Infra["Layer 4: Infra (Win / Mac)"]
        Cap["ScreenCapturePort<br/>(DXGI / SCK)"]
        Ocr["OcrPort<br/>(WinRT / Vision)"]
        UI["OverlayUiPort & Toast<br/>(Direct2D / Metal)"]
        Clip["ClipboardPort"]
        Proc["ExternalActionPort<br/>(Spawn CLI)"]
    end

    subgraph App["Layer 2: Application"]
        UC["CaptureRegionUseCase /<br/>SmartRedactUseCase /<br/>BeautifyImageUseCase"]
    end

    subgraph Dom["Layer 1: Domain (0 deps)"]
        Redact["SensitiveDataDetector<br/>(Regex/Rules: Email, Key, JWT)"]
        Canvas["AnnotationCanvas<br/>(Arrow, Step, Blur, Spotlight)"]
        Style["BeautifierConfig<br/>(Gradient, Padding, Radius, Shadow)"]
    end

    subgraph Adapt["Layer 3: Adapters (Pure Rust)"]
        Rast["VectorRasterizer +<br/>BeautifierRenderer"]
        Stitch["ScrollStitcher<br/>(Auto-ignore bottom edge)"]
        Codec["PNG / WebP / GIF Codec"]
        Hist["DiskHistoryRepository<br/>(JSONL Index + Lazy Thumb)"]
    end

    Cap --> UC
    Ocr --> UC
    UC --> Redact
    UC --> Canvas
    UC --> Style
    UC --> Rast
    UC --> Stitch
    UC --> Codec
    UC --> Hist
    UC --> UI
    UC --> Clip
    UC --> Proc
```

---

### 4.2. Ánh xạ chi tiết từng tính năng vào 5 tầng Clean Architecture

| Tính năng (Tier 1 & 2) | `skyfsnap-domain` (Layer 1 · 0 deps) | `skyfsnap-application` (Layer 2 · Use Cases & Ports) | `skyfsnap-adapters` (Layer 3 · Pure Rust) | `skyfsnap-infra-win` (Layer 4 · Windows) | `skyfsnap-infra-mac` (Layer 4 · macOS) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Capture Last Region** | `LastCaptureRegion` value object (tọa độ vật lý + `MonitorId` validation). | Mở rộng `CaptureRegionUseCase::execute_last_region()`, lưu state vào `SessionState` / `ConfigRepositoryPort`. | Lưu/đọc tọa độ gần nhất trong `IniConfigRepository`. | Gọi lại `capture_dxgi` & crop đúng vùng (kiểm tra monitor còn kết nối). | Gọi lại `capture_sck` & crop đúng vùng Retina scale. |
| **Magnifier, Color Picker & Quick Ruler** | `ColorRgba` (format HEX, RGB, HSL), `RulerMeasurement` (khoảng cách tới cạnh cửa sổ). | Logic format màu & copy qua `ClipboardPort` trong `CaptureRegionUseCase`. | Không cần thêm. | Vẽ kính lúp pixel-exact & thước đo bằng **Direct2D** ngay trong `overlay_d2d.rs`. | Vẽ kính lúp & thước đo bằng **CoreGraphics/Metal** trong `overlay_appkit.rs`. |
| **Vector Annotation + Step `1-2-3` + Spotlight** | Thêm biến thể `Shape::Spotlight(Rect)` vào `annotation/shape.rs`; nâng cấp `AnnotationCanvas` (Undo/Redo, hit-test, move/resize). | `AnnotateCanvasUseCase` xử lý phím tắt chọn công cụ, tăng/reset số Step `1-2-3`. | `VectorRasterizer` vẽ sắc nét anti-aliased (Arrow, Step badge, Gaussian/Box Blur, Mosaic Pixelate, Spotlight mask). | Preview real-time 60fps bằng Direct2D trên `overlay_d2d.rs`. | Preview real-time 60fps bằng CoreGraphics/Metal trên `overlay_appkit.rs`. |
| **1-Click Background Beautifier** | `BeautifierPreset`, `GradientSpec`, `Padding`, `CornerRadius`, `ShadowSpec`, `AspectRatio` trong `beautifier.rs`. | `BeautifyImageUseCase` + `ImageBeautifierPort` (có thể kích hoạt từ Overlay hoặc nút trên Toast). | `BeautifierRenderer` thuần Rust (vẽ gradient tuyến tính/lưới, bo góc anti-aliased, separable Gaussian drop shadow siêu nhanh trên `PixelBuffer`). | Nút toggle Beautify trên `toast_window.rs` & preview trên `overlay_d2d.rs`. | Nút toggle Beautify trên `toast_window.rs` & preview trên `overlay_appkit.rs`. |
| **Smart Redact (Auto-Blur PII/Secret)** | `SensitivePattern` & `SensitiveMatcher` (thuần Rust không cần crate regex nặng — matcher tuyến tính cho Email, SĐT, IPv4, JWT `eyJ...`, AWS `AKIA...`, GitHub `ghp_...`, OpenAI `sk-...`, Credit Card Luhn). | Mở rộng `OcrPort` trả về `Vec<OcrWordBox { text, rect }>`. Thêm `SmartRedactUseCase`: chạy OCR → lọc bounding-box nhạy cảm → sinh các `Shape::Blur` chèn vào `AnnotationCanvas` (người dùng vẫn Undo/chỉnh được!). | Dùng lại `VectorRasterizer` để áp Blur/Pixelate lên các hộp tìm thấy. | `ocr_winrt.rs`: lấy `OcrWord.BoundingRect` từ `Windows.Media.Ocr` (API có sẵn tọa độ từng từ!). | `ocr_vision.rs`: gọi `VNRecognizedText::boundingBoxForRange:` từ Apple Vision (API có sẵn tọa độ từng từ!). |
| **Pin to Screen (Đẳng cấp Snipaste)** | `PinnedWindowState` mở rộng: `zoom_factor`, `opacity`, `click_through: bool`, `collapsed_thumb: bool`. | `PinImageUseCase` hỗ trợ pin từ capture mới HOẶC đọc trực tiếp ảnh/text từ `ClipboardPort`. | Rasterize ảnh pin (nếu có annotation). | `pin_window.rs`: `WS_EX_TOPMOST \| WS_EX_LAYERED`, bật/tắt `WS_EX_TRANSPARENT` cho Ghost/Click-through mode, Direct2D zoom mượt. | `pin_window.rs`: `NSPanel` mức `NSFloatingWindowLevel`, `ignoresMouseEvents = true` cho Ghost mode, `alphaValue` cho opacity. |
| **Floating Drag & Drop Toast** | `ToastItem { id, thumb_path, full_path, kind }`, `ToastAction`. | `PreviewToastPort` nhận callback hành động (*Copy, Pin, Beautify, Annotate, OCR, Delete*). | Sinh thumbnail nhỏ gọn lưu đĩa. | `toast_window.rs`: Layered window trượt góc phải dưới + COM `IDataObject` / `DoDragDrop` (`CF_HDROP`). | `toast_window.rs`: Borderless `NSPanel` góc phải dưới + `NSDraggingSource` (`NSPasteboardTypeFileURL`). |
| **Smart Scrolling Capture** | `ScrollConfig { auto_ignore_bottom_px, max_frames, overlap_threshold }`, `ScrollState`. | `ScrollCaptureUseCase`: vòng lặp chụp → cuộn → kiểm tra trùng/dừng → gọi `ImageStitcherPort`. | `stitcher.rs`: phát hiện vùng tĩnh đầu/cuối (so sánh 2 frame liên tiếp để tự loại bỏ sticky header/footer giống ShareX v17), khớp dải pixel bằng SAD/NCC đa độ phân giải. | Gửi `SendInput` (`MOUSEEVENTF_WHEEL`) + chụp vùng mục tiêu qua DXGI/WGC. | Gửi `CGEventCreateScrollWheelEvent` + chụp vùng mục tiêu qua ScreenCaptureKit. |
| **After-Capture Presets & External CLI Hook** | `AfterCapturePipeline` (tập cờ gọn: `copy_image`, `save_file`, `show_toast`, `pin`, `run_cli_hook`), `ExternalActionConfig { command, args_template }`, `FilenameTemplate`. | `ExternalActionPort` (chạy bất đồng bộ không khóa UI, có timeout & sanitize tham số); điều phối cuối `CaptureRegionUseCase`. | `IniConfigRepository` lưu preset & CLI hook; `FsStorageAdapter` render `FilenameTemplate`. | `std::process::Command` với `CREATE_NO_WINDOW` (không chớp cửa sổ đen cmd). | `std::process::Command` spawn ngầm không mở Terminal. |
| **Disk-Backed Quick History** | `HistoryEntry { id, timestamp, path, width, height, kind }`. | `HistoryRepositoryPort` (append, list paged, delete, purge old). | `DiskHistoryRepository`: file log `history.jsonl` + thư mục thumbnails (không kéo SQLite C library để tiết kiệm ~600 KB–1 MB binary). | Mở cửa sổ History native tối giản (Virtual ListView/Direct2D), đóng cửa sổ → gọi `EmptyWorkingSet`. | Mở `NSPanel` + `NSCollectionView` lazy-load thumbnail, đóng cửa sổ → giải phóng `NSImage` cache. |

---

### 4.3. Ngân sách Dung lượng & RAM (Size & Memory Budget)

Ước lượng tác động biên dịch release (`opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`):

| Thành phần | Ước lượng Binary (Win x64) | Ước lượng Binary (Mac Universal) | RAM Idle | RAM Peak (lúc chụp/xử lý) |
| :--- | :---: | :---: | :---: | :---: |
| **Core nền móng (M0: Tray, Hotkey, IPC, Config, CLI)** | ~0.9 MB | ~1.8 MB | ~3–5 MB | ~6 MB |
| **Capture + Overlay + Magnifier + Color + Ruler (M1)** | +0.6 MB | +1.1 MB | +0 MB (hủy surface sau chụp) | +25–50 MB (1 frame 4K) |
| **Vector Rasterizer + Annotation + Step + Spotlight (M2)** | +0.4 MB | +0.7 MB | +0 MB | +10–20 MB |
| **1-Click Beautifier + Smart Redact (Pure Rust)** | **+0.12 MB** | **+0.20 MB** | **+0 MB** | +15–30 MB (tạm thời) |
| **Pin + Native OCR + Pure-Rust QR + Toast + History (M3)** | +0.55 MB | +0.95 MB | +0–1 MB (trừ khi đang ghim ảnh) | +15–25 MB |
| **Hardware Video Recorder 60fps + GIF Codec + Trim (M4)** | +0.65 MB | +1.10 MB | +0 MB | +30–60 MB (trong lúc quay) |
| **Smart Scrolling Stitcher + Native Settings UI (M5)** | +0.45 MB | +0.85 MB | +0 MB | +40–80 MB (ảnh cuộn dài) |
| **TỔNG CỘNG DỰ KIẾN (v1.0)** | **~3.7 MB** *(Mục tiêu < 5 MB)* | **~6.7 MB** *(Mục tiêu < 8 MB)* | **~4–6 MB Win / ~10–13 MB Mac** | **Giải phóng ngay sau khi hoàn tất** |

> **Nhận xét kỹ thuật quan trọng:**  
> 1. **Smart Redact** và **1-Click Beautifier** là hai tính năng tạo hiệu ứng "wow" cực lớn nhưng chỉ tốn tổng cộng **~120 KB** code thuần Rust và **0 MB RAM idle**, vì tận dụng lại hoàn toàn Native OCR (`OcrWord.BoundingRect`) và pipeline `PixelBuffer` sẵn có.  
> 2. **Tránh kéo crate nặng:** Không dùng crate `regex` đầy đủ (nặng ~300–500 KB) cho Smart Redact mà viết bộ scanner tuyến tính ~250 dòng thuần Rust trong `skyfsnap-domain`; không nhúng `rusqlite`/SQLite cho History (tiết kiệm ~700 KB–1 MB) vì Quick History chỉ lưu tối đa vài trăm mục — file `history.jsonl` đọc trong < 1 ms.

---

### 4.4. Ánh xạ vào Lộ trình Milestone (M1–M7 & Post-v1.0)

Để đảm bảo dứt điểm từng Milestone và không bị phình phạm vi trước **v1.0**, các đề xuất được phân bổ cụ thể như sau:

| Milestone | Scope hiện có trong `MASTER_PLAN.md` | Bổ sung từ phân tích ShareX (Nên đưa vào ngay) |
| :--- | :--- | :--- |
| **M1** *(Capture & Smart Region)* | DXGI/WGC & SCK < 16ms; Multi-monitor/HiDPI; Smart Window Detect; Magnifier + Color Picker; Copy/Save PNG/WebP. | • Thêm **Capture Last Region** (hotkey riêng).<br>• Tích hợp **Live Color Picker** phím tắt `C` (HEX/RGB) & **Quick Dimension/Ruler** ngay trên Overlay.<br>• Nền tảng `FilenameTemplate` (ngày giờ + tên app). |
| **M2** *(Inline Vector Annotation)* | Arrow, Rect, Ellipse, Line, Highlighter, Text, Auto Step `1-2-3`, Blur/Pixelate; Undo/Redo vô hạn; 60fps. | • Thêm công cụ **Spotlight** (làm tối nền ngoài vùng nhấn mạnh — chỉ ~50 dòng code rasterizer).<br>• Hỗ trợ phím tắt 1 ký tự siêu tốc (`A`, `R`, `E`, `T`, `1`, `B`, `S`) ngay trên Overlay. |
| **M3** *(Vũ khí tiện ích)* | Pin to Screen; Offline OCR tiếng Việt; QR scan; Floating Toast kéo thả; Quick History (disk-backed). | • Nâng chuẩn **Pin to Screen** đạt đẳng cấp Snipaste (Pin từ Clipboard, Ghost/Click-through mode, Double-click thu gọn).<br>• Thêm **Smart Redact (1-click auto-blur PII/Secret)** ngay khi đã có `OcrPort` trả về word bounding-box.<br>• Thêm **1-Click Background Beautifier** (Gradient + Padding + Rounded Corners + Soft Shadow) kích hoạt trực tiếp từ Toast/Overlay. |
| **M4** *(Quay Video 60fps & GIF)* | Media Foundation & VideoToolbox (0 MB FFmpeg); System Audio + Mic; Highlight click; Quick Trim + MP4/GIF. | • Học ShareX v16–17: thêm nút **Pause/Resume** khi đang quay & tùy chọn âm báo nhẹ khi Start/Pause/Stop.<br>• Đẩy clip quay xong ra đúng **Floating Drag & Drop Toast** để kéo thẳng vào Slack/Discord/PR. |
| **M5** *(Scrolling Capture & Settings)* | Chụp cuộn trang dài tự ghép ảnh; cửa sổ Settings native; phím tắt/template/startup. | • Áp dụng kỹ thuật **Auto-ignore static header/footer** học từ ShareX v16–17 vào `stitcher.rs`.<br>• Thêm mục cấu hình **After-Capture Presets** gọn nhẹ & **External CLI Action Hook** (1 ô nhập lệnh tùy chọn cho power user muốn tự nén/upload). |
| **M6** *(Hardening & Profiling)* | Win < 5 MB, Mac < 8 MB; RAM idle < 8 MB Win / < 15 MB Mac; 0 leak qua 100 lần chụp. | • Kiểm chứng benchmark riêng cho **Beautifier** (< 40ms trên ảnh 4K), **Smart Redact** (< 150ms gồm OCR), và đảm bảo `EmptyWorkingSet` / giải phóng buffer sau mỗi tác vụ. |
| **M7** *(Packaging & v1.0)* | Portable + Installer (Win); Universal `.app` + Notarization `.dmg` (Mac); GitHub Release v1.0. | • Giữ nguyên, kèm bảng so sánh kích thước/RAM/tốc độ thực tế với ShareX & Snipping Tool trong Release Notes v1.0. |
| **Post-v1.0** *(v1.1 / v1.2)* | *(Mở rộng có chọn lọc sau khi v1.0 ổn định)* | • **Cut-out Tool** (cắt bỏ dải ngang/dọc thừa ở giữa ảnh dài — tính năng rất hay của ShareX Editor cho viết docs).<br>• **Hide Desktop Icons toggle** khi chụp màn hình (học CleanShot X).<br>• **Keystroke Visualizer** (hiện phím bấm khi quay video hướng dẫn).<br>• **Custom Beautifier Wallpaper** & Preset cá nhân hóa.<br>• **CLI Subcommands** mở rộng (`ss capture`, `ss ocr`, `ss beautify <file>`) cho tự động hóa. |

---

## Kết luận ngắn gọn

`skyfSnap` (`ss`) không cần — và **tuyệt đối không nên** — cố trở thành "ShareX viết lại bằng Rust" với 80 uploader và 20 tool rời. Chiến lược đúng đắn nhất là:
1. **Giữ lại 15% tính năng đắt giá nhất của ShareX** (Region/Last Region, Vector Annotation + Step `1-2-3` + Spotlight, Smart Scrolling auto-ignore edge, Pause/Resume recording, Filename Templates, External CLI Hook).
2. **Đánh thẳng vào những nơi ShareX yếu/thiếu** bằng bộ tứ vũ khí hiện đại: **Inline 60fps + Snipaste-grade Pin + 1-Click Beautifier + Smart Redact (từ Native Offline OCR)** kết hợp **Floating Drag & Drop Toast**.
3. **Cắt bỏ không thương tiếc** mọi nguồn bloat (.NET/FFmpeg/80+ Uploaders/AI OCR nặng/System tools) để duy trì lợi thế cạnh tranh tuyệt đối: **siêu nhỏ (< 5–8 MB), siêu nhẹ (< 8–15 MB RAM idle), siêu nhanh (< 16 ms), và nhất quán 100% trên cả Windows & macOS**.
