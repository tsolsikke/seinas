//! テスト用: ウィンドウを1つ出し、コンポジタから届くconfigureの中身を書き続けるクライアント。
//!
//! 行儀のよいクライアントで、止められるまで動き続ける。コンポジタが、どのウィンドウを
//! activated として知らせているか、タイトルをどう表示するかを確かめるのに使う。
//!
//! 引数:
//!
//! - `--title TEXT`: タイトルを付ける。無ければ、タイトルを付けない。
//! - `--app-id TEXT`: app_idを付ける。無ければ、付けない。
//! - 装飾(タイトルバーなど)は、既定では、xdg-decoration で server_side(コンポジタが描く)を求める(最初の commit の
//!   前に)。`--client-side` なら client_side を求め、`--no-decoration` なら装飾のオブジェクトを作らない(取り決めない)。
//!   どちらのときも、このクライアントは飾りを描かない。
//! - `--decoration`: 装飾の取り決めの答え(`window: decoration server-side`)を書く。
//! - `--margin N`: コンテンツのまわりに、幅 N の灰色の縁を描き(自分で描く影のまね)、縁を除いた所をウィンドウの
//!   幾何(xdg_surface.set_window_geometry)として伝える。最初の絵だけ(`--follow-size` の再描画では付けない)。
//! - `--pointer`: seat のポインターを使い、届いたイベントを書く。
//! - `--keyboard`: seat のキーボードを使い、届いたイベントを書く(`window: keyboard enter`(押されているキーが
//!   あれば `window: keyboard enter keys 56`)、`window: keyboard leave`、
//!   `window: key 30 pressed`、`window: modifiers 1 0 0 0`(押されている・ラッチ・ロック・グループ)、
//!   `window: keymap 大きさ`)。
//! - `--move-on-press`: コンテンツの上でボタンが押されたら、ウィンドウを動かしてほしいと頼む(xdg_toplevelのmove)。
//!   `--pointer` も付けたことになる。
//! - `--ignore-close`: 閉じるように頼まれても、終わらない(閉じるのに応じないが、ping には pong を返すクライアントの
//!   まね。保存するかを尋ねているアプリなど)。
//! - `--ignore-ping`: xdg_wm_base の ping に pong を返さず、閉じるように頼まれても終わらない(固まったクライアントの
//!   まね)。ping が届くと `window: ping` を書く。標準入力の `pong` の行で、返していない ping に pong を返す。
//! - `--size WxH`: コンテンツの大きさ(既定は 200x150)。
//! - `--color RRGGBB`: コンテンツの色(既定は ff8000、橙)。
//! - `--follow-size`: configure で届く大きさか、maximized の状態が変わったら、届いた大きさで再描画する(既定は、
//!   大きさを変えない)。最初の configure の大きさには従わない(`--size` の大きさで出す)。
//! - `--min-size WxH`、`--max-size WxH`: コンテンツの最小と最大の大きさを、コンポジタに伝える。
//! - `--text-input`: text-input-v3 を使う(`--keyboard` も付けたことになる)。enter が届くたびに、有効にして
//!   カーソルの矩形を送り、commit する。届いたイベントを `window: text-input enter`、`window: text-input leave`、
//!   `window: preedit あい`、`window: commit あい`、`window: delete 1 0`、`window: text-input done` の形で書く。
//!   text-input-v3 のとおり、届いた状態は done で効かせ、done で確定した文字を効かせたら `window: applied commit あい`
//!   を書く。leave では、変換中の文字を消し(仕様の「The client should reset any preedit string previously set」)、
//!   消すものがあれば `window: reset preedit` を書く。
//! - `--show-text`: text-input で確定した文字と変換中の文字を、コンテンツに描く(`--text-input` も付けたことになる。
//!   スクリーンショットのため)。カーソルの矩形は、変換中の文字の終わりに合わせて送る。
//! - `--cursor X,Y,W,H`: text-input で送るカーソルの矩形(コンテンツの左上が原点。既定は 10,20,2,16)。
//! - `--content-type PURPOSE[,HINT…]`: text-input で送る入力の種類(set_content_type)。有効にするたびに送る。
//!   PURPOSE は名前(normal・alpha・digits・number・phone・url・email・name・password・pin・date・time・
//!   datetime・terminal)か数、HINT は名前(completion・spellcheck・auto-capitalization・lowercase・uppercase・
//!   titlecase・hidden-text・sensitive-data・latin・multiline)か数で、HINT は足し合わせる。例:
//!   `--content-type password,hidden-text,sensitive-data`(パスワードの欄)。
//! - `--data-device`: wl_data_device_manager の data device を使う(`--pointer` と `--keyboard` も付けたことになる)。
//!   標準入力の `copy TEXT` で TEXT をコピーし(直前の入力の serial で set_selection)、`paste` で今の selection を
//!   貼り付け、`drag TEXT` で TEXT のドラッグ&ドロップを始める(ボタンを押している間に、直前の押下の serial で
//!   start_drag)。届いたイベントを `window: data …` の行で書く(書き方は `src/wire/data.rs`)。
//! - `--accept-drop`: `--data-device` に加えて、落とされそうになったもの(テキスト)を受け入れる。
//! - `--resize-on-press EDGE`: コンテンツの上でボタンが押されたら、辺 `EDGE`(top・bottom・left・right・
//!   top-left・top-right・bottom-left・bottom-right)でサイズ変更してほしいと頼む(xdg_toplevel の resize)。
//!   `--pointer` も付けたことになる。
//!
//! 標準入力から `title TEXT` の行が届くと、タイトルを `TEXT` に変える。`maximize`、`unmaximize`、`minimize` の行が
//! 届くと、xdg_toplevel の set_maximized、unset_maximized、set_minimized を頼む。
//! `popup X Y W H [grab] [child] [parent=self] [adjust=N] [anchor=N] [gravity=N] [color=RRGGBB]` の行は、ポップアップ(xdg_popup)を
//! 出す。anchor rect は、ウィンドウの幾何の左上から (X, Y) の 1x1。anchor と gravity は xdg_positioner の値(既定は 8、
//! bottom_right)、adjust は constraint_adjustment(slide_x 1、slide_y 2、flip_x 4、flip_y 8、resize_x 16、resize_y 32 の
//! 和。既定は 0)。grab は、直前の押下かキーの serial で xdg_popup.grab を頼む(`--pointer` か `--keyboard` が要る)。
//! child は、いちばん新しいポップアップを親にする(入れ子)。parent=self は、自分自身を親にする(コンポジタが
//! 断るはずの頼み)。`popup-cycle` の行は、互いに親になる 2 つのポップアップを頼む(これも断られるはずの頼み)。色の既定は 8000ff(紫)。`popup-move N X Y TOKEN` の行は、
//! ポップアップ N の anchor rect を (X, Y) へ変える(xdg_popup.reposition)。`popup-close N` の行は、ポップアップ N を
//! 消す。ポップアップは、出した順に 1 から番号を付ける。`popup-chain N`・`popup-fan N`・`popup-destroy N`・
//! `popup-again N`・`popup-surface-destroy N`・`popup-reparent N M` の行は、ポップアップの深さと数の上限を確かめる
//! ためのもの(`Wire::popup_command`)。`toplevel-again` の行は、ウィンドウの wl_surface に 2 つ目の xdg_surface を
//! 作り、xdg_toplevel を頼む(断られるはずの頼み)。
//! `--keep-done-popups` を付けると、popup_done を受けてもポップアップを消さない。`decoration server-side`・
//! `decoration client-side` の行は、装飾のオブジェクトが無ければ作り、そのモードを求める。届いた configure に
//! 応じたら commit して、`window: decoration committed` を書く。`cursor X Y W H` の行は、text-input の
//! カーソルの矩形を変えて commit する。`geometry X Y W H` の行は、ウィンドウの幾何を
//! (xdg_surface.set_window_geometry)そのまま送って commit する(大きすぎる値や 0 以下の値も、確かめずに送る)。`text-input disable`・`text-input enable` の行は、text-input を無効・有効にして
//! commit する(有効にするときは、カーソルの矩形と、`--content-type` か `content-type` の行で決めた入力の種類も送る)。
//! `content-type PURPOSE[,HINT…]` の行は、入力の種類を変えて(set_content_type)commit し、
//! `window: content-type HINT PURPOSE`(数)を書く(書き方は `--content-type` と同じ)。`pong` の行は、`--ignore-ping` で
//! 返していない ping に pong を返し、`window: ponged` を書く。`sync` の行が届くと、それまでの
//! 頼みをコンポジタが処理し終えたときに `window: synced` を書く。
//!
//! 標準出力には、次の行を書く。
//!
//! - `window: configure 640x480 [activated]`: xdg_toplevel.configure が届くたびに1行。大きさと、状態の並び。
//!   状態が無ければ `[]`。
//! - `window: decoration server-side`: 飾りを描く側のイベント(zxdg_toplevel_decoration_v1.configure)が
//!   届くたびに1行(`--decoration` を付けたとき)。クライアントの側なら `client-side`。
//! - `window: popup 1 configure X Y W H`(xdg_popup.configure)、`window: popup 1 drawn WxH`(その大きさの絵を出し、コンポジタが描いた(frame コールバックが届いた))、
//!   `window: popup 1 done`(popup_done。書いてから、すぐ消す)、`window: popup 1 repositioned TOKEN`。ポインターと
//!   キーボードの enter がポップアップの面なら、`window: pointer enter popup 1 X Y`、`window: keyboard enter popup 1`。
//! - `window: protocol error object N, code C, "TEXT"`: コンポジタから protocol error(wl_display.error)が届いたとき。
//!   書いてから終わる。
//! - `window: wm_capabilities []`: コンポジタができることの並び(xdg_toplevel.wm_capabilities)が届くたびに1行。
//! - `window: drawn`: 最初の絵をコンポジタが描いたとき(frameコールバックが届いたとき)に1回。
//! - `window: resized WxH`: `--follow-size` で、新しい大きさの絵を commit したとき。
//! - `window: pointer enter X Y`、`window: pointer leave`、`window: pointer motion X Y`、
//!   `window: pointer button 0x110 pressed`(または `released`): ポインターのイベント(`--pointer` を付けたとき)。
//!   位置は、コンテンツの左上を原点にしたピクセル。
//! - `window: close`: 閉じるように頼まれたとき(xdg_toplevel.close)。`--ignore-close` が無ければ、
//!   これを書いて終わる。

