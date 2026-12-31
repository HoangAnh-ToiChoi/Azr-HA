//! Short explanations for settings rows, shown from their question-mark buttons.

use azr_core::i18n::Lang;

struct Help {
    label: &'static str,
    en: &'static str,
    vi: &'static str,
}

/// Layout and color tokens for the in-context help popover.
pub struct PopoverLayout {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub background: [u8; 3],
}

pub fn popover_layout(
    anchor: (f32, f32),
    dpi: f32,
    bounds: (f32, f32),
    line_count: usize,
    dark: bool,
) -> PopoverLayout {
    const WIDTH: f32 = 300.0;
    const EDGE: f32 = 12.0;
    let (w, h) = (WIDTH * dpi, (58.0 + line_count as f32 * 18.0 + 18.0) * dpi);
    PopoverLayout {
        x: (anchor.0 + EDGE * dpi).clamp(EDGE * dpi, (bounds.0 - w - EDGE * dpi).max(EDGE * dpi)),
        y: (anchor.1 + EDGE * dpi).clamp(EDGE * dpi, (bounds.1 - h - EDGE * dpi).max(EDGE * dpi)),
        w,
        h,
        background: if dark { [31, 33, 40] } else { [250, 250, 252] },
    }
}

const HELP: &[Help] = &[
    Help { label: "Icon color scheme", en: "Chooses whether app icons use light or dark artwork, or follow the system.", vi: "Chọn biểu tượng ứng dụng sáng, tối hoặc theo giao diện hệ thống." },
    Help { label: "Language", en: "Changes the language used across Azr.", vi: "Đổi ngôn ngữ hiển thị trong Azr." },
    Help { label: "Launch at Windows login", en: "Starts Azr automatically when you sign in to Windows.", vi: "Tự mở Azr khi bạn đăng nhập Windows." },
    Help { label: "Hide the Windows taskbar", en: "Hides the Windows taskbar while Azr is running.", vi: "Ẩn thanh tác vụ Windows khi Azr đang chạy." },
    Help { label: "Quick shutdown and restart", en: "Shows shutdown and restart actions in Azr's controls.", vi: "Hiện nút tắt máy và khởi động lại trong bảng điều khiển Azr." },
    Help { label: "Desktop icons", en: "Controls whether Windows desktop icons remain visible.", vi: "Chọn có hiển thị biểu tượng trên màn hình desktop hay không." },
    Help { label: "Hide desktop icons while Azr runs", en: "Temporarily hides desktop icons while Azr is running.", vi: "Tạm ẩn biểu tượng desktop trong lúc Azr chạy." },
    Help { label: "Azr main display", en: "Selects the monitor used as Azr's primary display.", vi: "Chọn màn hình chính mà Azr dùng để bố trí giao diện." },
    Help { label: "Theme", en: "Chooses a light, dark, or system-matched appearance.", vi: "Chọn giao diện sáng, tối hoặc theo Windows." },
    Help { label: "Transparency", en: "Sets how much of the desktop shows through glass surfaces.", vi: "Điều chỉnh mức nhìn xuyên qua các bề mặt kính." },
    Help { label: "Color", en: "Chooses the accent color used for selected controls and highlights.", vi: "Chọn màu nhấn cho nút đang chọn và vùng được làm nổi bật." },
    Help { label: "Tint color", en: "Changes the color tint applied to Azr's glass surfaces.", vi: "Đổi màu phủ trên các bề mặt kính của Azr." },
    Help { label: "Control Center background", en: "Chooses the material behind Control Center controls.", vi: "Chọn chất liệu nền phía sau các nút trong Control Center." },
    Help { label: "Enable Dock", en: "Shows or hides the Dock and its app shortcuts.", vi: "Bật hoặc ẩn Dock cùng các lối tắt ứng dụng." },
    Help { label: "When to show Dock", en: "Chooses when the Dock appears, such as always or when you point at its edge.", vi: "Chọn lúc Dock xuất hiện, chẳng hạn luôn hiện hoặc khi rê chuột tới mép màn hình." },
    Help { label: "Dock hide delay (Smart mode)", en: "Sets how long the Dock waits before hiding in Smart mode.", vi: "Đặt thời gian Dock chờ trước khi tự ẩn ở chế độ Thông minh." },
    Help { label: "Minimize effect", en: "Chooses the animation used when a window is minimized to the Dock.", vi: "Chọn hiệu ứng khi thu nhỏ cửa sổ xuống Dock." },
    Help { label: "For Dock, Win+A, Win+V and widgets", en: "Pick one and all of them change. Own settings lets you mix the background yourself.", vi: "Chọn một kiểu là tất cả đổi theo. Muốn tự pha nền thì chọn Tự chỉnh." },
    Help { label: "Mac pointer", en: "Shows the Mac pointer everywhere, in games too. If a game misbehaves, turn this off; it works at once.", vi: "Dùng con trỏ kiểu Mac ở mọi nơi, cả trong game. Game nào bị vướng thì tắt đi, có tác dụng ngay." },
    Help { label: "Pointer size", en: "Makes the Mac pointer bigger or smaller. 100% is the size Windows uses.", vi: "Kéo để con trỏ Mac to hoặc nhỏ hơn. 100% là bằng cỡ Windows đang dùng." },
    Help { label: "Zalo messages at the top right", en: "Zalo draws its own message window at the bottom right of the screen. Azr moves it under the menu bar, where Windows notifications come in.", vi: "Zalo tự vẽ cửa sổ báo tin nhắn ở góc phải dưới. Azr dời nó lên dưới thanh menu, cùng chỗ với thông báo của Windows." },
    Help { label: "Mac dots on windows", en: "Red, yellow and green dots cover the buttons of the window you are using: close, minimize, maximize. Hold Alt and click green for full screen. In full screen, touch the top right corner of the screen to see them.", vi: "Ba chấm đỏ, vàng, xanh thay nút của cửa sổ đang dùng: đóng, thu nhỏ, phóng to. Giữ Alt rồi bấm xanh để toàn màn hình. Đang toàn màn hình thì chạm chuột vào góc trên bên phải để thấy ba chấm." },
    Help { label: "Close while a game is on", en: "Once a game fills the screen Azr closes, so nothing stands between it and Windows. It opens again when the game ends or you have been away from it for a second.", vi: "Game chiếm màn hình thì Azr tự tắt, trả hết cho Windows để game mượt. Thoát game, hoặc ra ngoài 1 giây, là Azr tự mở lại." },
    Help { label: "Fold windows when a game starts", en: "When a match starts the other windows go down to the Dock. The game's own client and windows on another screen stay.", vi: "Vào trận là các cửa sổ khác tự thu xuống Dock. Client của game và cửa sổ ở màn hình khác thì giữ nguyên." },
    Help { label: "Close other apps when a game starts", en: "Asks every app except Chrome, Discord and the game's client to close, on every screen. An app with unsaved work may ask you first.", vi: "Nhờ mọi app tự đóng, ở mọi màn hình, chừa Chrome, Discord và client của game. App còn việc chưa lưu có thể hỏi lại bạn." },
    Help { label: "English typing in games", en: "UniKey or EVKey switches to English while a game is in front, and back to Vietnamese when you leave it or close it.", vi: "Vào game thì UniKey hoặc EVKey tự chuyển sang tiếng Anh, tab ra ngoài hoặc thoát game thì về tiếng Việt." },
    Help { label: "Red-blue edge like the Dock", en: "Adds the Dock's red-to-blue edge around Dynamic Island. Its background stays as you chose.", vi: "Thêm viền đỏ sang xanh của Dock quanh Dynamic Island. Nền vẫn giữ kiểu bạn đang chọn." },
    Help { label: "Hand over apps", en: "The pointer turns into a hand over the apps in the Dock and in the side queue. With the Mac pointer it opens over desktop widgets and closes while you carry something.", vi: "Rê chuột lên ứng dụng ở Dock hoặc hàng phải thì con trỏ thành bàn tay. Với con trỏ Mac, rê lên tiện ích thì tay xòe, đang kéo thì tay nắm." },
    Help { label: "Pointer color", en: "Black with a white edge, as on a Mac, or white with a black edge.", vi: "Đen viền trắng như trên Mac, hoặc trắng viền đen." },
    Help { label: "macOS-style Dock", en: "Same-size icons, icons that bounce until the app opens, and a red number for new notifications of running apps.", vi: "Biểu tượng to bằng nhau, nảy tới khi ứng dụng mở xong, và số đỏ báo tin mới của ứng dụng đang chạy, kể cả chạy ngầm." },
    Help { label: "Background opacity", en: "Sets how opaque the Dock background looks.", vi: "Điều chỉnh độ đục của nền Dock." },
    Help { label: "Glass blur", en: "Sets how strongly the desktop is blurred behind the Dock.", vi: "Điều chỉnh độ mờ của hình nền phía sau Dock." },
    Help { label: "Glass edge refraction (Dock)", en: "Adds or removes the light-bending effect along the Dock's glass edge.", vi: "Bật hoặc tắt hiệu ứng khúc xạ ở cạnh kính Dock." },
    Help { label: "Glass edge refraction (menus, Alt+Tab)", en: "Bends light along the glass edge of menus and the window switcher.", vi: "Bẻ cong ánh sáng ở mép kính của menu và bảng Alt+Tab." },
    Help { label: "Icon backplate", en: "Chooses whether Dock icons have their own background plate.", vi: "Chọn kiểu nền riêng phía sau biểu tượng Dock." },
    Help { label: "Icon size", en: "Changes the size of icons in the Dock.", vi: "Đổi kích thước biểu tượng trong Dock." },
    Help { label: "Icon spacing", en: "Sets the gap between Dock icons.", vi: "Đặt khoảng cách giữa các biểu tượng Dock." },
    Help { label: "Hover zoom", en: "Sets how much Dock icons grow when the pointer moves over them.", vi: "Điều chỉnh mức phóng to biểu tượng khi rê chuột lên Dock." },
    Help { label: "Distance from bottom edge", en: "Moves the Dock farther from or closer to the bottom of the screen.", vi: "Điều chỉnh khoảng cách Dock tới cạnh dưới màn hình." },
    Help { label: "Dock corner roundness", en: "Changes how rounded the Dock panel corners are.", vi: "Điều chỉnh độ bo góc của Dock." },
    Help { label: "Icon corner roundness", en: "Sets how rounded the corners of Dock icon tiles appear.", vi: "Điều chỉnh độ bo góc của ô biểu tượng Dock." },
    Help { label: "Icon pack (iconpack folder)", en: "Loads alternate app icons from the selected icon pack folder.", vi: "Nạp bộ biểu tượng ứng dụng từ thư mục iconpack." },
    Help { label: "Downloads stack", en: "Adds a Dock stack for files downloaded recently.", vi: "Thêm ngăn chứa các tệp vừa tải xuống vào Dock." },
    Help { label: "Recent apps", en: "Shows recently used apps in the Dock.", vi: "Hiện các ứng dụng mới dùng gần đây trong Dock." },
    Help { label: "Enable menu bar", en: "Shows or hides Azr's menu bar at the top of the screen.", vi: "Bật hoặc ẩn thanh menu Azr ở cạnh trên màn hình." },
    Help { label: "menu bar background", en: "Chooses the menu bar background style.", vi: "Chọn kiểu nền của thanh menu." },
    Help { label: "24-hour clock", en: "Displays time from 00:00 to 23:59 instead of using AM/PM.", vi: "Hiển thị giờ theo dạng 00:00–23:59 thay vì sáng/chiều." },
    Help { label: "Show Desktop button", en: "Adds a menu bar button that hides windows to show the desktop.", vi: "Thêm nút trên thanh menu để ẩn cửa sổ và hiện desktop." },
    Help { label: "Show tray button", en: "Shows a button for opening the Windows notification-area icons.", vi: "Hiện nút mở các biểu tượng khu vực thông báo của Windows." },
    Help { label: "Battery percentage", en: "Chooses where the battery percentage appears, or hides it.", vi: "Chọn vị trí hiển thị phần trăm pin hoặc ẩn phần trăm." },
    Help { label: "Enable floating panel", en: "Shows or hides the floating panel at the top of the screen.", vi: "Bật hoặc ẩn bảng nổi ở cạnh trên màn hình." },
    Help { label: "Shape", en: "Chooses the floating panel's shape.", vi: "Chọn hình dạng của bảng nổi." },
    Help { label: "Open when the cursor is on the floating panel", en: "Expands the floating panel when the pointer rests over it.", vi: "Mở rộng bảng nổi khi con trỏ nằm trên đó." },
    Help { label: "Show window title on hover", en: "Shows a window's title when you point at its item.", vi: "Hiện tên cửa sổ khi rê chuột lên mục tương ứng." },
    Help { label: "Show lyrics in the floating panel", en: "Displays song lyrics in the expanded floating panel when available.", vi: "Hiện lời bài hát trong bảng nổi khi có lời phù hợp." },
    Help { label: "Look up lyrics online (LRCLIB)", en: "Allows Azr to look up missing lyrics through LRCLIB.", vi: "Cho phép Azr tìm lời bài hát còn thiếu qua LRCLIB." },
    Help { label: "Lyrics folder (.lrc)", en: "Opens the folder where local .lrc lyric files are stored.", vi: "Mở thư mục lưu lời bài hát .lrc trên máy." },
    Help { label: "Greeting text", en: "Edits the message shown in the floating panel.", vi: "Sửa lời chào hiển thị trong bảng nổi." },
    Help { label: "Nickname", en: "Sets the name used in Azr's greeting.", vi: "Đặt tên dùng trong lời chào của Azr." },
    Help { label: "Greeting while media plays", en: "Chooses the greeting behavior while music or other media is playing.", vi: "Chọn cách hiển thị lời chào khi đang phát nhạc hoặc nội dung đa phương tiện." },
    Help { label: "Compact track info", en: "Uses a smaller layout for the current track information.", vi: "Dùng bố cục gọn hơn cho thông tin bài đang phát." },
    Help { label: "Show downloads (Store, Steam, browsers)", en: "Shows download activity from supported stores, Steam, and browsers.", vi: "Hiện hoạt động tải xuống từ cửa hàng được hỗ trợ, Steam và trình duyệt." },
    Help { label: "Send via QR (LAN HTTP, unencrypted, 10 min)", en: "Allows sharing files to nearby devices on your local network for ten minutes.", vi: "Cho phép gửi tệp tới thiết bị cùng mạng nội bộ trong mười phút." },
    Help { label: "Desktop widgets", en: "Shows Azr's desktop widgets.", vi: "Bật hoặc ẩn các widget trên desktop của Azr." },
    Help { label: "Widget material", en: "Original keeps widgets as they are. Same as Dock uses the background picked on the Dock page.", vi: "Nguyên bản giữ kiểu ban đầu. Theo Dock thì dùng nền đã chọn ở trang Dock." },
    Help { label: "Enable window manager", en: "Turns Azr's window-management features on or off.", vi: "Bật hoặc tắt các tính năng quản lý cửa sổ của Azr." },
    Help { label: "Use Azr window switcher for Alt+Tab", en: "Uses Azr's window switcher when you press Alt+Tab.", vi: "Dùng bảng chuyển cửa sổ của Azr khi nhấn Alt+Tab." },
    Help { label: "Switch back into games run as administrator", en: "Allows the switcher to return to games that run with administrator rights.", vi: "Cho phép bảng chuyển cửa sổ quay lại game chạy bằng quyền quản trị." },
    Help { label: "Pause window manager while gaming", en: "Pauses window-management actions while a full-screen game is active.", vi: "Tạm dừng thao tác quản lý cửa sổ khi game toàn màn hình đang hoạt động." },
    Help { label: "Stage window thumbnail mode", en: "No image keeps Stage cards blank; Static image captures once when minimized; Live on hover keeps that still and captures only while the pointer is over a card.", vi: "Không ảnh để thẻ Stage trống; Ảnh tĩnh chụp một lần khi thu nhỏ; Ảnh động khi rê chuột giữ ảnh tĩnh và chỉ capture lúc con trỏ nằm trên thẻ." },
    Help { label: "Number of cards", en: "Sets how many window cards fit in the Stage queue.", vi: "Đặt số thẻ cửa sổ hiển thị trong hàng Stage." },
    Help { label: "Card size", en: "Changes the size of window cards in Stage.", vi: "Đổi kích thước thẻ cửa sổ trong Stage." },
    Help { label: "Card spacing", en: "Sets the gap between window cards in Stage.", vi: "Đặt khoảng cách giữa các thẻ cửa sổ trong Stage." },
    Help { label: "Tilt queue cards in 3D", en: "Tilts Stage cards slightly to create a depth effect.", vi: "Nghiêng nhẹ các thẻ Stage để tạo hiệu ứng chiều sâu." },
    Help { label: "When the queue is full", en: "Chooses what happens when the Stage queue has no free slot.", vi: "Chọn cách xử lý khi hàng Stage đã đầy." },
    Help { label: "Minimizing one of several windows", en: "Chooses whether minimizing one window affects its other app windows.", vi: "Chọn việc thu nhỏ một cửa sổ có ảnh hưởng tới cửa sổ khác cùng ứng dụng hay không." },
    Help { label: "Hide snap layouts when dragging to the top", en: "Hides Windows snap-layout suggestions when you drag a window to the top edge.", vi: "Ẩn gợi ý bố trí cửa sổ của Windows khi kéo cửa sổ lên cạnh trên." },
    Help { label: "Win+A opens Control Center", en: "Chooses whether Win+A opens Azr Control Center.", vi: "Chọn Win+A có mở Control Center của Azr hay không." },
    Help { label: "Open Control Center pages inside Azr", en: "Focus, Nearby and Display open a page in Control Center instead of Windows Settings.", vi: "Tập trung, Chia sẻ lân cận và Màn hình mở trang ngay trong Control Center, không nhảy sang Cài đặt Windows." },
    Help { label: "Win+P opens Azr's projection panel", en: "Win+P shows Azr's own panel to duplicate or extend your screen. Over fullscreen apps Windows' panel still opens.", vi: "Win+P mở bảng của Azr để nhân đôi hoặc mở rộng màn hình. Khi đang toàn màn hình vẫn dùng bảng của Windows." },
    Help { label: "Win+X opens Azr's menu above the Dock", en: "Win+X shows Azr's own menu with the same letters as Windows: U, U shuts down. Over fullscreen apps Windows' menu still opens.", vi: "Win+X mở menu của Azr ngay trên Dock, phím tắt giống Windows: U, U là tắt máy. Khi đang toàn màn hình vẫn dùng menu của Windows." },
    Help { label: "Clicking the clock opens Azr's calendar", en: "The clock opens Azr's own calendar and notifications. Win+N still opens the Windows panel.", vi: "Bấm đồng hồ mở lịch và thông báo của Azr. Win+N vẫn mở bảng của Windows." },
    Help { label: "Win+V and Ctrl+Win+V open Azr panels", en: "Chooses whether these shortcuts open Azr's search and clipboard panels.", vi: "Chọn các phím tắt này có mở bảng tìm kiếm và clipboard của Azr hay không." },
    Help { label: "Clipboard history in Quick Search", en: "Records recent copied text and images so you can find them in Azr's clipboard panel.", vi: "Lưu văn bản và hình ảnh vừa sao chép để tìm lại trong bảng clipboard Azr." },
    Help { label: "Right-hand window strip", en: "Auto-hide: the right-hand strip hides when a window covers it. Keep windows: the strip stays over ordinary windows and hides while an app is maximized, fullscreen or a game. Touch the screen edge to call it back over a maximized app.", vi: "Tự ẩn: hàng phải ẩn khi cửa sổ đè lên. Giữ cửa sổ: hàng phải luôn hiện, chỉ ẩn khi có app phóng to, xem video toàn màn hình hoặc chơi game. Khi app phóng to, đưa chuột sát mép để gọi ra." },
    Help { label: "Window list position", en: "Chooses which side of the screen the window list appears on.", vi: "Chọn cạnh màn hình hiển thị danh sách cửa sổ." },
    Help { label: "Dock, floating panel, menu bar & Quick Panel scale", en: "Scales these Azr surfaces together without changing Windows display scaling.", vi: "Phóng to hoặc thu nhỏ các thành phần Azr này cùng nhau, không đổi tỷ lệ hiển thị Windows." },
    Help { label: "Azr minimize and restore effects", en: "Chooses how windows animate when they minimize to or return from the Dock.", vi: "Chọn hiệu ứng cửa sổ khi thu nhỏ xuống Dock hoặc khôi phục lại." },
    Help { label: "Azr volume & brightness popup", en: "Chooses the Azr panel shown when you change volume or brightness.", vi: "Chọn kiểu bảng Azr hiện ra khi bạn đổi âm lượng hoặc độ sáng." },
    Help { label: "Blur level", en: "Sets the amount of background blur used by this surface.", vi: "Đặt mức làm mờ hình nền phía sau thành phần này." },
    Help { label: "Click wallpaper to hide all windows", en: "A click on the desktop minimizes visible windows so you can see the wallpaper.", vi: "Nhấp desktop để thu nhỏ cửa sổ đang hiện và xem hình nền." },
    Help { label: "Custom logo", en: "Uses an image you choose as the Azr logo.", vi: "Dùng ảnh bạn chọn làm logo Azr." },
    Help { label: "floating panel material", en: "Chooses the glass or solid material behind the floating panel.", vi: "Chọn chất liệu kính hoặc nền đặc cho bảng nổi." },
    Help { label: "Icon & widget style", en: "Chooses the visual style used for app icons and widgets.", vi: "Chọn kiểu hiển thị cho biểu tượng ứng dụng và widget." },
    Help { label: "macOS-style icon frame", en: "Adds a rounded frame around icons to match the macOS-style layout.", vi: "Thêm khung bo góc quanh biểu tượng theo kiểu macOS." },
    Help { label: "Menu logo", en: "Chooses the symbol or image shown in the menu bar.", vi: "Chọn biểu tượng hoặc ảnh hiển thị trên thanh menu." },
    Help { label: "Minimize button sends the app to", en: "Chooses whether the minimize button sends a window to the Dock or the Stage queue.", vi: "Chọn nút thu nhỏ đưa cửa sổ xuống Dock hay vào hàng Stage." },
    Help { label: "Pause media of background apps", en: "Pauses media in other apps when you start playing something in the floating panel.", vi: "Tạm dừng nội dung đa phương tiện ở ứng dụng khác khi bạn bắt đầu phát trong bảng nổi." },
    Help { label: "Surface style", en: "Chooses the material and background style for this Azr panel.", vi: "Chọn chất liệu và kiểu nền cho bảng Azr này." },
    Help { label: "Switch animation", en: "Turns the window switcher's movement animation on or off.", vi: "Bật hoặc tắt chuyển động trong bảng chuyển cửa sổ." },
    Help { label: "Switch app windows with Alt+`", en: "Uses Alt+backtick to move between windows of the same app.", vi: "Dùng Alt+dấu huyền để chuyển giữa các cửa sổ cùng ứng dụng." },
    Help { label: "A Stage for each screen", en: "With two or more screens, opening, minimizing or clicking the desktop on one screen leaves the apps on the others where they are. The queue stays on the main screen.", vi: "Khi có hai màn hình trở lên, mở app, thu nhỏ hay bấm nền desktop ở màn nào thì chỉ dọn màn đó, app ở màn khác đứng yên. Hàng phải vẫn nằm ở màn chính." },
    Help { label: "Apps on the main screen", en: "Chooses which app windows stay on the desktop while others are in Stage.", vi: "Chọn cửa sổ ứng dụng nào ở lại desktop khi các cửa sổ khác nằm trong Stage." },
    Help { label: "Windows main display", en: "Selects the monitor Windows treats as the primary display for Azr placement.", vi: "Chọn màn hình chính để Azr căn vị trí theo Windows." },
    Help { label: "Behavior", en: "Chooses when this feature activates and what it does.", vi: "Chọn thời điểm tính năng hoạt động và hành động nó thực hiện." },
];

pub fn description(label: &'static str) -> String {
    let lang = crate::prefs::get().lang;
    if let Some(entry) = HELP.iter().find(|entry| {
        label == entry.label
            || (azr_core::i18n::is_known(entry.label) && label == crate::prefs::tr(entry.label))
    }) {
        return match lang {
            Lang::En => entry.en,
            Lang::Vi => entry.vi,
        }
        .to_owned();
    }
    match lang {
        Lang::En => format!("Changes how {label} is displayed or behaves in Azr."),
        Lang::Vi => format!("Điều chỉnh cách {label} hiển thị hoặc hoạt động trong Azr."),
    }
}
