//! タイトルバーのアプリのアイコンを探すときに、クライアントが決める app_id で、コンポジタが止まらないことを確かめる。
//!
//! 決まり(`docs/ui-spec.md` の「アプリのアイコン」):
//! - app_id は、データの置き場の中のファイルの名前(パスの 1 つの部分)としてだけ使う。`/` か `..` を含むもの
//!   (絶対パスなど)は、パスに使わない(既定のアイコンになる)。
//! - `.desktop` とアイコンは、普通のファイルだけを読む。待たない形で開いてから確かめるので、FIFO などでも止まらない。
//!
//! 前は、app_id を絶対パスにして `<パス>.desktop` を FIFO にすると、コンポジタが open で止まった。

mod common;

use std::{ffi::CString, fs, path::Path};

use common::{Compositor, TestClient};

#[track_caller]
fn mkfifo(path: &Path) {
    let name = CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: 名前は終端のある文字列。
    assert_eq!(
        unsafe { libc::mkfifo(name.as_ptr(), 0o600) },
        0,
        "mkfifo {}",
        path.display()
    );
}

#[track_caller]
fn connect(seinas: &Compositor, args: &[&str]) -> TestClient {
    let client = seinas.connect_test_client(&[&["window"], args].concat());
    client.wait_for_line("window: drawn");
    client
}

/// FIFO を指す app_id のウィンドウを開いても、コンポジタはほかのクライアントに答え続ける(止まれば、sync の待ちの
/// 上限で落ちる)。
#[test]
fn an_app_id_that_leads_to_a_fifo_does_not_stop_the_compositor() {
    // コンポジタの作業の場所(`seinas-<名前>-<pid>`)と重ならない名前にする。
    let data = std::env::temp_dir().join(format!("app-id-fifo-data-{}", std::process::id()));
    let applications = data.join("applications");
    fs::create_dir_all(&applications).unwrap();
    // 置き場の中の FIFO(app_id は普通の名前)と、置き場の外の FIFO(app_id は絶対パス)。
    mkfifo(&applications.join("seinas.test.fifo.desktop"));
    mkfifo(&data.join("outside.desktop"));
    let outside = data.join("outside").display().to_string();
    let data_home = data.display().to_string();
    let seinas = Compositor::start_with_input_env("app-id-fifo", &[("XDG_DATA_HOME", &data_home)]);
    let mut other = connect(&seinas, &[]);
    for app_id in ["seinas.test.fifo", outside.as_str()] {
        let _window = connect(&seinas, &["--app-id", app_id]);
        other.send_line("sync");
        other.wait_for_line("window: synced");
    }
    drop(seinas);
    fs::remove_dir_all(&data).unwrap();
}