use std::{
    io::{BufRead, Write},
    sync::mpsc,
};

use crate::wire::{
    commit_buffer_with, connect, open_window_with, protocol_error, Decoration, Event, Polled,
    PopupSpec, WindowSetup, Wire, XDG_SURFACE,
};

/// ウィンドウの大きさと色(橙)。
const WIDTH: i32 = 200;
const HEIGHT: i32 = 150;
const PIXEL: [u8; 4] = [0x00, 0x80, 0xff, 0xff]; // B, G, R, X
/// text-input で送るカーソルの矩形の既定(x、y、幅、高さ)。
const CURSOR: [i32; 4] = [10, 20, 2, 16];

/// 起動のときの指定。
#[derive(Default)]
struct Options {
    setup: WindowSetup,
    keep_done_popups: bool,
    pointer: bool,
    keyboard: bool,
    move_on_press: bool,
    ignore_close: bool,
    ignore_ping: bool,
    size: Option<(u32, u32)>,
    pixel: Option<[u8; 4]>,
    follow_size: bool,
    resize_on_press: Option<u32>,
    text_input: bool,
    cursor: [i32; 4],
    /// text-input で送る入力の種類(hint、purpose)。
    content_type: Option<(u32, u32)>,
    show_text: bool,
    data_device: bool,
    accept_drop: bool,
}

