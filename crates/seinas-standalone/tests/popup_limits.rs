//! ポップアップの深さと数の上限を、テスト用のクライアントの出力とコンポジタのログで確かめる。
//!
//! 決まり(`docs/window-placement.md` の「ポップアップの上限」):
//! - 深さは 32 段まで(根のウィンドウか layer surface の直下が 1 段目)。33 段目からと、拒んだポップアップや消えた
//!   ポップアップを親にしたものは、親につながず、popup_done を送る(接続は切らない)。
//! - クライアントごとの、消されていない xdg_popup が 256 を越えたら、新しいポップアップは表示せず popup_done。
//!   1024 を越えたら、接続を切る(クライアントには、接続が閉じたとだけ見える)。数は destroy で戻る。
//! - 役割のオブジェクトが生きている xdg_surface への get_popup は xdg_surface の already_constructed、子のポップアップ
//!   が残る xdg_popup の destroy は xdg_wm_base の not_the_topmost_popup(子の wl_surface が先に消えていても)。
//! - xdg_surface が生きている wl_surface への 2 つ目の get_xdg_surface は、xdg_wm_base の role(2 つ目の xdg_surface
//!   から、ポップアップを別の連なりの上へ付け直したり、xdg_toplevel をもう 1 つ作ったりできないように)。
//! - どの場合も、コンポジタは止まらず、ほかのクライアントに答える。
//!
//! テスト用のクライアント(`test-client window`・`layer`)は、標準入力の `popup-chain N`・`popup-fan N`・
//! `popup-destroy N`・`popup-again N`・`popup-surface-destroy N`・`popup-reparent N M` の行で、ポップアップを作る
//! (`crates/seinas-test-clients/src/wire.rs`)。`toplevel-again` の行は、ウィンドウの面に 2 つ目の xdg_toplevel を頼む。

mod common;

use std::time::{Duration, Instant};

use common::{wait_for, Compositor, TestClient};

#[track_caller]
fn window(seinas: &Compositor, args: &[&str]) -> TestClient {
    let client = seinas.connect_test_client(&[&["window"], args].concat());
    client.wait_for_line("window: drawn");
    client
}

/// `client`(ウィンドウ)に sync を送り、`window: synced` までに届いた行(それまでの頼みの結果)。
#[track_caller]
fn lines_until_synced(client: &mut TestClient) -> Vec<String> {
    lines_until(client, "window: synced")
}

/// `client` に sync を送り、`synced` の行までに届いた行。
#[track_caller]
fn lines_until(client: &mut TestClient, synced: &str) -> Vec<String> {
    client.send_line("sync");
    let mut lines = Vec::new();
    loop {
        let line = client.next_line(synced);
        if line == synced {
            return lines;
        }
        lines.push(line);
    }
}

/// ほかのクライアントが答えるまでの時間(コンポジタが止まっていれば、待ちの上限で落ちる)。
#[track_caller]
fn answers(client: &mut TestClient) -> Duration {
    let started = Instant::now();
    client.send_line("sync");
    client.wait_for_line("window: synced");
    started.elapsed()
}

/// ポップアップ `n` に configure が届いたか、popup_done が届いたか。
fn shown(lines: &[String], n: usize) -> (bool, bool) {
    let configure = format!("window: popup {n} configure ");
    let done = format!("window: popup {n} done");
    (
        lines.iter().any(|line| line.starts_with(&configure)),
        lines.contains(&done),
    )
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

#[test]
fn popups_up_to_32_deep_are_shown_and_deeper_ones_get_popup_done() {
    let seinas = Compositor::start("pl-depth");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &[]);
    // 33 段目は深すぎ、34 段目は拒んだポップアップの子。
    client.send_line("popup-chain 34");
    let lines = lines_until_synced(&mut client);
    for n in 1..=32 {
        assert_eq!(shown(&lines, n), (true, false), "popup {n}: {lines:?}");
    }
    for n in [33, 34] {
        assert_eq!(shown(&lines, n), (false, true), "popup {n}: {lines:?}");
    }
    // 接続は切れていない。
    assert!(lines
        .iter()
        .all(|line| !line.starts_with("window: protocol error")));
    lines_until_synced(&mut client);
    answers(&mut other);
}

