//! タスクバー(seinas-taskbar)を fake screen につなぎ、ピクセルで確かめる。
//!
//! 決まり(`docs/taskbar.md`):
//! - タスクバーは画面の下に固定され、exclusive zone で通常のウィンドウと重ならない。
//! - トーチと、開いているウィンドウ(タスク)のアイコンを、map した順に中央に並べる。activated のウィンドウの
//!   アイコンの下にはオレンジの線、そのほか(最小化しているものを含む)には点を付ける(`docs/ui-spec.md`)。
//! - タスクを押すと、そのウィンドウが raise される。activated のウィンドウのタスクでは最小化し、最小化している
//!   ウィンドウのタスクでは戻す。トーチを押すと、ログに 1 行出す(メニューはまだ無い)。
//! - シェルの部品のためのソケットでなければ、つなげない。
//! - コンポジタより先に起こされても、コンポジタのソケットができるまで試し直してつなぐ。期限まで試しても
//!   できなければ、`the compositor did not appear` のエラーで終わる。
//! - つないだ後の最初の往復は、期限内に遅れて答えがあれば起動する。答えが無ければ `the initialization timed out`
//!   で終わる。往復の途中の切断とプロトコルエラーは、段階と原因を書いて、試し直さずに終わる。

mod common;

use std::{
    fs,
    io::{Read, Write},
    os::unix::net::UnixListener,
    time::Duration,
};

use common::{
    bar_color, compositor_dir, start_taskbar, wait_for, Compositor, Shot, TestClient, ACTIVE_BAR,
    BACKGROUND, BAR, HEIGHT, WIDTH,
};

use seinas_theme::taskbar::{
    ACTIVE_MARK, BACKGROUND as TASKBAR_BACKGROUND, DOT, HEIGHT as TASKBAR_HEIGHT, MARK_GAP,
    MARK_HEIGHT, PITCH, TOP_LINE,
};

/// タスクバーの高さ。
const TASKBAR: usize = TASKBAR_HEIGHT as usize;
/// テスト用のクライアントのウィンドウの幅と、2 つ目のスロットの位置。
const WINDOW_WIDTH: usize = 200;
const STEP: usize = 32;

/// タスクバーの上の端の y。
const TOP: usize = HEIGHT - TASKBAR;

/// タスクが `count` 個のとき、`index` 番目(トーチが 0、タスク `i` が `i + 1`)のアイコンの中心の x。640 の幅では、
/// まとまりは時計の場所にかからず、ちょうど中央に並ぶ。
fn center(count: usize, index: usize) -> usize {
    let pitch = PITCH as usize;
    (WIDTH - (count + 1) * pitch) / 2 + index * pitch + pitch / 2
}

/// タスク `index` の印の色(線か点の中ほど。印が無ければタスクバーの地)。
fn mark(shot: &Shot, count: usize, index: usize) -> [u8; 3] {
    let y = TASKBAR_HEIGHT - MARK_GAP - MARK_HEIGHT + 1;
    shot.pixel(center(count, index + 1), TOP + y as usize)
}

/// タスク `index` のアイコンが描かれているか(アイコンの範囲に、地の色でないピクセルがあるか)。
fn has_icon(shot: &Shot, count: usize, index: usize) -> bool {
    let x = center(count, index + 1);
    (TOP + 10..TOP + 30).any(|y| (x - 10..x + 10).any(|x| shot.pixel(x, y) != TASKBAR_BACKGROUND))
}

#[track_caller]
fn open_window(seinas: &Compositor, title: &str) -> TestClient {
    let window = seinas.connect_test_client(&["window", "--title", title]);
    window.wait_for_line("window: drawn");
    window
}

/// タスク `index` を押して離す。
fn press_task(seinas: &mut Compositor, count: usize, index: usize) {
    seinas.pointer(&format!(
        "motion {} {}",
        center(count, index + 1),
        TOP + TASKBAR / 2
    ));
    seinas.pointer("press");
    seinas.pointer("release");
}

#[test]
fn the_taskbar_sits_at_the_bottom_and_shrinks_the_usable_area() {
    let seinas = Compositor::start("ta");
    let _taskbar = seinas.connect_taskbar();
    seinas.wait_for_screen("the taskbar at the bottom", |shot| {
        shot.pixel(0, TOP) == TOP_LINE
            && shot.pixel(0, TOP + 1) == TASKBAR_BACKGROUND
            && shot.pixel(WIDTH - 1, HEIGHT - 1) != [0x19, 0x1e, 0x28]
            && shot.pixel(WIDTH / 2, TOP - 1) == [0x19, 0x1e, 0x28]
    });
    // 新しいウィンドウの最初の configure の大きさは 0x0(クライアントに任せる)。使える範囲より大きく開いたら、
    // タスクバーの分を除いた大きさ(640x480 - 40 - タイトルバー 36)に収めるよう、configure し直す。
    let window = seinas.connect_test_client(&["window", "--size", "1000x1000"]);
    // タスクバーがあるので、最小化もできる(順は決まっていない)。
    let capabilities = window.next_line("the capabilities");
    assert!(
        [
            "window: wm_capabilities [maximize,minimize]",
            "window: wm_capabilities [minimize,maximize]"
        ]
        .contains(&capabilities.as_str()),
        "{capabilities}"
    );
    assert_eq!(
        window.next_line("the first configure"),
        "window: configure 0x0 [activated]"
    );
    assert_eq!(
        window.next_line("the configure to fit"),
        format!(
            "window: configure {WIDTH}x{} [activated]",
            HEIGHT - TASKBAR - BAR
        )
    );
}