/// `popup` の行の残り(`X Y W H [grab] [child] [parent=self] [adjust=N] [anchor=N] [gravity=N] [color=RRGGBB]`)を読む。
pub(crate) fn parse_popup(text: &str) -> Result<PopupSpec, String> {
    let mut words = text.split_whitespace();
    let mut number = || -> Result<i32, String> {
        words
            .next()
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| format!("popup needs X Y W H: {text}"))
    };
    let (anchor_x, anchor_y, width, height) = (number()?, number()?, number()?, number()?);
    let mut spec = PopupSpec {
        anchor_x,
        anchor_y,
        width,
        height,
        anchor: 8,
        gravity: 8,
        adjust: 0,
        grab: false,
        parent_self: false,
        child: false,
        pixel: [0xff, 0x00, 0x80, 0xff],
    };
    for word in text.split_whitespace().skip(4) {
        let value = |prefix: &str| {
            word.strip_prefix(prefix)
                .and_then(|v| v.parse::<u32>().ok())
        };
        match word {
            "grab" => spec.grab = true,
            "child" => spec.child = true,
            "parent=self" => spec.parent_self = true,
            _ if word.starts_with("adjust=") => spec.adjust = value("adjust=").ok_or(word)?,
            _ if word.starts_with("anchor=") => spec.anchor = value("anchor=").ok_or(word)?,
            _ if word.starts_with("gravity=") => spec.gravity = value("gravity=").ok_or(word)?,
            _ if word.starts_with("color=") => {
                spec.pixel = crate::layer::parse_color(&word["color=".len()..])?
            }
            other => return Err(format!("unknown popup option {other:?}")),
        }
    }
    Ok(spec)
}