#[test]
fn the_depth_of_layer_surface_popups_counts_from_the_layer_surface() {
    let seinas = Compositor::start("pl-layer");
    let mut other = window(&seinas, &[]);
    let mut panel = seinas.connect_shell_client(&[
        "layer",
        "--layer",
        "top",
        "--anchor",
        "bottom,left,right",
        "--size",
        "0x40",
    ]);
    panel.wait_for_line("layer: drawn");
    // 1 段目は、親を null にして作り、zwlr_layer_surface_v1.get_popup で親を後から付ける。
    panel.send_line("popup-chain 33");
    let lines = lines_until(&mut panel, "layer: synced");
    for n in 1..=32 {
        assert_eq!(shown(&lines, n), (true, false), "popup {n}: {lines:?}");
    }
    assert_eq!(shown(&lines, 33), (false, true), "{lines:?}");
    answers(&mut other);
}

#[test]
fn a_popup_under_a_destroyed_popup_gets_popup_done() {
    let seinas = Compositor::start("pl-gone");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &[]);
    // 1 つ目の xdg_popup だけを消し(xdg_surface は残る)、それを親にして 2 つ目を作る。
    client.send_line("popup 2 2 10 10");
    client.send_line("popup-destroy 1");
    client.send_line("popup 2 2 10 10 child");
    let lines = lines_until_synced(&mut client);
    assert_eq!(shown(&lines, 2), (false, true), "{lines:?}");
    assert!(lines
        .iter()
        .all(|line| !line.starts_with("window: protocol error")));
    answers(&mut other);
}

#[test]
fn up_to_256_popups_of_a_client_are_shown_and_more_get_popup_done() {
    let seinas = Compositor::start("pl-count");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &[]);
    client.send_line("popup-fan 257");
    let lines = lines_until_synced(&mut client);
    for n in [1, 128, 256] {
        assert_eq!(shown(&lines, n), (true, false), "popup {n}");
    }
    assert_eq!(shown(&lines, 257), (false, true));
    answers(&mut other);
}

#[test]
fn a_client_with_more_than_1024_popups_is_disconnected_and_destroying_brings_the_count_back() {
    let mut seinas = Compositor::start("pl-force");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &["--keep-done-popups"]);
    let before = resident_kib(&seinas);
    // 1024 個(消さない)までは、切られない。257 個目からは popup_done。
    client.send_line("popup-fan 1024");
    let lines = lines_until_synced(&mut client);
    assert_eq!(shown(&lines, 256), (true, false));
    assert_eq!(shown(&lines, 1024), (false, true));
    let grown = resident_kib(&seinas).saturating_sub(before);
    let latency = answers(&mut other);
    println!("1024 popups not destroyed: the compositor grew by {grown} KiB; another client answered in {latency:?}");
    // 100 個を消すと、数が戻り、もう 100 個を作っても切られない。
    for n in 1..=100 {
        client.send_line(&format!("popup-close {n}"));
    }
    client.send_line("popup-fan 100");
    let lines = lines_until_synced(&mut client);
    assert!(lines
        .iter()
        .all(|line| !line.starts_with("window: protocol error")));
    // もう 1 つで 1025 個になり、接続を切られる。
    client.send_line("popup-fan 1");
    wait_for("the client to be disconnected", || {
        (!client.process.is_running()).then_some(())
    });
    assert!(
        seinas
            .log()
            .contains("more than 1024 xdg_popup objects that are not destroyed"),
        "{}",
        seinas.log()
    );
    answers(&mut other);
    assert!(seinas.process.is_running());
}

/// クライアントが protocol error で切られるのを待ち、コンポジタのログの、切った理由の行を返す(クライアントは、エラーを
/// 読む前に、送るのに失敗して終わることがあるので、クライアントの出力ではなく、ログで見る)。
#[track_caller]
fn disconnected_for(seinas: &Compositor, client: &mut TestClient, message: &str) -> String {
    wait_for("the client to be disconnected", || {
        (!client.process.is_running()).then_some(())
    });
    let log = seinas.log();
    log.lines()
        .find(|line| {
            line.contains("a client disconnected: ProtocolError") && line.contains(message)
        })
        .unwrap_or_else(|| panic!("no disconnection for {message:?}:\n{log}"))
        .to_owned()
}

#[test]
fn a_second_popup_on_an_xdg_surface_is_refused_with_already_constructed() {
    let seinas = Compositor::start("pl-again");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &[]);
    client.send_line("popup 2 2 10 10");
    client.send_line("popup-again 1");
    let line = disconnected_for(&seinas, &mut client, "already has a role object");
    // xdg_surface.error.already_constructed は 2。
    assert!(
        line.contains("code: 2,") && line.contains("object_interface: \"xdg_surface\""),
        "{line}"
    );
    answers(&mut other);
}