#[test]
fn the_taskbar_lists_the_windows_and_raises_the_one_pressed() {
    let mut seinas = Compositor::start_with_input("tb");
    let _taskbar = seinas.connect_taskbar();
    let _first = open_window(&seinas, "一つ目");
    let _second = open_window(&seinas, "二つ目");
    // 2 つのタスクが、アイコンつきで並ぶ。activated の 2 つ目にはオレンジの線、1 つ目には点。
    seinas.wait_for_screen("two tasks, the second activated", |shot| {
        mark(shot, 2, 0) == DOT
            && mark(shot, 2, 1) == ACTIVE_MARK
            && has_icon(shot, 2, 0)
            && has_icon(shot, 2, 1)
    });

    // 1 つ目のタスクを押すと、1 つ目のウィンドウが raise され、印も入れ替わる。
    press_task(&mut seinas, 2, 0);
    seinas.wait_for_screen("the first window raised", |shot| {
        bar_color(shot, 0, 0, WINDOW_WIDTH) == Some(ACTIVE_BAR)
            && bar_color(shot, STEP, STEP, WINDOW_WIDTH) != Some(ACTIVE_BAR)
            && mark(shot, 2, 0) == ACTIVE_MARK
            && mark(shot, 2, 1) == DOT
    });
}

#[test]
fn a_closed_window_leaves_the_taskbar() {
    let seinas = Compositor::start("tc");
    let _taskbar = seinas.connect_taskbar();
    let first = open_window(&seinas, "一つ目");
    seinas.wait_for_screen("one task", |shot| mark(shot, 1, 0) == ACTIVE_MARK);
    drop(first);
    // タスクが無くなると、トーチだけが中央に残り、タスクの場所は空く。
    seinas.wait_for_screen("no tasks", |shot| {
        mark(shot, 1, 0) == TASKBAR_BACKGROUND
            && !has_icon(shot, 1, 0)
            && shot.pixel(center(0, 0), TOP + TASKBAR / 2) != TASKBAR_BACKGROUND
    });
}

#[test]
fn the_taskbar_needs_the_shell_socket() {
    let seinas = Compositor::start("td");
    let mut taskbar = seinas.connect_taskbar_to(&seinas.socket, &[]);
    let status = wait_for("the taskbar to give up", || {
        taskbar.0.try_wait().expect("check the taskbar")
    });
    assert!(!status.success());
    assert!(
        seinas
            .taskbar_log()
            .contains("does not offer zwlr_layer_shell_v1"),
        "{}",
        seinas.taskbar_log()
    );
}

#[test]
fn the_taskbar_minimizes_and_restores_a_window() {
    let mut seinas = Compositor::start_with_input("te");
    let _taskbar = seinas.connect_taskbar();
    let _first = open_window(&seinas, "一つ目");
    seinas.wait_for_screen("the window and its task", |shot| {
        bar_color(shot, 0, 0, WINDOW_WIDTH) == Some(ACTIVE_BAR) && mark(shot, 1, 0) == ACTIVE_MARK
    });

    // activated のウィンドウのタスクを押すと、最小化する。ウィンドウは描かれず、印は点になる(最小化していても、
    // 開いているウィンドウなので点を付ける)。印を見るため、ポインターはタスクの外へ出しておく。
    press_task(&mut seinas, 1, 0);
    seinas.pointer("motion 400 200");
    seinas.wait_for_screen("the window minimized", |shot| {
        shot.pixel(2, 30) == BACKGROUND && mark(shot, 1, 0) == DOT && has_icon(shot, 1, 0)
    });
    // もう一度押すと、戻って activated になる。
    press_task(&mut seinas, 1, 0);
    seinas.wait_for_screen("the window restored", |shot| {
        bar_color(shot, 0, 0, WINDOW_WIDTH) == Some(ACTIVE_BAR) && mark(shot, 1, 0) == ACTIVE_MARK
    });
}