/// 引数を読む。
fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().cloned().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--title" => options.setup.title = Some(value()?),
            "--app-id" => options.setup.app_id = Some(value()?),
            "--decoration" => options.setup.print_decoration = true,
            "--no-decoration" => options.setup.decoration = Decoration::None,
            "--client-side" => options.setup.decoration = Decoration::ClientSide,
            "--margin" => {
                options.setup.margin = value()?
                    .parse()
                    .map_err(|_| "--margin needs a number".to_owned())?
            }
            "--pointer" => options.pointer = true,
            "--keyboard" => options.keyboard = true,
            "--text-input" => (options.keyboard, options.text_input) = (true, true),
            "--show-text" => {
                (options.keyboard, options.text_input, options.show_text) = (true, true, true)
            }
            "--cursor" => {
                let text = value()?;
                let numbers: Vec<i32> = text.split(',').filter_map(|n| n.parse().ok()).collect();
                options.cursor = numbers
                    .try_into()
                    .map_err(|_| format!("--cursor needs X,Y,W,H: {text}"))?;
            }
            "--content-type" => options.content_type = Some(parse_content_type(&value()?)?),
            "--move-on-press" => (options.pointer, options.move_on_press) = (true, true),
            "--data-device" => {
                (options.pointer, options.keyboard, options.data_device) = (true, true, true)
            }
            "--accept-drop" => {
                (
                    options.pointer,
                    options.keyboard,
                    options.data_device,
                    options.accept_drop,
                ) = (true, true, true, true)
            }
            "--ignore-close" => options.ignore_close = true,
            "--ignore-ping" => (options.ignore_close, options.ignore_ping) = (true, true),
            "--keep-done-popups" => options.keep_done_popups = true,
            "--size" => options.size = Some(crate::layer::parse_size(&value()?)?),
            "--color" => options.pixel = Some(crate::layer::parse_color(&value()?)?),
            "--follow-size" => options.follow_size = true,
            "--min-size" => options.setup.min_size = Some(crate::layer::parse_size(&value()?)?),
            "--max-size" => options.setup.max_size = Some(crate::layer::parse_size(&value()?)?),
            "--resize-on-press" => {
                // xdg_toplevel の resize_edge の値。
                let edges = match value()?.as_str() {
                    "top" => 1,
                    "bottom" => 2,
                    "left" => 4,
                    "top-left" => 5,
                    "bottom-left" => 6,
                    "right" => 8,
                    "top-right" => 9,
                    "bottom-right" => 10,
                    other => return Err(format!("unknown edge: {other}")),
                };
                (options.pointer, options.resize_on_press) = (true, Some(edges));
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(options)
}

