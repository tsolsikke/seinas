//! ウィンドウの数の上限と、飾りの絵のメモリーを、テスト用のクライアントの出力・画面・コンポジタのログで確かめる。
//!
//! 決まり(`docs/window-placement.md` の「ウィンドウの上限」):
//! - クライアントごとに、飾りを Seinas が描くウィンドウは 256 個まで。257 個目からの装飾の取り決めには、client_side と
//!   答える(ウィンドウは使える。タイトルバーは無いが、修飾キーとドラッグで動かせる)。
//! - 消されていない xdg_toplevel が 1024 個を越えたら、接続を切る(クライアントには、接続が閉じたとだけ見える)。
//! - どちらの数も、ウィンドウを消すと戻る。
//! - 飾りの絵は、ウィンドウの幅と高さに比例して大きくならない。

mod common;

use common::{bar_color, wait_for, Compositor, Shot, TestClient, ACTIVE_BAR, BACKGROUND};

/// `windows` のクライアントの、コンテンツの色(既定の色)。
const COLOR: [u8; 3] = [0x00, 0xc0, 0xc0];

#[track_caller]
fn connect(seinas: &Compositor, args: &[&str]) -> TestClient {
    let client = seinas.connect_test_client(&[&["windows"], args].concat());
    client.wait_for_line("windows: ready");
    client
}

/// `client` に `commands` と sync を送り、`windows: synced` までに届いた行。
#[track_caller]
fn lines_after(client: &mut TestClient, commands: &[&str]) -> Vec<String> {
    for command in commands {
        client.send_line(command);
    }
    client.send_line("sync");
    let mut lines = Vec::new();
    loop {
        let line = client.next_line("windows: synced");
        if line == "windows: synced" {
            return lines;
        }
        lines.push(line);
    }
}

/// ウィンドウ `number` に届いた、いちばん新しい装飾の答え。
fn mode(lines: &[String], number: usize) -> Option<&str> {
    let prefix = format!("windows: {number} ");
    lines
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix(&prefix))
}

#[test]
fn the_257th_decorated_window_of_a_client_is_answered_with_client_side() {
    let seinas = Compositor::start("wl-decorated");
    let mut client = connect(&seinas, &["--size", "20x20"]);
    // 装飾を取り決めないウィンドウ(1〜5)は、数えない。
    let lines = lines_after(&mut client, &["open-plain 5", "open 257"]);
    for number in [6, 133, 5 + 256] {
        assert_eq!(mode(&lines, number), Some("server-side"), "{number}");
    }
    assert_eq!(mode(&lines, 5 + 257), Some("client-side"));
    // もう一度求めても、空きが無ければ同じ。描くと答えたウィンドウは、求め直しても描くまま。
    let lines = lines_after(&mut client, &["ask 262", "ask 6"]);
    assert_ne!(mode(&lines, 262), Some("server-side"), "{lines:?}");
    assert_ne!(mode(&lines, 6), Some("client-side"), "{lines:?}");
    // 数は、クライアントごと。
    let other = seinas.connect_test_client(&["window", "--decoration"]);
    other.wait_for_line("window: decoration server-side");
    // 1 つ消すと空きができ、求め直せば描く。
    let lines = lines_after(&mut client, &["destroy 6 6", "ask 262"]);
    assert_eq!(mode(&lines, 262), Some("server-side"), "{lines:?}");
}

#[test]
fn a_client_with_more_than_1024_windows_is_disconnected_and_destroying_brings_the_count_back() {
    let mut seinas = Compositor::start("wl-force");
    let mut client = connect(&seinas, &["--size", "20x20"]);
    // 装飾の有無は問わない。1024 個までは切られず、100 個を消せば、もう 100 個を出せる。
    let commands = [
        "open 10",
        "open-plain 1014",
        "destroy 1 100",
        "open-plain 100",
    ];
    let lines = lines_after(&mut client, &commands);
    assert!(
        lines.iter().all(|line| !line.contains("protocol error")),
        "{lines:?}"
    );
    // もう 1 つで 1025 個になり、接続を切られる。
    client.send_line("open-plain 1");
    wait_for("the client to be disconnected", || {
        (!client.process.is_running()).then_some(())
    });
    let log = seinas.log();
    assert!(
        log.contains("more than 1024 xdg_toplevel objects that are not destroyed"),
        "{log}"
    );
    // ほかのクライアントは使え、コンポジタは動き続ける。
    let other = seinas.connect_test_client(&["window"]);
    other.wait_for_line("window: drawn");
    assert!(seinas.process.is_running());
}