#[test]
fn the_clock_offset_comes_from_the_config_file_or_the_argument() {
    let seinas = Compositor::start("tf");
    let wait_for_log =
        |text: &str| wait_for(text, || seinas.taskbar_log().contains(text).then_some(()));
    // 設定が無ければ、既定の +09:00。
    let taskbar = seinas.connect_taskbar_to(&seinas.shell_socket(), &[]);
    wait_for_log("the clock is UTC+09:00 (from the default)");
    drop(taskbar);
    // taskbar.conf の 1 行で、UTC にする。
    let dir = seinas.config_dir().join("seinas");
    std::fs::create_dir_all(&dir).expect("the config directory");
    std::fs::write(dir.join("taskbar.conf"), "utc-offset = UTC\n").expect("the config");
    let taskbar = seinas.connect_taskbar_to(&seinas.shell_socket(), &[]);
    wait_for_log("the clock is UTC+00:00 (from taskbar.conf)");
    drop(taskbar);
    // 起動オプションは、設定より優先する。
    let taskbar = seinas.connect_taskbar_to(&seinas.shell_socket(), &["--utc-offset", "-05:30"]);
    wait_for_log("the clock is UTC-05:30 (from --utc-offset)");
    drop(taskbar);
    // 読めない値は、ログに出して既定で動く。
    std::fs::write(dir.join("taskbar.conf"), "utc-offset = Asia/Tokyo\n").expect("the config");
    let _taskbar = seinas.connect_taskbar_to(&seinas.shell_socket(), &[]);
    wait_for_log("utc-offset must be UTC or from -12:00 to +14:00");
    wait_for_log("the clock is UTC+09:00 (from the default)");
}

#[test]
fn a_taskbar_started_before_the_compositor_connects_when_the_socket_appears() {
    // ZeikOS の起動の順序(`a | b` の左が先に起きる)と同じく、タスクバーを先に起こす。
    let dir = compositor_dir("tg");
    let mut taskbar = start_taskbar(&dir, &dir.join("wl-shell"), &["--utc-offset", "+00:00"]);
    // 1 回目の接続に失敗したことを、ログで確かめてから、コンポジタを起こす(時間には頼らない)。
    let log = || fs::read_to_string(dir.join("taskbar.log")).unwrap_or_default();
    // 試し直さずに終わったら、すぐに落とす。
    wait_for("the first try to fail", || {
        let text = log();
        let failed_once = text.contains("the compositor is not ready at");
        assert!(failed_once || taskbar.is_running(), "{text}");
        failed_once.then_some(())
    });
    assert!(taskbar.is_running(), "{}", log());
    assert!(log().contains("(ENOENT: "), "{}", log());
    let seinas = Compositor::start("tg");
    seinas.wait_for_screen("the taskbar at the bottom", |shot| {
        shot.pixel(0, TOP) == TOP_LINE && shot.pixel(0, TOP + 1) == TASKBAR_BACKGROUND
    });
    assert!(
        seinas
            .taskbar_log()
            .contains("connected to the compositor after"),
        "{}",
        seinas.taskbar_log()
    );
    assert!(taskbar.is_running());
}

#[test]
fn a_taskbar_gives_up_when_the_compositor_does_not_appear() {
    // 残ったソケットのファイル(listen する相手がいない。ECONNREFUSED)へつなごうとする。
    let dir = compositor_dir("th");
    let stale = dir.join("stale");
    drop(UnixListener::bind(&stale).expect("bind a socket"));
    let mut taskbar = start_taskbar(&dir, &stale, &["--connect-timeout", "300"]);
    let code = exit_code(&mut taskbar);
    let log = fs::read_to_string(dir.join("taskbar.log")).unwrap_or_default();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(code, Some(1), "{log}");
    assert!(
        log.contains("the compositor is not ready at") && log.contains("(ECONNREFUSED: "),
        "{log}"
    );
    assert!(
        log.contains("the compositor did not appear at") && log.contains(" within 300 ms ("),
        "{log}"
    );
}

/// コンポジタのプロセスを止める(`SIGSTOP`)か、動かし直す(`SIGCONT`)。止めている間、listen のソケットは残るので、
/// connect は通るが、答えは返らない。
#[track_caller]
fn signal(seinas: &Compositor, signal: libc::c_int) {
    let pid = seinas.process.0.id() as libc::pid_t;
    // SAFETY: 自分が起こした子のプロセスへ、シグナルを送るだけ。
    assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
}

/// タスクバーが終わるのを待ち、終わりの値とログを返す。
#[track_caller]
fn taskbar_ends(seinas: &Compositor, taskbar: &mut common::Running) -> (Option<i32>, String) {
    (exit_code(taskbar), seinas.taskbar_log())
}

/// タスクバーが終わるのを待ち、終わりの値を返す。終わらなければ、待つ上限で落ちる(待ち続けない)。
#[track_caller]
fn exit_code(taskbar: &mut common::Running) -> Option<i32> {
    wait_for("the taskbar to end", || {
        taskbar.0.try_wait().expect("look at the taskbar")
    })
    .code()
}

