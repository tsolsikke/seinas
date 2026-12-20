//! クライアントごとの、消されていないオブジェクトの数と、数の上限。
//!
//! 上限の値と越えたときの扱いは、ポップアップは `popup.rs` と `docs/window-placement.md` の「ポップアップの上限」、
//! ウィンドウは同じ文書の「ウィンドウの上限」にある。

use std::collections::HashMap;

use smithay::reexports::wayland_server::{
    backend::{protocol::ProtocolError, ClientId, ObjectId},
    Client, DisplayHandle, Resource,
};
use tracing::warn;

/// クライアントごとの、飾り(タイトルバー・枠・影)を Seinas が描くウィンドウの数の上限。これを越えるウィンドウの
/// 装飾の取り決めには、client_side と答える(飾りの絵のメモリーを抑えるため)。
pub const MAX_DECORATED_WINDOWS_PER_CLIENT: usize = 256;

/// クライアントごとの、消されていない xdg_toplevel の数の上限(強制の上限。飾りの有無は問わない)。越えたら接続を切る。
pub const MAX_WINDOWS_PER_CLIENT: usize = 1024;

/// クライアントごとの、消されていないオブジェクトの数。作ったときに足し、destroy のとき(クライアントが去ったときも)に
/// 引く。manager にあたるオブジェクトが複数あっても、クライアントでまとめる。
#[derive(Debug, Default)]
pub struct ClientCounts {
    per_client: HashMap<ClientId, usize>,
    owner: HashMap<ObjectId, ClientId>,
}

impl ClientCounts {
    /// `object` を数に足し、そのクライアントの今の数を返す(クライアントが分からなければ 0)。もう足したものは、足さない。
    pub fn add(&mut self, object: &impl Resource) -> usize {
        let Some(client) = object.client().map(|client| client.id()) else {
            return 0;
        };
        let count = self.per_client.entry(client.clone()).or_default();
        if self.owner.insert(object.id(), client).is_none() {
            *count += 1;
        }
        *count
    }

    /// `object` を足したか。
    pub fn contains(&self, object: &impl Resource) -> bool {
        self.owner.contains_key(&object.id())
    }

    /// `object` のクライアントの、今の数。
    pub fn of_client(&self, object: &impl Resource) -> usize {
        object
            .client()
            .and_then(|client| self.per_client.get(&client.id()).copied())
            .unwrap_or(0)
    }

    /// 消えた `object` を、数から引く。足していないものなら、何もしない。
    pub fn remove(&mut self, object: &impl Resource) {
        let Some(client) = self.owner.remove(&object.id()) else {
            return;
        };
        if let Some(count) = self.per_client.get_mut(&client) {
            *count -= 1;
            if *count == 0 {
                self.per_client.remove(&client);
            }
        }
    }
}

/// 消されていない `interface` のオブジェクトが `limit` を越えたクライアントの接続を切る。
///
/// wayland-server 0.31.14 には wl_display.no_memory を送る口が無いので、理由を付けて切るだけ(クライアントには、接続が
/// 閉じたとだけ見える)。
pub fn disconnect_over_limit(
    display: &DisplayHandle,
    client: &Client,
    limit: usize,
    interface: &str,
) {
    let reason = format!("more than {limit} {interface} objects that are not destroyed");
    warn!("a client was disconnected: it has {reason}");
    client.kill(
        display,
        ProtocolError {
            code: 2,
            object_id: 1,
            object_interface: "wl_display".into(),
            message: reason,
        },
    );
}
