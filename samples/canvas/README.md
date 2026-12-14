# Canvas MIDlet mẫu

`CanvasDemo.java` là mẫu MIDP 2.0 viết riêng cho FerruME. Mẫu vẽ hình chữ nhật,
đường thẳng, hình tròn, chữ bitmap, ảnh mutable và PNG có alpha từ JAR.
Không dùng Game API hoặc Form/List/TextBox/Alert.

## Build và chạy

Từ thư mục gốc repo, với JDK có `javac`:

```sh
cargo run -p ferrume-midp --example build_canvas_sample
cargo run -p ferrume-cli -- run target/canvas-sample/CanvasDemo.jar --window
```

Builder đưa classfile API do FerruME sinh bằng Rust vào classpath của `javac`.
JAR đầu ra chỉ chứa hai class ứng dụng, manifest và `badge.png` tạo bằng Rust.
Không đóng gói class hệ thống hoặc binary JAR vào Git. `javac --release 8` tạo
bytecode cho interpreter hiện tại; đây không phải pipeline preverify CLDC.
Mẫu dùng `StringBuffer` thuộc CLDC 1.1, không dùng `StringBuilder` của Java SE.

Chế độ headless chạy lifecycle, một lượt repaint và `callSerially`, rồi thoát:

```sh
cargo run -p ferrume-cli -- run target/canvas-sample/CanvasDemo.jar
```

Log mong đợi:

```text
CANVAS started
CANVAS painted
```

## Điều khiển

- Mặc định cửa sổ hiển thị bàn phím ảo bên dưới Canvas. Nhấn bằng chuột hoặc chạm để gửi phím.
- Thêm `--resizable` sau `--window` để ẩn bàn phím ảo và cho phép đổi kích thước cửa sổ.
- Nhấn `F12` để lưu Canvas ở kích thước gốc vào `ferrume-<timestamp>.png` trong thư mục hiện tại.
- Mũi tên hoặc `2/4/6/8`: di chuyển điểm vàng.
- Enter/Space tương ứng FIRE; `0`–`9`, `*`, `#` giữ keycode MIDP.
- F1/F2, Backspace, Escape gửi keycode thiết bị `-6` đến `-9`.
- Nhấn/kéo/thả chuột trái hoặc chạm: gửi ba loại sự kiện pointer.
- `*`: repaint đúng ô `(16, 288, 48, 16)`, đổi xanh thành hồng.

Canvas giữ kích thước logic 240×320. Resize cửa sổ giữ tỷ lệ với viền đen;
tọa độ chuột/chạm được đổi về pixel Canvas. Renderer dùng nearest sampling.
Các callback Java chạy trên cùng event thread với VM.

## Kiểm chứng

```sh
cargo test -p ferrume-midp --test canvas_acceptance -- --nocapture
cargo test -p ferrume-ui -- --ignored --nocapture
cargo run -p ferrume-cli -- run target/canvas-sample/CanvasDemo.jar --window --frames 3
```

Test đầu biên dịch và nạp JAR thật, kiểm tra pixel của hình/chữ/ảnh, key press,
repeat/release, pointer FIFO, repaint đồng bộ và mọi pixel ngoài clip. Test GPU
đọc lại texture sau draw để kiểm tra màu và chiều ảnh; test này cần GPU adapter
nên không chạy mặc định trong CI. Lệnh cuối cần display server và tự đóng sau
ba frame trình bày thành công.

Phông bitmap có metric cố định; ký tự thiếu dùng glyph thay thế. Image hỗ trợ
PNG và ARGB, chưa hỗ trợ các định dạng tùy chọn khác. Font, framebuffer và
surface GPU tách biệt; API công khai của rasterizer không chứa type GPU.