#[test]
fn a_taskbar_starts_when_the_first_round_trip_is_answered_late() {
    let seinas = Compositor::start("ti");
    signal(&seinas, libc::SIGSTOP);
    let mut taskbar = seinas.connect_taskbar();
    // 答えを待ち始めたことを、ログで確かめてから、コンポジタを動かし直す(時間には頼らない)。
    wait_for("the taskbar to wait for the first round trip", || {
        let log = seinas.taskbar_log();
        assert!(taskbar.is_running(), "{log}");
        log.contains(
            "connected; waiting up to 30000 ms for the compositor to answer the first round trip",
        )
        .then_some(())
    });
    signal(&seinas, libc::SIGCONT);
    seinas.wait_for_screen("the taskbar at the bottom", |shot| {
        shot.pixel(0, TOP) == TOP_LINE && shot.pixel(0, TOP + 1) == TASKBAR_BACKGROUND
    });
    let log = seinas.taskbar_log();
    assert!(
        log.contains("the compositor answered the first round trip"),
        "{log}"
    );
    assert!(taskbar.is_running(), "{log}");
}

#[test]
fn a_taskbar_ends_with_a_timeout_when_the_first_round_trip_is_not_answered() {
    let seinas = Compositor::start("tj");
    signal(&seinas, libc::SIGSTOP);
    let mut taskbar =
        seinas.connect_taskbar_to(&seinas.shell_socket(), &["--round-trip-timeout", "500"]);
    let (code, log) = taskbar_ends(&seinas, &mut taskbar);
    signal(&seinas, libc::SIGCONT);
    assert_eq!(code, Some(1), "{log}");
    assert!(
        log.contains(
            "seinas-taskbar: the compositor did not answer the first round trip within 500 ms (the initialization timed out)"
        ),
        "{log}"
    );
}

/// テストの側の listener に 1 つだけつながせ、最初の要求を読んでから `answer` を書いて閉じる。終わった後、2 つ目の
/// 接続が来ていない(試し直していない)ことを確かめて、タスクバーのログを返す。
#[track_caller]
fn serve_once(name: &str, answer: &[u8]) -> (Option<i32>, String) {
    let dir = compositor_dir(name);
    let path = dir.join("fake");
    let listener = UnixListener::bind(&path).expect("bind a socket");
    let mut taskbar = start_taskbar(&dir, &path, &[]);
    let (mut stream, _) = listener.accept().expect("accept the taskbar");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("set a read timeout");
    let mut request = [0u8; 64];
    let read = stream.read(&mut request).expect("read the first request");
    assert!(read >= 8, "a short request: {read}");
    stream.write_all(answer).expect("write the answer");
    drop(stream);
    let code = exit_code(&mut taskbar);
    listener.set_nonblocking(true).expect("set non-blocking");
    let again = listener.accept();
    let log = fs::read_to_string(dir.join("taskbar.log")).unwrap_or_default();
    let _ = fs::remove_dir_all(&dir);
    assert!(again.is_err(), "the taskbar connected again: {log}");
    (code, log)
}

/// `wl_display.error`(object 1、opcode 0)のイベントのバイト列。
fn display_error(code: u32, message: &str) -> Vec<u8> {
    let mut text = message.as_bytes().to_vec();
    text.push(0);
    let length = text.len() as u32;
    while !text.len().is_multiple_of(4) {
        text.push(0);
    }
    let size = (8 + 4 + 4 + 4 + text.len()) as u32;
    let mut bytes = Vec::new();
    for word in [1, size << 16, 1, code, length] {
        bytes.extend_from_slice(&u32::to_le_bytes(word));
    }
    bytes.extend_from_slice(&text);
    bytes
}

#[test]
fn a_disconnection_during_the_first_round_trip_is_named_with_its_stage_and_cause() {
    let (code, log) = serve_once("tk", &[]);
    assert_eq!(code, Some(1), "{log}");
    let line = log
        .lines()
        .find(|line| {
            line.contains("the connection to the compositor failed during the first round trip: ")
        })
        .unwrap_or_else(|| panic!("{log}"));
    // 原因(OS のエラーなど)が、段階の後に続く。
    assert!(
        line.len() > line.find("round trip: ").unwrap() + 12,
        "{line}"
    );
}

#[test]
fn a_protocol_error_during_the_first_round_trip_is_not_hidden_by_a_retry() {
    let (code, log) = serve_once("tl", &display_error(3, "a test protocol error"));
    assert_eq!(code, Some(1), "{log}");
    assert!(
        log.contains(
            "the connection to the compositor failed during the first round trip: protocol error 3 on wl_display@1: a test protocol error"
        ),
        "{log}"
    );
}

/// 既定のアイコンの中の色(`seinas-icons` の `DEFAULT_ICON_BODY`)。
fn seinas_icons_default_body() -> [u8; 3] {
    [0x22, 0x30, 0x4a]
}

/// タスクバーのログに `text` が出るまで待つ。
#[track_caller]
fn wait_for_taskbar_log(seinas: &Compositor, text: &str) {
    wait_for(text, || seinas.taskbar_log().contains(text).then_some(()));
}

