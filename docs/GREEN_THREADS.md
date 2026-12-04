# Green thread và đồng hồ ảo — issue #9

Mỗi `Vm` giữ scheduler, heap, monitor và đồng hồ riêng. Thread Java là dữ liệu
gồm đối tượng `Thread`, frame và trạng thái; scheduler không tạo OS thread.
Lớp host có thể đặt một VM trên một OS thread của instance.

## Chạy Java

`Thread.start()` chỉ đưa thread vào hàng runnable. `Thread.run()` hoặc
`Runnable.run()` chạy khi host gọi scheduler. Không gọi đệ quy scheduler từ native.

- `run_scheduler_slice(max_turns)` chạy tối đa số lượt đã cho rồi trả quyền
  điều khiển cho host. Mỗi lượt giới hạn 1024 bytecode; chỉ chuyển thread giữa
  các instruction đã hoàn tất. Native đồng bộ và callback của native là thao
  tác nguyên tử đối với scheduler.
- `run_scheduler()` chạy đến khi không còn thread runnable. Dùng cho test hoặc
  chương trình hữu hạn; event loop dùng bản có giới hạn.
- Yield, sleep, wait và tranh chấp monitor lưu frame để tiếp tục ở lượt sau.
  Scheduler chọn thread runnable theo vòng tròn với ID ổn định.
- `thread_status`, `active_thread_count` và `next_wake_deadline` cho phép host
  xem trạng thái. Exception không được bắt kết thúc worker, nhả monitor và trả
  lỗi về host; host có thể gọi scheduler tiếp để chạy các worker còn lại.

`invoke_static`, `invoke_virtual` và `run_code` là API gọi đồng bộ cho host,
chẳng hạn khởi tạo đối tượng trước khi start. Chúng không phải API lập lịch
game. Gọi trực tiếp thao tác chặn `Thread.sleep` hoặc `Object.wait` ngoài
scheduler bị từ chối; thao tác đó không ngủ OS thread và không tự tăng giờ.

## Monitor

Monitor ghi owner theo ID thread và độ sâu tái nhập. `monitorenter`/`monitorexit`,
synchronized method của instance và static method dùng cùng quy tắc sở hữu.
Monitor của đối tượng `Class` khớp monitor của static synchronized method.

`wait` yêu cầu thread hiện tại sở hữu khóa, nhả toàn bộ độ sâu của khóa đó,
và giữ nguyên các khóa khác. Sau notify hoặc timeout, thread phải lấy lại đủ
độ sâu trước khi chạy instruction kế tiếp. `notify` đánh thức một waiter;
`notifyAll` đánh thức toàn bộ waiter của đúng monitor. Notifier tiếp tục giữ
khóa cho đến khi thoát vùng synchronized. `Thread.sleep` giữ các monitor đang có.

GC giữ root của frame đã lưu, thread đang hoạt động, đối số native và monitor
của thread đang chờ. Bản ghi thread đã kết thúc không giữ đối tượng sống mãi.

## Hợp đồng với Manager

Giờ game bắt đầu từ `0` millisecond. `System.currentTimeMillis()` và các API
đọc nó, gồm constructor mặc định của `Date`, dùng giờ của VM. Scheduler không
tự nhảy đến deadline và không đọc thời gian thực để đánh thức thread.

Manager cấp thời gian hoạt động cho từng instance bằng
`advance_virtual_time(elapsed_active_ms)`, rồi chạy một slice hữu hạn:

```rust,ignore
vm.advance_virtual_time(elapsed_active_ms);
vm.run_scheduler_slice(8)?;

vm.pause();
assert_eq!(vm.advance_virtual_time(elapsed_paused_ms), 0);
assert_eq!(vm.run_scheduler_slice(8)?, 0);

vm.resume();
// Bắt đầu mốc đo host mới tại resume; không cộng thời gian đã pause.
vm.advance_virtual_time(elapsed_since_resume_ms);
vm.run_scheduler_slice(8)?;
```

`pause()` giữ cả giờ game lẫn frame Java. Deadline của sleep/wait không đổi
khi pause/resume, nên thread chỉ đợi phần thời gian hoạt động còn lại. Host
phải bỏ khoảng thời gian pause khỏi delta đầu tiên sau resume. Chẳng hạn sleep
25 ms, đã chạy 10 ms rồi pause, thì sau resume còn 15 ms.

`sleep(0)` nhường một lượt mà không tăng giờ. `wait(0, 0)` đợi notify vô hạn;
timeout có nanos được làm tròn lên millisecond tiếp theo. Cộng thời gian và
deadline dùng phép cộng bão hòa để tránh tràn số.

Trong nhánh hiện tại, `ferrume-ui` vẫn là khung; API VM trên là điểm nối cho
Manager. Issue #9 không xây UI Manager hoặc thay đổi lifecycle MIDlet.

## Kiểm tra

`tests/green_thread.rs` kiểm tra chuyển lượt, Runnable, monitor tái nhập,
instance/static synchronized, notify/notifyAll và exception unwind.
`tests/virtual_time.rs` kiểm tra Java sleep/wait thật, thứ tự deadline, pause
trước/trong khi chạy, cách ly instance, GC khi giữ frame hoặc đối số native,
callback Java qua native và trả quyền cho host ở điểm an toàn. Callback được
kiểm tra cả giá trị trả về trên operand stack lẫn exception về caller Java.
Fixture hex chạy được mà không cần `javac`; source của fixture monitor và
clock nằm trong `tests/fixtures` để review và biên dịch lại.