#[test]
fn destroying_a_popup_before_its_child_is_refused_with_not_the_topmost_popup() {
    let seinas = Compositor::start("pl-order");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &[]);
    client.send_line("popup-chain 2");
    client.send_line("popup-destroy 1");
    let line = disconnected_for(&seinas, &mut client, "not the topmost popup");
    // xdg_wm_base.error.not_the_topmost_popup は 2。
    assert!(
        line.contains("code: 2,") && line.contains("object_interface: \"xdg_wm_base\""),
        "{line}"
    );
    answers(&mut other);

    // 上から順に消すのは、かまわない。
    let mut client = window(&seinas, &[]);
    client.send_line("popup-chain 2");
    client.send_line("popup-destroy 2");
    client.send_line("popup-destroy 1");
    let lines = lines_until_synced(&mut client);
    assert!(lines
        .iter()
        .all(|line| !line.starts_with("window: protocol error")));
}

#[test]
fn destroying_a_popup_whose_child_lost_its_surface_is_refused_with_not_the_topmost_popup() {
    // 子の wl_surface だけを先に消しても、子の xdg_popup が残る間は、親を消せない(12-21 のバグハントの 4)。
    let seinas = Compositor::start("pl-nosurface");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &["--keep-done-popups"]);
    client.send_line("popup-chain 2");
    client.send_line("popup-surface-destroy 2");
    let lines = lines_until_synced(&mut client);
    assert!(lines
        .iter()
        .all(|line| !line.starts_with("window: protocol error")));
    client.send_line("popup-destroy 1");
    let line = disconnected_for(&seinas, &mut client, "not the topmost popup");
    assert!(
        line.contains("code: 2,") && line.contains("object_interface: \"xdg_wm_base\""),
        "{line}"
    );
    answers(&mut other);
}

/// 2 つ目の xdg_surface の要求が、xdg_wm_base の role(0)で断られ、ほかのクライアントは答えること。
#[track_caller]
fn refused_with_role(seinas: &Compositor, client: &mut TestClient, other: &mut TestClient) {
    let line = disconnected_for(seinas, client, "already has an xdg_surface");
    assert!(
        line.contains("code: 0,") && line.contains("object_interface: \"xdg_wm_base\""),
        "{line}"
    );
    answers(other);
}

#[test]
fn a_second_xdg_surface_for_a_popup_is_refused_with_role() {
    // 31 段の連なりと、ウィンドウの直下のポップアップ B(子が 1 つ)。B の面の 2 つ目の xdg_surface で、B を連なりの
    // 上に付け直せると、B の子は 33 段目になる(12-21 のバグハントの 2)。
    let seinas = Compositor::start("pl-reparent");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &["--keep-done-popups"]);
    client.send_line("popup-chain 31");
    client.send_line("popup 2 2 10 10");
    client.send_line("popup 2 2 10 10 child");
    let lines = lines_until_synced(&mut client);
    assert_eq!(shown(&lines, 33), (true, false), "{lines:?}");
    client.send_line("popup-reparent 32 31");
    refused_with_role(&seinas, &mut client, &mut other);
}

#[test]
fn a_second_xdg_toplevel_for_a_window_is_refused_with_role() {
    // 1 つの面に xdg_toplevel が 2 つあると、片方を消したときに、もう片方もウィンドウの一覧から消えていた
    // (12-21 のバグハントの 3)。
    let seinas = Compositor::start("pl-toplevel2");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &[]);
    client.send_line("toplevel-again");
    refused_with_role(&seinas, &mut client, &mut other);
}

/// 12-13 のバグハントの 20000 段は、すぐに断られ(1025 個目で切られる)、ほかのクライアントは待たされない。
#[test]
fn a_chain_of_20000_popups_does_not_stop_the_compositor() {
    let mut seinas = Compositor::start("pl-20000");
    let mut other = window(&seinas, &[]);
    let mut client = window(&seinas, &[]);
    let started = Instant::now();
    client.send_line("popup-chain 20000");
    wait_for("the client to be disconnected", || {
        (!client.process.is_running()).then_some(())
    });
    let disconnected = started.elapsed();
    let latency = answers(&mut other);
    println!("20000 nested popups: disconnected after {disconnected:?}; another client answered in {latency:?}");
    assert!(latency < Duration::from_secs(2), "{latency:?}");
    assert!(seinas.process.is_running());
}
