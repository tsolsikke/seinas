//! クライアントが決めるウィンドウの幾何(xdg_surface.set_window_geometry)の大きさの扱いを、テスト用のクライアントの
//! 出力・ピクセル・コンポジタのメモリーで確かめる。
//!
//! 決まり(`docs/window-placement.md` の「ウィンドウの幾何」):
//! - 幅か高さが 0 以下なら、xdg_surface の invalid_size のエラーで断る(仕様。そのクライアントだけが切られる)。
//! - 仕様では正しい大きさでも、面と subsurface を合わせた外接矩形に収め(仕様の effective window geometry)、さらに
//!   幅と高さを上限(16384)で抑える。コンポジタは落ちず、飾りの絵も大きくならない。
//!
//! テスト用のクライアント(`test-client window`)は、標準入力の `geometry X Y W H` の行で、値をそのまま送る。

mod common;

use common::{bar_color, Compositor, TestClient, ACTIVE_BAR, AROUND, BACKGROUND, BAR};

#[track_caller]
fn connect(seinas: &Compositor, args: &[&str]) -> TestClient {
    let client = seinas.connect_test_client(&[&["window"], args].concat());
    client.wait_for_line("window: drawn");
    client
}

/// 届いた行のうち、`prefix` で始まる最初の行。ほかの行は読み飛ばす。
#[track_caller]
fn next_line_starting(client: &TestClient, prefix: &str) -> String {
    loop {
        let line = client.next_line(prefix);
        if line.starts_with(prefix) {
            return line;
        }
    }
}

/// コンポジタが、ほかのクライアントの頼みに答えるか(答えなければ、待ちの上限で落ちる)。
#[track_caller]
fn answers(client: &mut TestClient) {
    client.send_line("sync");
    client.wait_for_line("window: synced");
}

/// コンポジタの、いま使っている物理メモリー(/proc の VmRSS。KiB)。
#[track_caller]
fn resident_kib(seinas: &Compositor) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{}/status", seinas.process.0.id()))
        .expect("the compositor's status");
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
        .expect("VmRSS")
}

#[test]
fn a_window_geometry_with_a_size_of_0_or_less_is_refused() {
    for (name, geometry) in [
        ("geometry-zero-width", "0 0 0 10"),
        ("geometry-negative-height", "0 0 10 -1"),
    ] {
        let seinas = Compositor::start(name);
        let mut other = connect(&seinas, &[]);
        let mut client = connect(&seinas, &["--size", "300x200"]);
        client.send_line(&format!("geometry {geometry}"));
        // xdg_surface は、テスト用のクライアントの 8 番。invalid_size は 5。
        let error = next_line_starting(&client, "window: protocol error ");
        assert!(
            error.starts_with("window: protocol error object 8, code 5, "),
            "{geometry}: {error}"
        );
        answers(&mut other);
    }
}

/// 面(300x200)より大きなウィンドウの幾何は、面に収める。タイトルバーは面の幅(300)で、その右は背景のまま。
/// 前は、幅を掛けた所で overflow の panic になるか(幅 100000000 など)、とても大きな飾りの絵を作った(幅 1000000)。
#[test]
fn a_window_geometry_larger_than_the_surface_is_kept_within_it() {
    for width in [100_000_000, 120_000_000, i32::MAX, 1_000_000] {
        let mut seinas = Compositor::start(&format!("geometry-{width}"));
        // 外枠の左上が (0, 0) に出るよう、ウィンドウはこれ 1 つにする。止まるか落ちれば、この sync も返らない。
        let mut client = connect(&seinas, &["--decoration", "--size", "300x200"]);
        client.send_line(&format!("geometry 0 0 {width} 150"));
        answers(&mut client);
        seinas.wait_for_screen(
            &format!("a title bar 300 wide (geometry {width}x150)"),
            |shot| {
                bar_color(shot, 0, 0, 300) == Some(ACTIVE_BAR)
                    && shot.pixel(300 + AROUND + 20, BAR / 2) == BACKGROUND
            },
        );
        assert!(seinas.process.is_running(), "geometry {width}x150");
    }
}

/// 面そのものがとても広い(1000000x1 のバッファー)ときも、コンテンツの幅を上限で抑えるので、飾りの絵は大きく
/// ならない。前は、タイトルバーだけで 1000000×36×4 バイト(約 137 MiB)を作った。
#[test]
fn a_very_wide_surface_does_not_make_a_huge_decoration() {
    let seinas = Compositor::start("geometry-wide-surface");
    let mut other = connect(&seinas, &[]);
    answers(&mut other);
    let before = resident_kib(&seinas);
    let mut client = connect(&seinas, &["--decoration", "--size", "1000000x1"]);
    answers(&mut client);
    answers(&mut other);
    let grown = resident_kib(&seinas).saturating_sub(before);
    // 上限(16384)のタイトルバーは約 2.3 MiB。面のバッファー(約 3.8 MiB)の扱いも含め、32 MiB に収まる。
    assert!(grown < 32 * 1024, "the compositor grew by {grown} KiB");
}
