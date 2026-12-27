# LumaView

LumaView là trình xem ảnh desktop nhẹ, nhanh và đa nền tảng.

![LumaView preview](assets/preview.png)

### Image information

The window title always shows the current image's basic information:

`LumaView | filename | dimensions | format | file size | position`

Press `I` to toggle a detailed information panel directly inside the image view. Press `I` again to hide it.

Mục tiêu là cung cấp trải nghiệm xem ảnh đơn giản, phản hồi nhanh và giao diện native, không phụ thuộc game engine.

Hỗ trợ:
- Windows, macOS, Linux
- JPEG, PNG, BMP, GIF, WebP, TGA, TIFF, SVG/SVGZ, AVIF, HEIC/HEIF
- Điều hướng ảnh trong cùng thư mục
- Gallery bằng phím `` ` `` với thumbnail chỉ tải trong vùng hiển thị
- Zoom bằng phím hoặc chuột
- `Z` / `Ctrl/Cmd+0`: chuyển nhanh giữa kích thước thật 1:1 (100%) và vừa cửa sổ (Fit)
- `G`: bật/tắt nền caro (checkerboard) để kiểm tra vùng trong suốt của ảnh PNG/WebP/SVG (tự lưu vào cấu hình)
- `Ctrl/Cmd+T`: ghim cửa sổ luôn nổi trên cùng (Always on Top)
- `F5` / `Ctrl/Cmd+R`: tải lại ảnh hiện tại từ ổ đĩa và làm mới danh sách ảnh trong thư mục
- `O`: mở vị trí file ảnh trong trình quản lý tệp (Finder / Explorer / File Manager)
- Ảnh nhỏ hơn cửa sổ hiển thị đúng kích thước thật (1 pixel ảnh = 1 pixel màn hình), không tự phóng to
- `I`: hiển thị/ẩn thông tin ảnh trên tiêu đề cửa sổ
- `R` / `L`: xoay ảnh 90° theo chiều kim đồng hồ / ngược chiều kim đồng hồ
- `H` / `V`: lật ảnh ngang / dọc tức thì
- `S`: lưu bản đã xoay/lật thành ảnh PNG mới trong cùng thư mục
- `E`: xuất bản sao đã xoá metadata (GPS, thiết bị, thời gian chụp) mà không re-encode, giữ nguyên chất lượng ảnh
- `Delete` / `Backspace`: xoá ảnh hiện tại an toàn (chuyển vào thùng rác của hệ điều hành: Trash trên macOS, Recycle Bin trên Windows, thùng rác freedesktop trên Linux; không re-encode)
- `Ctrl/Cmd+Z`: hoàn tác thao tác xoá gần nhất, khôi phục file và vị trí cũ
- Thanh công cụ nổi ở dưới màn hình: bấm chuột để chuyển ảnh trước/sau, zoom, fit, xoay, crop, arrow (khi bật sẽ có sub-toolbar phía trên để chọn Arrow / Rect), color picker, thông tin, gallery, xoá an toàn; nút đang bật được tô xanh
- Kéo chuột để di chuyển ảnh khi đã zoom
- `Ctrl/Cmd+C`: sao chép ảnh vào clipboard
- `Ctrl/Cmd+V`: dán ảnh từ clipboard thành ảnh mới
- Quick Color Picker: nhấn `P`, đưa con trỏ lên ảnh để xem HEX/RGB; click chuột trái để sao chép mã HEX (hoặc `Ctrl/Cmd+Shift+C`)
- Instant Crop: nhấn `C`, kéo chọn vùng hoặc kéo cạnh/góc để chỉnh khung tự do, kéo bên trong để di chuyển; `1` = 1:1, `2` = 4:3, `3` = 16:9, `F` = tự do; `Enter` lưu bản PNG mới, thêm vào danh sách và mở ngay, `Esc` hủy (không ghi đè ảnh gốc)
- Arrow / Rect Drawing: nhấn `A`, kéo chuột trên ảnh để vẽ mũi tên hoặc hình chữ nhật (chọn công cụ ở sub-toolbar phía trên thanh công cụ); kéo đầu/thân mũi tên hoặc cạnh/góc/thân hình chữ nhật để chỉnh; `Delete` / `Backspace` xóa hình đang chọn, `Ctrl/Cmd+Z` hoàn tác hình gần nhất; `Enter` lưu bản PNG mới đã vẽ, thêm vào danh sách và mở ngay, `Esc` hủy (không ghi đè ảnh gốc)
- Fullscreen
- Tự xoay ảnh đúng chiều theo thẻ EXIF Orientation (ảnh chụp từ điện thoại)
- Tự nhớ thư mục ảnh cuối cùng, mức zoom và tùy chọn hiển thị thông tin
- Tự kiểm tra bản cập nhật từ GitHub Releases khi khởi động; khi có bản mới sẽ hiện nút cập nhật ở góc trên bên phải, bấm vào để tải và cài bản mới
- Ảnh hỏng hoặc không thể đọc được hiển thị lỗi trên tiêu đề thay vì làm ứng dụng crash

Phím tắt:
- `` ` ``: mở/đóng gallery
- `Enter`: mở ảnh đang chọn trong gallery
- `←` / `↑` / `PageUp`: ảnh trước
- `→` / `↓` / `PageDown`: ảnh sau
- `Home` / `End`: ảnh đầu/cuối
- `Space`: bật/tắt fullscreen
- `Escape`: đóng gallery, thoát fullscreen hoặc thoát ứng dụng
- `+` / `-`: zoom
- `0`: reset zoom
- `Z` / `Ctrl/Cmd+0`: chuyển đổi nhanh giữa kích thước thật 1:1 (100%) và Fit
- `G`: bật/tắt nền caro trong suốt (checkerboard)
- `Ctrl/Cmd+T`: bật/tắt ghim cửa sổ luôn trên cùng (Always on Top)
- `F5` / `Ctrl/Cmd+R`: tải lại ảnh hiện tại và làm mới thư mục
- `O`: mở file trong trình quản lý tệp (Finder / Explorer / xdg-open)
- `R` / `L`: xoay ảnh
- `H` / `V`: lật ảnh ngang / dọc
- `S`: lưu ảnh đã xoay/lật
- `E`: lưu bản sao sạch metadata (JPEG/PNG)
- Kéo chuột: pan ảnh khi zoom
- `Ctrl/Cmd+C` / `Ctrl/Cmd+V`: sao chép / dán ảnh
- `P`: bật/tắt Quick Color Picker
- `Delete` / `Backspace`: xoá ảnh hiện tại vào thùng rác hệ thống; `Ctrl/Cmd+Z`: hoàn tác
- `C`: bật/tắt Instant Crop; mặc định resize khung tự do, kéo cạnh/góc để resize, kéo bên trong để di chuyển; `1` / `2` / `3` / `F`: chọn tỷ lệ crop (nhấn khi chưa crop cũng tự bật crop); `Enter`: lưu crop thành file mới; `Esc`: hủy crop; toast hiển thị hướng dẫn khi bắt đầu crop
- `A`: bật/tắt chế độ vẽ (Arrow / Rect); dùng sub-toolbar phía trên thanh công cụ để đổi giữa mũi tên và hình chữ nhật; kéo chuột để vẽ, kéo đầu/thân mũi tên hoặc cạnh/góc/thân hình chữ nhật để chỉnh; `Delete` / `Backspace`: xóa hình đang chọn; `Ctrl/Cmd+Z`: hoàn tác hình gần nhất; `Enter`: lưu ảnh đã vẽ thành file PNG mới; `Esc`: hủy
- Khi picker bật, click chuột trái hoặc `Ctrl/Cmd+Shift+C`: sao chép màu đang trỏ dưới dạng HEX
- `U`: kiểm tra lại bản cập nhật ngay; nếu đã phát hiện bản mới thì tải và cài, nếu chưa có thì kiểm tra lại GitHub (có bản mới sẽ hiện thông báo, nhấn `U` lần nữa để cài)
- `B` / nút "Show" trên thanh công cụ: bật/tắt slideshow, tự chuyển ảnh mỗi 3 giây với hiệu ứng fade in/out mượt; slideshow tự tắt khi người dùng tác động (zoom, xoay, pan, v.v.)

Công nghệ chính:
- Rust
- winit
- softbuffer
- image
- kamadak-exif
- resvg
- heifer