#[test]
fn the_taskbar_shows_app_icons_a_fixed_clock_and_logs_the_torch() {
    let mut seinas = Compositor::start_with_input("tg");
    // 見本の画像と同じ時刻(2026-10-26 20:45 +09:00)に止める。
    let _taskbar = seinas.connect_taskbar_to(
        &seinas.shell_socket(),
        &["--utc-offset", "+09:00", "--fixed-time", "1793015100"],
    );
    wait_for_taskbar_log(&seinas, "the clock is fixed at 1793015100 seconds");
    // .desktop の Icon から、テスト用のアイコンの置き場のフォルダーのアイコンを見つける。
    let _files = seinas.connect_test_client(&["window", "--app-id", "seinas.test.files"]);
    wait_for_taskbar_log(&seinas, "the icon of seinas.test.files: ");
    assert!(seinas.taskbar_log().contains("seinas-test-folder.png"));
    // アイコンの無い app_id は、既定のアイコン。
    let _missing = seinas.connect_test_client(&["window", "--app-id", "seinas.test.missing"]);
    wait_for_taskbar_log(
        &seinas,
        "no icon for seinas.test.missing; the default icon is used",
    );
    // フォルダーのアイコンの中ほど(アイコンの左上から (12, 14))はフォルダーの青、アイコンの無いものは既定の
    // アイコンの中の色。
    let folder = [0x68, 0xa0, 0xe8];
    let body = seinas_icons_default_body();
    seinas.wait_for_screen("the folder and the default icon", |shot| {
        shot.pixel(center(2, 1), TOP + 8 + 14) == folder
            && shot.pixel(center(2, 2), TOP + 8 + 14) == body
    });
    // トーチを押すと、メニューを開く(下の hidden_… と torch_menu_… のテスト)。ポインターが乗った地と、押した地が付く。
    seinas.pointer(&format!("motion {} {}", center(2, 0), TOP + 3));
    seinas.pointer("press");
    wait_for_taskbar_log(&seinas, "opened the torch menu of ");
    seinas.wait_for_screen("the pressed torch", |shot| {
        shot.pixel(center(2, 0) - 16, TOP + 4) == seinas_theme::taskbar::PRESSED
    });
    seinas.pointer("release");
    // 離した後も、メニューを開いている間は、押しているときの地のまま。
    seinas.wait_for_screen("the torch with the menu open", |shot| {
        shot.pixel(center(2, 0) - 16, TOP + 4) == seinas_theme::taskbar::PRESSED
    });
}

/// 400x300 の画面に、ウィンドウを `count` 個出す(隠れたタスクの確かめ)。並べられる幅は 400 - 8 - 122 = 270 で、
/// 間隔 36 の場所が 7 つ。7 つ以上なら、トーチ、タスク 5 つ、末尾の「…」が並び、6 つ目から後ろのタスクが隠れる。
#[track_caller]
fn many_windows(name: &str, count: usize) -> (Compositor, common::Running, Vec<TestClient>) {
    let seinas = Compositor::start_sized_with_input(name, &common::font_dir(), 400, 300);
    let taskbar = seinas.connect_taskbar();
    let windows = (1..=count)
        .map(|i| open_window(&seinas, &format!("window {i}")))
        .collect();
    // タスクバーが、全部のウィンドウを知るまで待つ(知る前に押すと、タスクの置き方が違い、別のタスクを押す)。最後に
    // 開いたウィンドウは前面で、7 つ以上なら「…」に隠れ、その印が出る。タスクバーは、作られた順にウィンドウを
    // 知るので、印が出れば、前のウィンドウも全部知っている。
    assert!(count >= 7, "the mark needs 7 windows or more");
    let mark_y = SMALL_TOP + (TASKBAR_HEIGHT - MARK_GAP - MARK_HEIGHT + 1) as usize;
    seinas.wait_for_screen("the taskbar knowing all the windows", |shot| {
        shot.pixel(MORE_X, mark_y) == seinas_theme::taskbar::HIDDEN_ACTIVE_MARK
    });
    (seinas, taskbar, windows)
}

/// 400x300 の画面の、タスクバーの上の端の y と、「…」の中心の x(まとまりは時計の場所に合わせて左へ寄り、
/// 左の端は 278 - 7 × 36 = 26)。
const SMALL_TOP: usize = 300 - TASKBAR;
const MORE_X: usize = 26 + 6 * 36 + 18;

/// `line` を含む行が、タスクバーのログに `count` 回出るまで待つ。
#[track_caller]
fn wait_for_taskbar_log_times(seinas: &Compositor, line: &str, count: usize) {
    wait_for(line, || {
        (seinas.taskbar_log().matches(line).count() >= count).then_some(())
    });
}

/// 「…」を押して離す。
fn press_more(seinas: &mut Compositor) {
    seinas.pointer(&format!("motion {MORE_X} {}", SMALL_TOP + TASKBAR / 2));
    seinas.pointer("press");
    seinas.pointer("release");
}