/// コンポジタに切られるか、閉じるように頼まれるまで動く。そうなったらtrueを返す。
pub fn run(args: &[String]) -> Result<bool, String> {
    let mut options = parse_options(args)?;
    if options.cursor == [0; 4] {
        options.cursor = CURSOR;
    }
    let mut wire = connect()?;
    wire.print_configures = true;
    wire.keep_done_popups = options.keep_done_popups;
    // プールは、ウィンドウを出している間、持ち続ける。
    let (width, height) = options
        .size
        .map(|(w, h)| (w as i32, h as i32))
        .unwrap_or((WIDTH, HEIGHT));
    let pixel = options.pixel.unwrap_or(PIXEL);
    let pool = open_window_with(&mut wire, width, height, pixel, &options.setup)?;
    // 再描画したときの pool も、持ち続ける(前のバッファを、コンポジタがまだ使っているかもしれないため)。
    let mut pools = vec![pool];
    // 文字を描くときの状態(`--show-text`)。
    let mut view = options.show_text.then(TextView::new);
    let mut text_state = TextState::default();
    if let Some(view) = &mut view {
        let (pixels, cursor) = view.paint(width, height, pixel);
        options.cursor = cursor;
        let (buffer, pool) = wire.new_buffer_from(crate::wire::SHM, width, height, &pixels)?;
        pools.push(pool);
        let callback = wire.new_id();
        commit_buffer_with(&mut wire, buffer, width, height, callback)?;
    }
    let mut drawn = (width, height);
    // 最後に従うかどうかを決めた、configure の大きさと maximized の状態。
    let mut seen = (wire.toplevel_size, wire.toplevel_maximized);
    // `sync` の行で送った wl_display.sync の callback の番号。
    let mut sync = None;
    // `decoration ...` の行で装飾のモードを求めた後、次の configure に応じたら commit するか。
    let mut commit_decoration = false;
    if options.pointer || options.keyboard {
        wire.watch_seat(options.pointer, options.keyboard)?;
    }
    if options.data_device {
        wire.watch_data_device(options.accept_drop)?;
    }
    let mut text_input = None;
    if options.text_input {
        let manager = wire.bind("zwp_text_input_manager_v3", 1)?;
        let seat = wire.seat().ok_or("no seat")?;
        // zwp_text_input_manager_v3.get_text_input(新しい番号、seat)
        let id = wire.new_id();
        wire.send(&crate::message(
            manager,
            1,
            &[id.to_le_bytes(), seat.to_le_bytes()].concat(),
        ))?;
        text_input = Some(id);
    }
    wire.ignore_ping = options.ignore_ping;
    println!("window: drawn");
    let _ = std::io::stdout().flush();

    // 標準入力は、別のスレッドで1行ずつ読む(コンポジタからのイベントを待つのと、並べて行うため)。
    let (sender, commands) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });

    loop {
        match wire.poll_event()? {
            Polled::Closed => return Ok(true),
            Polled::Event(event) => {
                if Some(event.object) == sync {
                    sync = None;
                    println!("window: synced");
                    let _ = std::io::stdout().flush();
                    continue;
                }
                if let Some(error) = protocol_error(&event) {
                    println!("window: protocol error {error}");
                    let _ = std::io::stdout().flush();
                    return Err(format!("protocol error: {error}"));
                }
                if Some(event.object) == text_input {
                    text_input_event(
                        &mut wire,
                        &event,
                        options.cursor,
                        options.content_type,
                        &mut text_state,
                    )?;
                    if let Some(view) = &mut view {
                        if view.event(&event) {
                            // done で変わった文字を再描画し、カーソルの矩形を送り直す。
                            let (pixels, cursor) = view.paint(drawn.0, drawn.1, pixel);
                            options.cursor = cursor;
                            let (w, h) = drawn;
                            let (buffer, pool) =
                                wire.new_buffer_from(crate::wire::SHM, w, h, &pixels)?;
                            pools.push(pool);
                            let callback = wire.new_id();
                            commit_buffer_with(&mut wire, buffer, w, h, callback)?;
                            send_cursor(&mut wire, event.object, cursor)?;
                            wire.send(&crate::message(event.object, 7, &[]))?;
                        }
                    }
                    continue;
                }
                wire.answer(&event)?;
                if let (true, Some(serial)) =
                    (options.move_on_press, wire.button_press_serial(&event))
                {
                    wire.request_move(serial)?;
                }
                if let (Some(edges), Some(serial)) =
                    (options.resize_on_press, wire.button_press_serial(&event))
                {
                    wire.request_resize(serial, edges)?;
                }
                // xdg_surface.configure(configure のまとまりの終わり)で、届いた大きさに再描画する。
                let configured = (event.object, event.opcode) == (XDG_SURFACE, 0);
                if configured && commit_decoration {
                    // 応じた(ack_configure は送ってある)装飾のモードを、commit で効かせる。
                    commit_decoration = false;
                    wire.commit()?;
                    println!("window: decoration committed");
                    let _ = std::io::stdout().flush();
                }
                let now = (wire.toplevel_size, wire.toplevel_maximized);
                let changed = configured && now != seen;
                if changed {
                    seen = now;
                }
                let wanted = seen.0.map(|(w, h)| (w as i32, h as i32));
                if let (true, true, Some((w, h))) = (options.follow_size, changed, wanted) {
                    if w > 0 && h > 0 && (w, h) != drawn {
                        let (buffer, pool) = match &mut view {
                            Some(view) => {
                                let (pixels, _) = view.paint(w, h, pixel);
                                wire.new_buffer_from(crate::wire::SHM, w, h, &pixels)?
                            }
                            None => wire.new_buffer(w, h, pixel)?,
                        };
                        pools.push(pool);
                        let callback = wire.new_id();
                        commit_buffer_with(&mut wire, buffer, w, h, callback)?;
                        drawn = (w, h);
                        println!("window: resized {w}x{h}");
                        let _ = std::io::stdout().flush();
                    }
                }
                if wire.close_requested && !options.ignore_close {
                    return Ok(true);
                }
            }
            Polled::Nothing => {}
        }
        for command in commands.try_iter() {
            if let Some(title) = command.strip_prefix("title ") {
                wire.set_title(title)?;
                wire.commit()?;
            }
            // xdg_toplevel.set_maximized(9)、unset_maximized(10)、set_minimized(13)。
            let opcode = match command.as_str() {
                "maximize" => Some(9),
                "unmaximize" => Some(10),
                "minimize" => Some(13),
                _ => None,
            };
            if let Some(opcode) = opcode {
                wire.send(&crate::message(crate::wire::TOPLEVEL, opcode, &[]))?;
            }
            // zwp_text_input_v3.disable(2)・enable(1)と、commit(7)。アプリの側から、入力欄を無効・有効にする。
            if let (Some(id), Some(opcode)) = (
                text_input,
                match command.as_str() {
                    "text-input disable" => Some(2),
                    "text-input enable" => Some(1),
                    _ => None,
                },
            ) {
                wire.send(&crate::message(id, opcode, &[]))?;
                if opcode == 1 {
                    send_cursor(&mut wire, id, options.cursor)?;
                    send_content_type(&mut wire, id, options.content_type)?;
                }
                wire.send(&crate::message(id, 7, &[]))?;
            }
            if let (Some(id), Some(rest)) = (text_input, command.strip_prefix("content-type ")) {
                // 入力の種類を変えて、commit する(有効にし直すときも、これを送る)。
                let (hint, purpose) = parse_content_type(rest)?;
                options.content_type = Some((hint, purpose));
                send_content_type(&mut wire, id, options.content_type)?;
                wire.send(&crate::message(id, 7, &[]))?;
                say(&format!("content-type {hint} {purpose}"));
            }
            if let (Some(id), Some(rest)) = (text_input, command.strip_prefix("cursor ")) {
                let numbers: Vec<i32> = rest
                    .split_whitespace()
                    .filter_map(|n| n.parse().ok())
                    .collect();
                if let Ok(cursor) = <[i32; 4]>::try_from(numbers) {
                    options.cursor = cursor;
                    send_cursor(&mut wire, id, cursor)?;
                    wire.send(&crate::message(id, 7, &[]))?;
                }
            }
            let mode = match command.as_str() {
                "decoration client-side" => Some(1),
                "decoration server-side" => Some(2),
                _ => None,
            };
            if let Some(mode) = mode {
                wire.ask_decoration(mode)?;
                commit_decoration = true;
            }
            if let Some(rest) = command.strip_prefix("popup ") {
                match parse_popup(rest) {
                    Ok(spec) => {
                        wire.open_popup(spec)?;
                    }
                    Err(e) => eprintln!("test-client: {e}"),
                }
            }
            if command == "toplevel-again" {
                wire.second_toplevel()?;
            }
            if let Some(rest) = command.strip_prefix("popup-move ") {
                let numbers: Vec<i64> = rest
                    .split_whitespace()
                    .filter_map(|n| n.parse().ok())
                    .collect();
                if let [n, x, y, token] = numbers[..] {
                    wire.reposition_popup(n as usize, x as i32, y as i32, token as u32)?;
                }
            }
            if let Some(rest) = command.strip_prefix("geometry ") {
                let values: Vec<i32> = rest
                    .split_whitespace()
                    .map(|v| {
                        v.parse()
                            .map_err(|_| format!("geometry needs X Y W H: {rest}"))
                    })
                    .collect::<Result<_, _>>()?;
                let [x, y, w, h] = values[..] else {
                    return Err(format!("geometry needs X Y W H: {rest}"));
                };
                wire.set_geometry(x, y, w, h)?;
            }
            if wire.popup_command(&command)? {
                continue;
            }
            if command == "popup-cycle" {
                wire.open_popup_cycle()?;
            }
            if let Some(n) = command
                .strip_prefix("popup-close ")
                .and_then(|n| n.trim().parse().ok())
            {
                wire.close_popup(n)?;
            }
            if let Some(text) = command.strip_prefix("copy ") {
                wire.copy(text)?;
            }
            if command == "paste" {
                wire.paste()?;
            }
            if let Some(text) = command.strip_prefix("drag ") {
                wire.drag(text)?;
            }
            if command == "pong" && wire.pong()? {
                println!("window: ponged");
                let _ = std::io::stdout().flush();
            }
            if command == "sync" {
                // wl_display.sync:それまでの頼みをコンポジタが処理し終えたら、callback が届く。
                let id = wire.new_id();
                wire.send(&crate::message(crate::WL_DISPLAY, 0, &id.to_le_bytes()))?;
                sync = Some(id);
            }
        }
    }
}

