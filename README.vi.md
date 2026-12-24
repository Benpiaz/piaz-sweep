<div align="center">

<img src="crates/app/icons/128x128@2x.png" width="96" alt="Biểu tượng Piaz Sweep">

# Piaz Sweep

**Xem thứ gì đang làm đầy ổ đĩa, rồi dọn một cách an toàn.**<br>
App dọn ổ đĩa nhanh, mã nguồn mở, cho Windows và macOS.

[**Tải về**](#tải-về) · [Tính năng](#tính-năng) · [Có an toàn không?](#có-an-toàn-không) · [Dòng lệnh](#dòng-lệnh) · [Đóng góp](CONTRIBUTING.md) · [English](README.md)

</div>

<p align="center"><img src="docs/screenshots/suggest-vi-light.png" width="860" alt="Tab Gợi ý dọn: 62,3 GB xóa được an toàn, chia thành 5 nhóm"></p>

Ổ đĩa đầy mà không biết vì sao. Piaz Sweep đọc cả ổ, chỉ ra dung lượng đã đi đâu và thứ gì có thể bỏ:
cache, thư mục build, bộ cài cũ, những thứ cả năm không ai đụng tới. Bạn tick chọn, bạn xác nhận, lúc đó
app mới xóa.

## Tính năng

- **Gợi ý dọn, xếp theo độ an toàn.** File tạm, cache của app và trình duyệt, `node_modules`, thư mục build
  của Rust và Xcode, cache npm, pip, Cargo, Gradle, mô hình AI đã tải, bộ cài cũ, bản sao lưu iPhone. Mỗi
  nhóm nói rõ nó là gì và xóa thì sao.
- **Bản đồ dung lượng.** Cả ổ đĩa hiện thành các ô lồng nhau, tô màu theo thư mục hoặc theo tuổi. Bấm đúp để
  đi vào trong.
- **Lâu không dùng.** Thư mục lớn không có gì thay đổi suốt một tháng, một năm, hoặc lâu tùy bạn chọn.
- **Tất cả thư mục, File lớn nhất, Ứng dụng.** Xem hết mọi thứ, tìm ra file 40 GB nằm lạc đâu đó, hoặc xem
  một app thật sự chiếm bao nhiêu ở mọi nơi nó để dữ liệu.
- **Con số tin được.** Dung lượng là phần bạn lấy lại nếu xóa mục đó. Hardlink chỉ tính một lần, liên kết
  không bao giờ bị đi theo.
- **Vào Thùng rác trước.** Chọn chuyển vào Thùng rác hoặc xóa vĩnh viễn.
- **Riêng tư.** Không tài khoản, không theo dõi. App chỉ dùng internet để lấy phiên bản mới từ GitHub.
- **Tự cập nhật.** Phiên bản mới được tải ngầm, kiểm tra chữ ký rồi cài khi bạn đóng app. Tắt được trong **Cài đặt**.

<p align="center"><img src="docs/screenshots/map-vi-light.png" width="860" alt="Bản đồ dung lượng: ô càng to càng chiếm nhiều chỗ"></p>

<sub>Ảnh chụp dùng dữ liệu của một máy tính không có thật.</sub>

## Tải về

| Hệ điều hành | File |
|---|---|
| **Windows 10/11** (64-bit) | [**PiazSweep-windows-x64-setup.exe**](https://github.com/Benpiaz/piaz-sweep/releases/latest/download/PiazSweep-windows-x64-setup.exe) |
| | [PiazSweep-windows-x64-portable.zip](https://github.com/Benpiaz/piaz-sweep/releases/latest/download/PiazSweep-windows-x64-portable.zip): không cần cài, có kèm dòng lệnh |
| **macOS 11+**, Apple Silicon | [**PiazSweep-macos-arm64.dmg**](https://github.com/Benpiaz/piaz-sweep/releases/latest/download/PiazSweep-macos-arm64.dmg) |
| **macOS 11+**, Intel | [**PiazSweep-macos-x64.dmg**](https://github.com/Benpiaz/piaz-sweep/releases/latest/download/PiazSweep-macos-x64.dmg) |

**Lần mở đầu tiên.**

- **Windows**: bộ cài chưa được ký bằng chứng chỉ trả phí nên Windows sẽ hỏi một lần. Bấm **More info → Run anyway**.
- **macOS**: app đã được ký và được Apple xác nhận, mở như app bình thường. Muốn app thấy hết mọi thư mục thì cấp
  quyền ở **System Settings → Privacy & Security → Full Disk Access**.

App chọn tiếng Việt khi máy có tiếng Việt trong danh sách ngôn ngữ. Đổi bằng tay ở **Cài đặt**, góc dưới bên trái.

## Có an toàn không?

- **Không có gì bị xóa nếu bạn chưa bấm.** App không tự dọn. Bạn thấy đủ danh sách rồi mới xác nhận.
- **File hệ thống bị khóa.** Windows, thư mục hệ thống của macOS, gốc ổ đĩa, thư mục người dùng và các thư mục
  chính trong đó, khóa SSH và thông tin đăng nhập đám mây đều không chọn được. Lõi app kiểm tra lại từng đường
  dẫn ngay trước khi xóa. Quy tắc nằm trong [`guard.rs`](crates/core/src/guard.rs), có test đi kèm.
- **Không đi theo liên kết.** Xóa một thư mục có chứa junction hoặc symlink thì chỉ gỡ liên kết, không đụng nơi
  nó trỏ tới.
- **"An toàn" nghĩa là tự tạo lại được.** Còn lại đều có nhãn **Cân nhắc** kèm lý do.

App vẫn có thể xóa thứ bạn cần nếu bạn chọn và xác nhận nó. Phần mềm không kèm bảo hành; hãy sao lưu những gì
quan trọng.

## Dòng lệnh

```sh
piaz-sweep scan                     # ổ hệ thống
piaz-sweep scan ~/Projects --top 5  # một thư mục, rút gọn
piaz-sweep scan D:\ --json          # để dùng trong script
```

Dòng lệnh chỉ đọc, không bao giờ xóa. Có sẵn trong bản portable cho Windows và file `piaz-sweep-cli` cho macOS.

## Đóng góp

Báo lỗi, góp ý, dịch thuật và pull request đều được chào đón, bằng tiếng Việt hoặc tiếng Anh. Xem
[CONTRIBUTING.md](CONTRIBUTING.md).

## Tác giả

**Ben Piaz**, chia sẻ về AI, Claude Code và làm sản phẩm bằng AI:
[YouTube @benpiaz](https://www.youtube.com/@benpiaz) · [X @benpiazai](https://x.com/benpiazai).

## Giấy phép

[MIT](LICENSE): dùng, sửa, chia sẻ, đưa vào sản phẩm của bạn đều được; chỉ cần kèm theo dòng bản quyền và nội dung giấy phép.
