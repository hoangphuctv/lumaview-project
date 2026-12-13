# XemAnh2

XemAnh2 là trình xem ảnh desktop nhẹ, nhanh và đa nền tảng.

Mục tiêu là cung cấp trải nghiệm xem ảnh đơn giản, phản hồi nhanh và giao diện native, không phụ thuộc game engine.

Hỗ trợ:
- Windows, macOS, Linux
- JPEG, PNG, BMP, GIF, WebP, TGA
- Điều hướng ảnh trong cùng thư mục
- Gallery bằng phím `` ` `` với thumbnail chỉ tải trong vùng hiển thị
- Zoom bằng phím hoặc chuột
- `I`: hiển thị/ẩn thông tin ảnh trên tiêu đề cửa sổ
- Fullscreen
- Tự nhớ thư mục ảnh cuối cùng, mức zoom và tùy chọn hiển thị thông tin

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

Công nghệ chính:
- Rust
- winit
- softbuffer
- image
- kamadak-exif