#[test]
fn hidden_tasks_are_listed_from_the_more_button() {
    use seinas_theme::taskbar::{
        HIDDEN_ACTIVE_MARK, LIST_BORDER, LIST_GAP, LIST_SELECTED, PRESSED,
    };
    let (mut seinas, _taskbar, windows) = many_windows("tm", 7);
    // 前面の 7 つ目のタスクは隠れているので、見えるタスクと入れ替えず、「…」に控えめなオレンジの点を付ける。
    let mark_y = SMALL_TOP + (TASKBAR_HEIGHT - MARK_GAP - MARK_HEIGHT + 1) as usize;
    seinas.wait_for_screen("the mark on the more button", |shot| {
        shot.pixel(MORE_X, mark_y) == HIDDEN_ACTIVE_MARK
    });
    // 「…」を押すと、隠れた 2 つのタスクの一覧が、タスクバーの上に開く(空き 4 の上の行が、一覧の下の枠)。
    press_more(&mut seinas);
    wait_for_taskbar_log_times(&seinas, "opened the list of 2 hidden tasks", 1);
    wait_for_grabs(&seinas, 1);
    let border_y = SMALL_TOP - LIST_GAP as usize - 1;
    // 開いている間の「…」は、押しているときの地(光る範囲の左の端の近く。点の無い所)。
    seinas.wait_for_screen("the list above the taskbar", |shot| {
        shot.pixel(MORE_X, border_y) == LIST_BORDER
            && shot.pixel(MORE_X - 14, SMALL_TOP + TASKBAR / 2) == PRESSED
    });
    // 選んでいるのは、前面の 7 つ目の行。上の矢印キーで 6 つ目の行を選び、Enter で前に出す。一覧は閉じる。
    seinas.pointer("key 103 press");
    seinas.pointer("key 103 release");
    seinas.pointer("key 28 press");
    seinas.pointer("key 28 release");
    wait_for_taskbar_log_times(&seinas, "closed the list of hidden tasks", 1);
    wait_for_states(&windows[5], "[activated]");
    wait_for_states(&windows[6], "[]");
    // 開き直して、Esc で閉じる。
    press_more(&mut seinas);
    wait_for_taskbar_log_times(&seinas, "opened the list of 2 hidden tasks", 2);
    wait_for_grabs(&seinas, 2);
    seinas.pointer("key 1 press");
    seinas.pointer("key 1 release");
    wait_for_taskbar_log_times(&seinas, "closed the list of hidden tasks", 2);
    // 開き直して、外(ウィンドウの上)を押すと、閉じる(ポップアップの grab。コンポジタが閉じる)。
    press_more(&mut seinas);
    wait_for_taskbar_log_times(&seinas, "opened the list of 2 hidden tasks", 3);
    wait_for_grabs(&seinas, 3);
    seinas.pointer("motion 20 20");
    seinas.pointer("press");
    seinas.pointer("release");
    wait_for_taskbar_log_times(&seinas, "closed the list of hidden tasks", 3);
    seinas.wait_for_screen("the list gone", |shot| {
        shot.pixel(MORE_X, border_y) != LIST_BORDER
    });
    // 開き直して、行を押すと、そのウィンドウを前に出す(2 行目は 7 つ目のウィンドウ。一覧は高さ 2 × 40 + 2 × 4 で、
    // 行は上の空き 4 の下から)。
    press_more(&mut seinas);
    wait_for_taskbar_log_times(&seinas, "opened the list of 2 hidden tasks", 4);
    wait_for_grabs(&seinas, 4);
    // grab は最初の commit より前に届くので、絵が出るのを待ってから動かす(出る前の押下は、外の押下の扱いになる)。
    // 2 行目が選ばれた絵を待ってから押す。右の端の近くには文字が無い。
    seinas.wait_for_screen("the list again", |shot| {
        shot.pixel(MORE_X, border_y) == LIST_BORDER
    });
    let second_row_y = SMALL_TOP - LIST_GAP as usize - (2 * 40 + 2 * 4) + 4 + 40 + 20;
    seinas.pointer(&format!("motion {MORE_X} {second_row_y}"));
    seinas.wait_for_screen("the second row selected", |shot| {
        shot.pixel(390, second_row_y) == LIST_SELECTED
    });
    seinas.pointer("press");
    seinas.pointer("release");
    wait_for_taskbar_log_times(&seinas, "closed the list of hidden tasks", 4);
    wait_for_states(&windows[6], "[activated]");
    // 見えるタスク(1 つ目)を押して前に出すと、「…」の印は消える。
    press_task_small(&mut seinas, 0);
    seinas.wait_for_screen("no mark on the more button", |shot| {
        shot.pixel(MORE_X, mark_y) != HIDDEN_ACTIVE_MARK
    });
}