fn say(text: &str) {
    println!("window: {text}");
    let _ = std::io::stdout().flush();
}

/// zwp_text_input_v3.set_cursor_rectangle(x、y、幅、高さ)。
fn send_cursor(wire: &mut Wire, text_input: u32, cursor: [i32; 4]) -> Result<(), String> {
    let body: Vec<u8> = cursor.iter().flat_map(|n| n.to_le_bytes()).collect();
    wire.send(&crate::message(text_input, 6, &body))
}

/// 入力の種類(hint、purpose)があれば、zwp_text_input_v3.set_content_type(5)で送る。
fn send_content_type(
    wire: &mut Wire,
    text_input: u32,
    content_type: Option<(u32, u32)>,
) -> Result<(), String> {
    let Some((hint, purpose)) = content_type else {
        return Ok(());
    };
    wire.send(&crate::message(
        text_input,
        5,
        &[hint.to_le_bytes(), purpose.to_le_bytes()].concat(),
    ))
}

/// 入力の種類の指定(`PURPOSE[,HINT…]`。区切りはカンマか空白)を読み、(hint、purpose)にする。名前は
/// text-input-v3 の content_purpose と content_hint の値の名前(`_` は `-` にする)。数も受ける。
pub(crate) fn parse_content_type(text: &str) -> Result<(u32, u32), String> {
    const PURPOSES: [&str; 14] = [
        "normal", "alpha", "digits", "number", "phone", "url", "email", "name", "password", "pin",
        "date", "time", "datetime", "terminal",
    ];
    const HINTS: [(&str, u32); 10] = [
        ("completion", 0x1),
        ("spellcheck", 0x2),
        ("auto-capitalization", 0x4),
        ("lowercase", 0x8),
        ("uppercase", 0x10),
        ("titlecase", 0x20),
        ("hidden-text", 0x40),
        ("sensitive-data", 0x80),
        ("latin", 0x100),
        ("multiline", 0x200),
    ];
    let number = |word: &str| match word.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => word.parse().ok(),
    };
    let mut words = text.split([',', ' ']).filter(|word| !word.is_empty());
    let first = words.next().ok_or("content-type needs PURPOSE[,HINT…]")?;
    let purpose = PURPOSES
        .iter()
        .position(|name| *name == first)
        .map(|i| i as u32)
        .or_else(|| number(first))
        .ok_or_else(|| format!("unknown content purpose {first:?}"))?;
    let mut hint = 0;
    for word in words {
        hint |= HINTS
            .iter()
            .find(|(name, _)| *name == word)
            .map(|(_, value)| *value)
            .or_else(|| number(word))
            .ok_or_else(|| format!("unknown content hint {word:?}"))?;
    }
    Ok((hint, purpose))
}

