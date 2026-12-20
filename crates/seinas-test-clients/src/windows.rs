//! テスト用: 1 つの接続から、標準入力の頼みで、多くのウィンドウを出すクライアント。ウィンドウの数の上限と、飾りの絵の
//! 持ち方を確かめるのに使う。どのウィンドウも、同じバッファーを付ける。
//!
//! 引数:`--size WxH`(コンテンツの大きさ。既定は 200x150)、`--color RRGGBB`(既定は 00c0c0)、`--alpha AA`(色の
//! 不透明度を 16 進で。付けると、透けるバッファー(ARGB)にする)。
//!
//! 標準入力の 1 行が 1 つの頼み。ウィンドウの番号は、出した順に 1 から。
//!
//! - `open N`:装飾(server_side)を求めるウィンドウを、N 個出す。`open-plain N`:装飾のオブジェクトを作らない。
//! - `ask K`:ウィンドウ K の装飾に、もう一度 server_side を求める。
//! - `destroy A B`:ウィンドウ A から B までを消す(装飾 → xdg_toplevel → xdg_surface → wl_surface の順)。
//! - `sync`:それまでの頼みをコンポジタが処理し終え、届いた configure に答え終えたら、`windows: synced` を書く。
//!
//! 標準出力:`windows: ready`(つないで、準備ができた)、`windows: K server-side`・`windows: K client-side`
//! (装飾の答えが届くたび)、`windows: synced`。

use std::{
    collections::HashMap,
    io::{BufRead, Write},
    sync::mpsc,
};

use crate::{
    message,
    wire::{connect, make_pool_from, protocol_error, Polled},
};

/// ウィンドウ 1 つのオブジェクトの番号。
struct Window {
    surface: u32,
    xdg_surface: u32,
    toplevel: u32,
    decoration: Option<u32>,
    /// 絵を付けたか。
    drawn: bool,
}

fn say(line: &str) {
    println!("{line}");
    let _ = std::io::stdout().flush();
}

fn parse_hex(text: &str) -> Result<u32, String> {
    u32::from_str_radix(text, 16).map_err(|_| format!("not a hexadecimal number: {text}"))
}