#[test]
fn the_list_keeps_the_selected_window_when_another_closes() {
    let (mut seinas, _taskbar, mut windows) = many_windows("tn", 8);
    // 見える 1 つ目を前に出す(隠れたタスクに前面のものは無いので、一覧は先頭の行を選んで開く)。
    press_task_small(&mut seinas, 0);
    wait_for_states(&windows[0], "[activated]");
    press_more(&mut seinas);
    wait_for_taskbar_log_times(&seinas, "opened the list of 3 hidden tasks", 1);
    wait_for_grabs(&seinas, 1);
    // 下の矢印キーで、2 行目(7 つ目)を選ぶ。開いている間に 6 つ目(1 行目)が閉じても、選んでいるのは 7 つ目の
    // まま(一覧の中の位置で持つと、8 つ目を選んだことになる)。
    seinas.pointer("key 108 press");
    seinas.pointer("key 108 release");
    // 2 行目が選ばれた絵を待ってから閉じる。待たないと、キーはコンポジタの入力のスレッドを通るので、閉じたことが先に
    // 処理されることがあり、先頭の行に移ってから下へ動いて 8 つ目を選ぶ。一覧は x 80〜399、y 128〜255(3 行)で、
    // 2 行目は y 172〜211。右の端の近くには文字が無い。
    seinas.wait_for_screen("the second row selected", |shot| {
        shot.pixel(390, 190) == seinas_theme::taskbar::LIST_SELECTED
    });
    drop(windows.remove(5));
    wait_for_taskbar_log_times(&seinas, "the list of hidden tasks now has 2 rows", 1);
    seinas.pointer("key 28 press");
    seinas.pointer("key 28 release");
    wait_for_taskbar_log_times(&seinas, "closed the list of hidden tasks", 1);
    wait_for_states(&windows[5], "[activated]");
    // 隠れたタスクが無くなったら、一覧は閉じる(6 つなら全部並ぶ)。
    press_more(&mut seinas);
    wait_for_taskbar_log_times(&seinas, "opened the list of 2 hidden tasks", 1);
    wait_for_grabs(&seinas, 2);
    drop(windows.remove(6));
    wait_for_taskbar_log_times(&seinas, "closed the list of hidden tasks", 2);
}

/// コンポジタが、ポップアップの grab を `count` 回受けるまで待つ(開いた後のキーと押下を、grab の後に届ける)。
#[track_caller]
fn wait_for_grabs(seinas: &Compositor, count: usize) {
    wait_for("the grab of the popup", || {
        (seinas.log().matches("a popup took a grab").count() >= count).then_some(())
    });
}

/// `window` に、状態の並びが `states` の configure が届くまで読む。
#[track_caller]
fn wait_for_states(window: &TestClient, states: &str) {
    while window.next_configure_states(states) != states {}
}

/// 400x300 の画面で、見えるタスク `index` を押して離す。
fn press_task_small(seinas: &mut Compositor, index: usize) {
    seinas.pointer(&format!(
        "motion {} {}",
        26 + (index + 1) * 36 + 18,
        SMALL_TOP + TASKBAR / 2
    ));
    seinas.pointer("press");
    seinas.pointer("release");
}

/// トーチのメニューに出す `.desktop` を、作業用の置き場 `dir` の下の `share/applications/` に作り、その `share` を返す。
/// 起こせるもの(テスト用のクライアントのウィンドウ)、その場で失敗するもの(無いプログラム)、一覧から外すもの
/// (引用していないシェルの記号)の 3 つ。名前の順は、Broken → Launched。
#[track_caller]
fn menu_apps(dir: &std::path::Path) -> std::path::PathBuf {
    let share = dir.join("share");
    let applications = share.join("applications");
    fs::create_dir_all(&applications).expect("create applications");
    let client = common::workspace_bin("seinas-test-clients", "test-client");
    let write = |name: &str, text: String| {
        fs::write(applications.join(name), text).expect("write a .desktop file");
    };
    write(
        "launched.desktop",
        format!(
            "[Desktop Entry]\nType=Application\nName=Launched\nExec=\"{}\" window --title Launched\n",
            client.display()
        ),
    );
    write(
        "broken.desktop",
        "[Desktop Entry]\nType=Application\nName=Broken\nExec=/no/such/program\n".to_owned(),
    );
    write(
        "shell.desktop",
        "[Desktop Entry]\nType=Application\nName=Shell\nExec=a | b\n".to_owned(),
    );
    share
}

/// タスクバーを、トーチのメニューのアプリの置き場 `share` で起こす。
#[track_caller]
fn start_taskbar_with_apps(seinas: &Compositor, share: &std::path::Path) -> common::Running {
    let dir = seinas.config_dir();
    let log = fs::File::create(dir.join("taskbar.log")).expect("create the taskbar log");
    common::Running(
        common::child_command(common::workspace_bin("seinas-taskbar", "seinas-taskbar"))
            .args(["--utc-offset", "+00:00", "--fonts"])
            .arg(common::font_dir())
            .env("WAYLAND_DISPLAY", seinas.shell_socket())
            .env_remove("SEINAS_FONTS")
            .env_remove("TZ")
            .env_remove("LANG")
            .env_remove("LC_ALL")
            .env_remove("LC_MESSAGES")
            .env("XDG_CONFIG_HOME", dir)
            .env("XDG_DATA_HOME", dir.join("no-data"))
            .env("XDG_DATA_DIRS", share)
            .env("HOME", dir)
            .stderr(log)
            .spawn()
            .expect("start seinas-taskbar"),
    )
}