/// 文字列の引数(null なら None)と、その次の位置。
fn string_at(event: &Event, at: usize) -> Option<(Option<String>, usize)> {
    let length = event.u32_at(at)? as usize;
    if length == 0 {
        return Some((None, at + 4));
    }
    let text = event.body.get(at + 4..at + 4 + length - 1)?;
    Some((
        Some(String::from_utf8_lossy(text).into_owned()),
        at + 4 + length.next_multiple_of(4),
    ))
}

/// text-input の状態(done で効かせる。変換中の文字は leave で消す)。
#[derive(Default)]
struct TextState {
    preedit: String,
    pending_preedit: String,
    pending_commit: String,
}

/// text-input のイベントを書き、enter なら、有効にしてカーソルの矩形を送る。状態 `text` を、仕様のとおりに変える。
fn text_input_event(
    wire: &mut Wire,
    event: &Event,
    cursor: [i32; 4],
    content_type: Option<(u32, u32)>,
    text: &mut TextState,
) -> Result<(), String> {
    match event.opcode {
        2 => {
            text.pending_preedit = string_at(event, 0)
                .and_then(|(text, _)| text)
                .unwrap_or_default();
        }
        3 => {
            let committed = string_at(event, 0).and_then(|(text, _)| text);
            text.pending_commit.push_str(&committed.unwrap_or_default());
        }
        _ => {}
    }
    match event.opcode {
        0 => {
            say("text-input enter");
            // enable → set_cursor_rectangle →(set_content_type)→ commit
            wire.send(&crate::message(event.object, 1, &[]))?;
            send_cursor(wire, event.object, cursor)?;
            send_content_type(wire, event.object, content_type)?;
            wire.send(&crate::message(event.object, 7, &[]))?;
        }
        1 => {
            say("text-input leave");
            if !text.preedit.is_empty() || !text.pending_preedit.is_empty() {
                text.preedit.clear();
                text.pending_preedit.clear();
                say("reset preedit");
            }
        }
        2 => {
            let text = string_at(event, 0).and_then(|(text, _)| text);
            say(&format!("preedit {}", text.unwrap_or_default()));
        }
        3 => {
            let text = string_at(event, 0).and_then(|(text, _)| text);
            say(&format!("commit {}", text.unwrap_or_default()));
        }
        4 => say(&format!(
            "delete {} {}",
            event.u32_at(0).unwrap_or(0),
            event.u32_at(4).unwrap_or(0)
        )),
        5 => {
            say("text-input done");
            let committed = std::mem::take(&mut text.pending_commit);
            if !committed.is_empty() {
                say(&format!("applied commit {committed}"));
            }
            text.preedit = std::mem::take(&mut text.pending_preedit);
        }
        _ => {}
    }
    Ok(())
}