/// コンポジタに切られるまで動く。切られたらtrueを返す。
pub fn run(args: &[String]) -> Result<bool, String> {
    let (mut width, mut height) = (200i32, 150i32);
    let (mut color, mut alpha) = (0x00_c0c0u32, None);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
        match arg.as_str() {
            "--size" => {
                (width, height) = value
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .ok_or_else(|| format!("invalid size: {value}"))?;
            }
            "--color" => color = parse_hex(value)?,
            "--alpha" => alpha = Some(parse_hex(value)?),
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    let mut wire = connect()?;
    wire.list_globals()?;
    let compositor = wire.bind("wl_compositor", 1)?;
    let shm = wire.bind("wl_shm", 1)?;
    let wm_base = wire.bind("xdg_wm_base", 1)?;
    let manager = wire.bind("zxdg_decoration_manager_v1", 1)?;
    // 色は、不透明度を掛けた形(premultiplied)で書く。
    let opacity = alpha.unwrap_or(0xff);
    let pixel = [0, 8, 16]
        .iter()
        .fold(opacity << 24, |pixel, shift| {
            pixel | (((color >> shift) & 0xff) * opacity / 0xff) << shift
        })
        .to_le_bytes();
    let file = make_pool_from(&pixel.repeat(width as usize * height as usize))?;
    let pool = wire.new_id();
    let size = width * height * 4;
    // wl_shm.create_pool(新しい番号、fd、大きさ)
    wire.send_with_fd(
        &message(shm, 0, &[pool.to_le_bytes(), size.to_le_bytes()].concat()),
        std::os::fd::AsRawFd::as_raw_fd(&file),
    )?;
    let buffer = wire.new_id();
    // wl_shm_pool.create_buffer(番号、位置、幅、高さ、stride、形式(0 が ARGB8888、1 が XRGB8888))
    let format = u32::from(alpha.is_none());
    let mut body = buffer.to_le_bytes().to_vec();
    for value in [0, width, height, width * 4] {
        body.extend(value.to_le_bytes());
    }
    body.extend(format.to_le_bytes());
    wire.send(&message(pool, 0, &body))?;

    // 標準入力は、別のスレッドで 1 行ずつ読む。
    let (sender, commands) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    say("windows: ready");

    // 消したウィンドウは None。
    let mut windows: Vec<Option<Window>> = Vec::new();
    // xdg_surface と装飾のオブジェクトの番号から、ウィンドウの番号(0 から)へ。
    let mut owners: HashMap<u32, usize> = HashMap::new();
    let mut syncs: HashMap<u32, bool> = HashMap::new();
    loop {
        match wire.poll_event()? {
            Polled::Closed => return Ok(true),
            Polled::Nothing => {}
            Polled::Event(event) => {
                if let Some(error) = protocol_error(&event) {
                    say(&format!("windows: protocol error {error}"));
                    continue;
                }
                if event.object == wm_base {
                    // xdg_wm_base.ping に pong(3)を返す。
                    let serial = event.u32_at(0).ok_or("a broken ping")?;
                    wire.send(&message(wm_base, 3, &serial.to_le_bytes()))?;
                } else if let Some(again) = syncs.remove(&event.object) {
                    if again {
                        // 1 回目の答えまでに届いた configure には、もう答えた。その commit の処理を、もう 1 往復待つ。
                        let callback = wire.new_id();
                        wire.send(&message(1, 0, &callback.to_le_bytes()))?;
                        syncs.insert(callback, false);
                    } else {
                        say("windows: synced");
                    }
                } else if let Some(&index) = owners.get(&event.object) {
                    let Some(window) = windows[index].as_mut() else {
                        continue;
                    };
                    let value = event.u32_at(0).ok_or("a broken configure")?;
                    if Some(event.object) == window.decoration {
                        let mode = ["?", "client-side", "server-side"];
                        let mode = mode.get(value as usize).unwrap_or(&"?");
                        say(&format!("windows: {} {mode}", index + 1));
                        continue;
                    }
                    // xdg_surface.ack_configure(4)の後、最初なら絵を付けて commit する。
                    wire.send(&message(window.xdg_surface, 4, &value.to_le_bytes()))?;
                    if !window.drawn {
                        window.drawn = true;
                        let attach = [buffer.to_le_bytes(), [0; 4], [0; 4]].concat();
                        wire.send(&message(window.surface, 1, &attach))?;
                        let mut damage = [0u8; 8].to_vec();
                        damage.extend(width.to_le_bytes());
                        damage.extend(height.to_le_bytes());
                        wire.send(&message(window.surface, 2, &damage))?;
                    }
                    wire.send(&message(window.surface, 6, &[]))?;
                }
            }
        }
        while let Ok(line) = commands.try_recv() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let numbers: Vec<usize> = words.iter().skip(1).flat_map(|n| n.parse()).collect();
            match (words.first().copied().unwrap_or(""), &numbers[..]) {
                (command @ ("open" | "open-plain"), &[count]) => {
                    for _ in 0..count {
                        let (surface, xdg_surface, toplevel) =
                            (wire.new_id(), wire.new_id(), wire.new_id());
                        wire.send(&message(compositor, 0, &surface.to_le_bytes()))?;
                        let pair = [xdg_surface.to_le_bytes(), surface.to_le_bytes()].concat();
                        wire.send(&message(wm_base, 2, &pair))?;
                        wire.send(&message(xdg_surface, 1, &toplevel.to_le_bytes()))?;
                        let decoration = if command == "open" {
                            let id = wire.new_id();
                            let pair = [id.to_le_bytes(), toplevel.to_le_bytes()].concat();
                            wire.send(&message(manager, 1, &pair))?;
                            owners.insert(id, windows.len());
                            Some(id)
                        } else {
                            None
                        };
                        wire.send(&message(surface, 6, &[]))?;
                        owners.insert(xdg_surface, windows.len());
                        windows.push(Some(Window {
                            surface,
                            xdg_surface,
                            toplevel,
                            decoration,
                            drawn: false,
                        }));
                    }
                }
                ("ask", &[number]) => {
                    let decoration = windows
                        .get(number.wrapping_sub(1))
                        .and_then(|window| window.as_ref()?.decoration)
                        .ok_or_else(|| format!("no decoration: {line}"))?;
                    // zxdg_toplevel_decoration_v1.set_mode(server_side)
                    wire.send(&message(decoration, 1, &2u32.to_le_bytes()))?;
                }
                ("destroy", &[from, to]) => {
                    for window in windows
                        .get_mut(from.wrapping_sub(1)..to)
                        .ok_or_else(|| format!("no such windows: {line}"))?
                    {
                        let Some(window) = window.take() else {
                            continue;
                        };
                        for object in window.decoration.into_iter().chain([
                            window.toplevel,
                            window.xdg_surface,
                            window.surface,
                        ]) {
                            wire.send(&message(object, 0, &[]))?;
                        }
                    }
                }
                ("sync", []) => {
                    let callback = wire.new_id();
                    wire.send(&message(1, 0, &callback.to_le_bytes()))?;
                    syncs.insert(callback, true);
                }
                _ => return Err(format!("unknown command: {line}")),
            }
        }
    }
}