/// トーチ(タスクが 1 つのとき)を押して離す。
fn press_torch(seinas: &mut Compositor) {
    seinas.pointer(&format!("motion {} {}", center(1, 0), TOP + TASKBAR / 2));
    seinas.pointer("press");
    seinas.pointer("release");
}

#[test]
fn torch_menu_starts_an_app_and_closes() {
    let mut seinas = Compositor::start_with_input("to");
    let share = menu_apps(seinas.config_dir());
    let _taskbar = start_taskbar_with_apps(&seinas, &share);
    let window = seinas.connect_test_client(&["window", "--keyboard", "--title", "before"]);
    window.wait_for_line("window: drawn");
    window.wait_for_line("window: keyboard enter");
    // 一覧から外したもの(引用していない |)は、理由を 1 行出す。アプリは 2 つ。
    open_torch_menu(&mut seinas, 1);
    wait_for_taskbar_log(&seinas, "opened the torch menu of 2 applications");
    assert!(
        seinas
            .taskbar_log()
            .contains("shell.desktop is not used: the character '|' needs quoting"),
        "{}",
        seinas.taskbar_log()
    );
    // 開いている間は、キーボードのフォーカスがメニューへ移る(ポップアップの grab)。
    window.wait_for_line("window: keyboard leave");
    // 先頭の Broken は、その場で失敗する。閉じずに、理由を出す。
    seinas.pointer("key 28 press");
    seinas.pointer("key 28 release");
    wait_for_taskbar_log(
        &seinas,
        "cannot start Broken (broken.desktop): /no/such/program: ",
    );
    assert!(!seinas.taskbar_log().contains("closed the torch menu"));
    // 下の Launched を Enter で起こすと、閉じて、テスト用のクライアントのウィンドウが出る。
    seinas.pointer("key 108 press");
    seinas.pointer("key 108 release");
    seinas.pointer("key 28 press");
    seinas.pointer("key 28 release");
    wait_for_taskbar_log(&seinas, "started Launched (launched.desktop) as pid ");
    wait_for_taskbar_log(&seinas, "closed the torch menu");
    wait_for("the launched window", || {
        (seinas.log().matches("new toplevel").count() >= 2).then_some(())
    });
}

/// トーチのメニューを開き、コンポジタがポップアップの grab を受けるまで待つ(`count` 回目)。
#[track_caller]
fn open_torch_menu(seinas: &mut Compositor, count: usize) {
    press_torch(seinas);
    wait_for("the grab of the torch menu", || {
        (seinas.log().matches("a popup took a grab").count() >= count).then_some(())
    });
}

/// タスクバーのログに `line` が `count` 回出るまで待つ。
#[track_caller]
fn wait_for_taskbar_count(seinas: &Compositor, line: &str, count: usize) {
    wait_for(line, || {
        (seinas.taskbar_log().matches(line).count() >= count).then_some(())
    });
}

#[test]
fn torch_menu_closes_with_esc_or_a_press_outside_and_gives_the_focus_back() {
    let mut seinas = Compositor::start_with_input("tp");
    let share = menu_apps(seinas.config_dir());
    let _taskbar = start_taskbar_with_apps(&seinas, &share);
    let window = seinas.connect_test_client(&["window", "--keyboard", "--pointer"]);
    window.wait_for_line("window: drawn");
    window.wait_for_line("window: keyboard enter");
    // 開いている間は、キーボードのフォーカスがメニューへ移り、トーチは押しているときの地(光る範囲の左の端の近く)。
    open_torch_menu(&mut seinas, 1);
    window.wait_for_line("window: keyboard leave");
    seinas.wait_for_screen("the torch while the menu is open", |shot| {
        shot.pixel(center(1, 0) - 16, TOP + 4) == seinas_theme::taskbar::PRESSED
    });
    // Esc で閉じると、開く前のウィンドウへキーボードのフォーカスが戻る。
    seinas.pointer("key 1 press");
    seinas.pointer("key 1 release");
    wait_for_taskbar_count(&seinas, "closed the torch menu", 1);
    // Esc を離す前に閉じると、`window: keyboard enter keys 1` の形で戻る。
    while !window
        .next_line("the focus back")
        .starts_with("window: keyboard enter")
    {}
    // 外(ウィンドウの上)を押すと閉じる(コンポジタが閉じる)。その押下は、ウィンドウへ渡らない。
    open_torch_menu(&mut seinas, 2);
    window.wait_for_line("window: keyboard leave");
    seinas.pointer("motion 100 100");
    seinas.pointer("press");
    seinas.pointer("release");
    wait_for_taskbar_count(&seinas, "closed the torch menu", 2);
    window.wait_for_line("window: keyboard enter");
    let lines = window.lines_within(std::time::Duration::from_millis(300));
    assert!(
        !lines
            .iter()
            .any(|l| l.starts_with("window: pointer button")),
        "{lines:?}"
    );
    // トーチをもう一度押しても閉じる。
    open_torch_menu(&mut seinas, 3);
    press_torch(&mut seinas);
    wait_for_taskbar_count(&seinas, "closed the torch menu", 3);
}
