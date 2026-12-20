//! 画面に見えないウィンドウの飾りの絵を持たないことと、少しでも見える所は描くことを確かめる。
//!
//! 決まり(`docs/window-placement.md` の「見えないウィンドウ」):ウィンドウを描かず、飾りの絵も捨てるのは、次のときだけ。
//! 迷う形は、描く側に倒す。
//! - 最小化している。
//! - 描く所の全部(影と、ウィンドウの幾何の外へ出ている面も含む)が、画面の外にある(`src/hidden.rs` のユニットテスト)。
//! - 同じく全部が、手前の 1 つのウィンドウの、不透明な所に隠れる。
//!
//! 持っている絵の数は、テスト用の入力インターフェースの `pictures` の行で見る。

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::{bar_color, wait_for, Compositor, Shot, TestClient, ACTIVE_BAR, BACKGROUND, BAR};

/// 後ろになるウィンドウの色(橙。`window` の既定)と、手前のウィンドウの色(`windows` の既定)。
const BEHIND: [u8; 3] = [0xff, 0x80, 0x00];
const FRONT: [u8; 3] = [0x00, 0xc0, 0xc0];
/// `--margin` の縁の色と、ポップアップの色。
const MARGIN: [u8; 3] = [0x50, 0x50, 0x50];
const POPUP: [u8; 3] = [0x80, 0x00, 0xff];
/// 2 つ目のウィンドウの外枠の左上。
const STEP: usize = 32;

/// 持っているタイトルバーの絵が `count` 個になるまで待つ。
#[track_caller]
fn wait_for_pictures(seinas: &mut Compositor, count: usize) {
    // 問い合わせの番号は、使い回さない(前の問い合わせの答えを、ログから読まないように)。
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    wait_for(&format!("{count} title bar pictures"), || {
        let asked = NEXT.fetch_add(1, Ordering::Relaxed);
        seinas.pointer(&format!("pictures {asked}."));
        let prefix = format!("test input pictures {asked}.: ");
        let answer = wait_for("the number of pictures", || {
            let log = seinas.log();
            let (number, _) = log.split_once(&prefix)?.1.split_once('\n')?;
            Some(number.trim().to_owned())
        });
        (answer == count.to_string()).then_some(())
    });
}

/// 大きいウィンドウ(1 つ目。左上)と、その中に収まる小さいウィンドウ(2 つ目)を出し、大きいほうを手前へ移す。
/// 小さいほうには、移す前に `before` を送る。
struct Scene {
    seinas: Compositor,
    _front: TestClient,
    _behind: TestClient,
    _list: TestClient,
}

#[track_caller]
fn scene(name: &str, front: &[&str], behind: &[&str], before: Option<(&str, &str)>) -> Scene {
    let mut seinas = Compositor::start_with_input(name);
    let mut front =
        seinas.connect_test_client(&[&["windows", "--size", "300x200"], front].concat());
    front.wait_for_line("windows: ready");
    front.send_line("open 1");
    front.wait_for_line("windows: 1 server-side");
    wait_for_pictures(&mut seinas, 1);
    let mut behind = seinas
        .connect_test_client(&[&["window", "--size", "60x60", "--title", "奥"], behind].concat());
    behind.wait_for_line("window: drawn");
    if let Some((line, answer)) = before {
        behind.send_line(line);
        behind.wait_for_line(answer);
    }
    wait_for_pictures(&mut seinas, 2);
    let mut list = seinas.connect_shell_client(&["toplevels"]);
    list.wait_for_line("toplevels: ready");
    list.send_line("activate 1");
    list.wait_for_line("toplevels: synced");
    seinas.wait_for_screen("the large window in front", |shot| {
        bar_color(shot, 0, 0, 300) == Some(ACTIVE_BAR)
    });
    Scene {
        seinas,
        _front: front,
        _behind: behind,
        _list: list,
    }
}

/// 小さいウィンドウのコンテンツの中の点。
fn behind_at(shot: &Shot) -> [u8; 3] {
    shot.pixel(STEP + 30, STEP + BAR + 30)
}

#[test]
fn a_window_behind_one_opaque_window_keeps_no_picture() {
    let mut scene = scene("hw-opaque", &[], &[], None);
    wait_for_pictures(&mut scene.seinas, 1);
    assert_eq!(behind_at(&scene.seinas.shot()), FRONT);
}

