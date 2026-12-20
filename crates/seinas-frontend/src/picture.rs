//! Seinas が描く飾りの絵(タイトルバーと影)。pixman のイメージを 1 つだけ持つ。
//!
//! Smithay の `MemoryRenderBuffer` は、元のバイト列と、レンダラーのテクスチャ(そのコピー)の 2 つを持つ。飾りの絵は、
//! 作った後に書き換えないので、テクスチャだけを持つ。

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                texture::{TextureBuffer, TextureRenderElement},
                Kind,
            },
            pixman::{PixmanRenderer, PixmanTexture},
        },
    },
    utils::{Rectangle, Transform},
};
use tracing::warn;

/// 飾りの絵を描く要素。
pub type PictureElement = TextureRenderElement<PixmanTexture>;

/// 飾りの絵 1 つ(ARGB、不透明度を掛けた形)。
pub struct Picture(TextureBuffer<PixmanTexture>);

impl Picture {
    /// 大きさ `w` × `h` の絵 `pixels` から、テクスチャを作る。できなければ(メモリー不足など)None。
    pub fn new(renderer: &mut PixmanRenderer, pixels: &[u8], w: i32, h: i32) -> Option<Self> {
        TextureBuffer::from_memory(
            renderer,
            pixels,
            Fourcc::Argb8888,
            (w, h),
            false,
            1,
            Transform::Normal,
            None,
        )
        .map_err(|e| warn!("failed to prepare a window decoration: {e}"))
        .ok()
        .map(Picture)
    }

    /// 絵の、左から `from` ピクセル目からの、左上の `w` × `h` を、画面の `at` に置く要素。
    pub fn part(&self, at: (i32, i32), from: i32, w: i32, h: i32) -> PictureElement {
        // 拡大率は 1 なので、絵の大きさと画面の上の大きさは同じ。
        TextureRenderElement::from_texture_buffer(
            (f64::from(at.0), f64::from(at.1)),
            &self.0,
            None,
            Some(Rectangle::new(
                (f64::from(from), 0.0).into(),
                (f64::from(w), f64::from(h)).into(),
            )),
            Some((w, h).into()),
            Kind::Unspecified,
        )
    }
}