/// 画面の中の、色 `COLOR` のピクセルを囲む矩形(左、上、幅、高さ)。
fn colored(shot: &Shot) -> Option<[usize; 4]> {
    let mut found: Option<[usize; 4]> = None;
    for y in 0..shot.height {
        for x in (0..shot.width).filter(|&x| shot.pixel(x, y) == COLOR) {
            found = Some(match found {
                Some([l, t, r, b]) => [l.min(x), t.min(y), r.max(x), b.max(y)],
                None => [x, y, x, y],
            });
        }
    }
    found.map(|[l, t, r, b]| [l, t, r - l + 1, b - t + 1])
}

#[test]
fn a_window_over_the_limit_has_no_title_bar_and_can_be_moved_with_alt_and_drag() {
    let mut seinas = Compositor::start_with_input("wl-move");
    let mut client = connect(&seinas, &["--size", "100x60"]);
    lines_after(&mut client, &["open 257", "destroy 1 256"]);
    // 残った 257 個目は、コンテンツだけ(タイトルバーも、角の丸みも、枠も、影も無い)。
    let mut at = [0; 2];
    let shot = seinas.wait_for_shot("only the window over the limit", |shot| {
        colored(shot).is_some_and(|[_, _, w, h]| (w, h) == (100, 60))
    });
    if let Some([x, y, _, _]) = colored(&shot) {
        at = [x, y];
    }
    let [x, y] = at;
    for (px, py) in (0..shot.width).flat_map(|px| (0..shot.height).map(move |py| (px, py))) {
        let inside = (x..x + 100).contains(&px) && (y..y + 60).contains(&py);
        let expected = if inside { COLOR } else { BACKGROUND };
        assert_eq!(shot.pixel(px, py), expected, "({px}, {py})");
    }
    seinas.pointer("key 56 press");
    seinas.pointer(&format!("motion {} {}", x + 50, y + 30));
    seinas.pointer("press");
    seinas.pointer(&format!("motion {} {}", x + 110, y + 70));
    seinas.pointer("release");
    seinas.pointer("key 56 release");
    seinas.wait_for_screen("the window moved by (60, 40)", |shot| {
        colored(shot) == Some([x + 60, y + 40, 100, 60])
    });
}

/// コンポジタの、いま使っている物理メモリー(/proc の VmRSS。KiB)。
fn resident_kib(seinas: &Compositor) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{}/status", seinas.process.0.id()))
        .expect("the compositor's status");
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
        .expect("VmRSS")
}

/// とても広いウィンドウと、とても高いウィンドウ。飾りの絵を、ウィンドウの大きさで作っていたときは、100 個で約 900 MB と
/// 約 450 MB になった。
#[test]
fn wide_and_tall_windows_do_not_take_memory_in_proportion_to_their_size() {
    for size in ["16384x1", "1x16384"] {
        let seinas = Compositor::start("wl-memory");
        let first = seinas.connect_test_client(&["window", "--size", "300x200"]);
        first.wait_for_line("window: drawn");
        let before = resident_kib(&seinas);
        let mut client = connect(&seinas, &["--size", size]);
        lines_after(&mut client, &["open 100"]);
        // 全部を描いた後で見る。
        let last = seinas.connect_test_client(&["window"]);
        last.wait_for_line("window: drawn");
        let grown = resident_kib(&seinas).saturating_sub(before);
        println!("100 decorated windows of {size}: the compositor grew by {grown} KiB");
        assert!(grown < 64 * 1024, "{size}: {grown} KiB");
    }
}

/// 出力より広いウィンドウでも、タイトルバーは端から端まで続き、右へ動かせば見える左の端も、元のとおりに描く。
#[test]
fn the_title_bar_of_a_window_wider_than_the_output_has_no_gap() {
    let seinas = Compositor::start("wl-wide");
    let window = seinas.connect_test_client(&["window", "--size", "3000x100"]);
    window.wait_for_line("window: drawn");
    seinas.wait_for_screen("the title bar across the output", |shot| {
        bar_color(shot, 0, 0, shot.width) == Some(ACTIVE_BAR)
            && (8..shot.width).all(|x| shot.pixel(x, 1) == ACTIVE_BAR)
    });
}