/// `--show-text` のウィンドウに描く文字(確定した文字と、変換中の文字)。text-input の done で効かせる。
struct TextView {
    painter: seinas_text::TextPainter,
    committed: String,
    preedit: String,
    pending_commit: String,
    pending_preedit: String,
}

/// 文字の色と、変換中の文字の下線の色。
const TEXT: [u8; 3] = [0x18, 0x18, 0x18];
/// 行の高さと、2 行の上の端。
const TEXT_LINE: i32 = 24;
const COMMITTED_TOP: i32 = 8;
const PREEDIT_TOP: i32 = 40;
const TEXT_LEFT: i32 = 10;

impl TextView {
    fn new() -> Self {
        TextView {
            painter: crate::text::painter(),
            committed: String::new(),
            preedit: String::new(),
            pending_commit: String::new(),
            pending_preedit: String::new(),
        }
    }

    /// text-input のイベントを覚える。done で文字が変わったらtrue。
    fn event(&mut self, event: &Event) -> bool {
        match event.opcode {
            // leave:変換中の文字を消す(仕様)。
            1 => {
                self.preedit.clear();
                self.pending_preedit.clear();
                true
            }
            2 => {
                self.pending_preedit = string_at(event, 0)
                    .and_then(|(text, _)| text)
                    .unwrap_or_default();
                false
            }
            3 => {
                let text = string_at(event, 0).and_then(|(text, _)| text);
                self.pending_commit.push_str(&text.unwrap_or_default());
                false
            }
            5 => {
                self.committed
                    .push_str(&std::mem::take(&mut self.pending_commit));
                self.preedit = std::mem::take(&mut self.pending_preedit);
                true
            }
            _ => false,
        }
    }

    /// `width` × `height` の絵(地は `pixel` の色)と、変換中の文字の終わりのカーソルの矩形。
    fn paint(&mut self, width: i32, height: i32, pixel: [u8; 4]) -> (Vec<u8>, [i32; 4]) {
        let painter = &mut self.painter;
        let mut pixels = crate::text::canvas(width, height, [pixel[2], pixel[1], pixel[0]]);
        let committed = format!("確定:{}", self.committed);
        crate::text::draw(
            painter,
            &mut pixels,
            width,
            &committed,
            TEXT_LEFT,
            COMMITTED_TOP,
            TEXT_LINE,
            TEXT,
        );
        let label = crate::text::draw(
            painter,
            &mut pixels,
            width,
            "入力中:",
            TEXT_LEFT,
            PREEDIT_TOP,
            TEXT_LINE,
            TEXT,
        );
        let x = TEXT_LEFT + label;
        let drawn = crate::text::draw(
            painter,
            &mut pixels,
            width,
            &self.preedit,
            x,
            PREEDIT_TOP,
            TEXT_LINE,
            TEXT,
        );
        if drawn > 0 {
            crate::text::fill(
                &mut pixels,
                width,
                (x, PREEDIT_TOP + TEXT_LINE - 3, drawn, 1),
                TEXT,
            );
        }
        (pixels, [x + drawn, PREEDIT_TOP, 2, TEXT_LINE])
    }
}

#[cfg(test)]
mod tests {
    use super::parse_content_type;

    #[test]
    fn a_content_type_is_read_from_names_and_numbers() {
        assert_eq!(parse_content_type("normal"), Ok((0, 0)));
        assert_eq!(
            parse_content_type("password,hidden-text,sensitive-data"),
            Ok((0xc0, 8))
        );
        assert_eq!(parse_content_type("pin 0x80"), Ok((0x80, 9)));
        assert_eq!(parse_content_type("13,512"), Ok((0x200, 13)));
        assert!(parse_content_type("").is_err());
        assert!(parse_content_type("secret").is_err());
        assert!(parse_content_type("password,bold").is_err());
    }
}