/// 影か、角の丸みの分だけでも見えるなら、描く。手前のウィンドウの外枠は (0, 0) から (300, 236) で、不透明なのは、丸い角の
/// 7 行を除いた所。奥のウィンドウの外枠は (32, 32) からで、影の届く幅として 15 ピクセルを見る。
#[test]
fn a_window_whose_shadow_may_show_is_still_drawn() {
    for (size, pictures) in [
        // 右の端:32 + 253 + 15 = 300 で隠れ、もう 1 ピクセルで見えるものとして扱う。
        ("253x60", 1),
        ("254x60", 2),
        // 下の端:32 + 36 + 146 + 15 = 229(236 - 7)で隠れ、もう 1 ピクセルで見えるものとして扱う。
        ("60x146", 1),
        ("60x147", 2),
    ] {
        let name = format!("hw-shadow-{size}");
        let mut scene = scene(&name, &[], &["--size", size], None);
        wait_for_pictures(&mut scene.seinas, pictures);
    }
}

#[test]
fn a_window_behind_a_translucent_window_is_still_drawn() {
    let mut scene = scene("hw-alpha", &["--alpha", "80"], &[], None);
    wait_for_pictures(&mut scene.seinas, 2);
    let shot = scene.seinas.shot();
    // 橙が透けて見える(何も無い所に重ねた色とは違う)。
    assert_ne!(behind_at(&shot), shot.pixel(250, 200));
    assert!(behind_at(&shot)[0] > 0x60, "{:?}", behind_at(&shot));
}

#[test]
fn what_sticks_out_of_the_window_geometry_is_still_drawn() {
    // 縁(ウィンドウの幾何の外)が、手前のウィンドウの右と下へ出る。
    let mut out = scene("hw-out", &[], &["--margin", "250"], None);
    wait_for_pictures(&mut out.seinas, 2);
    let shot = out.seinas.shot();
    assert_eq!(shot.pixel(330, 100), MARGIN);
    assert_eq!(behind_at(&shot), FRONT);
    // 縁も収まれば、隠れる。
    let mut inside = scene("hw-in", &[], &["--margin", "20"], None);
    wait_for_pictures(&mut inside.seinas, 1);
    assert_eq!(inside.seinas.shot().pixel(330, 100), BACKGROUND);
}

#[test]
fn a_popup_of_a_hidden_window_is_still_drawn_where_it_sticks_out() {
    let popup = ("popup 290 10 40 40", "window: popup 1 drawn 40x40");
    let mut scene = scene("hw-popup", &[], &[], Some(popup));
    wait_for_pictures(&mut scene.seinas, 1);
    // ポップアップの左上は、コンテンツの左上(32, 68)から (290, 10) と、その 1x1 の右下。
    let shot = scene.seinas.shot();
    assert_eq!(shot.pixel(STEP + 290 + 20, STEP + BAR + 10 + 20), POPUP);
    assert_eq!(behind_at(&shot), FRONT);
}

/// 最大化したウィンドウの後ろと、最小化したウィンドウの絵は持たず、見えるようになれば、前と同じ画面に戻る。
#[test]
fn pictures_are_dropped_while_hidden_and_the_screen_comes_back_the_same() {
    let mut seinas = Compositor::start_with_input("hw-back");
    let mut list = seinas.connect_shell_client(&["toplevels"]);
    list.wait_for_line("toplevels: ready");
    let back = seinas.connect_test_client(&["window", "--title", "奥"]);
    back.wait_for_line("window: drawn");
    let mut front = seinas.connect_test_client(&[
        "window",
        "--title",
        "手前",
        "--color",
        "00a0ff",
        "--follow-size",
    ]);
    front.wait_for_line("window: drawn");
    wait_for_pictures(&mut seinas, 2);
    let before = seinas.wait_for_shot("both windows", |shot| {
        bar_color(shot, STEP, STEP, 200) == Some(ACTIVE_BAR) && shot.pixel(5, 100) == BEHIND
    });

    front.send_line("maximize");
    wait_for_pictures(&mut seinas, 1);
    front.send_line("unmaximize");
    wait_for_pictures(&mut seinas, 2);
    seinas.wait_for_screen("the same screen after unmaximizing", |shot| {
        same(shot, &before)
    });

    // 全部を最小化すると、1 つも持たない。奥、手前の順に戻すと、重なりも元どおりになる。
    list.send_line("minimize 1");
    wait_for_pictures(&mut seinas, 1);
    list.send_line("minimize 2");
    wait_for_pictures(&mut seinas, 0);
    list.send_line("activate 1");
    wait_for_pictures(&mut seinas, 1);
    list.send_line("activate 2");
    wait_for_pictures(&mut seinas, 2);
    seinas.wait_for_screen("the same screen after restoring both", |shot| {
        same(shot, &before)
    });
}

fn same(a: &Shot, b: &Shot) -> bool {
    (a.width, a.height) == (b.width, b.height)
        && (0..a.height).all(|y| (0..a.width).all(|x| a.pixel(x, y) == b.pixel(x, y)))
}
