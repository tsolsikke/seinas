//! タイトルバーと、切り替えの一覧の絵を、描画の要素(Smithay のメモリーのイメージ)にする所。
//!
//! タイトルバーの絵は、タイトル・幅・activated かどうか・ボタンの見た目が変わったときにだけ作り直し、
//! それまでは覚えておいたものを使う。画面に見えないウィンドウの絵は、持たない(`hidden.rs`)。絵そのものは `decoration.rs` の `paint_title_bar` が作る。

use seinas_icons::Icon;
use seinas_text::TextPainter;
use seinas_theme::Rgb;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::element::{
            memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            Kind,
        },
        renderer::pixman::PixmanRenderer,
    },
    utils::Transform,
};
use tracing::warn;

use crate::{
    decoration::{paint_title_bar, TitleLook, ACTIVE_BAR, INACTIVE_BAR, TITLE_BAR_HEIGHT},
    geometry::{Point, Size},
    picture::{Picture, PictureElement},
    switcher_view::{paint_switcher, switcher_layout, SwitcherEntry, SwitcherLayout},
};

/// 1つのウィンドウのタイトルバーの絵と、それを作ったときの条件。
pub struct TitleBar {
    text: String,
    width: i32,
    active: bool,
    look: TitleLook,
    /// アイコンを決めた app_id。
    app_id: String,
    /// 絵の幅(`width` か、[`painted_width`] で抑えた幅)。
    painted: i32,
    /// 絵。作れなければ(メモリー不足など)None で、タイトルバーを描かない。
    picture: Option<Picture>,
}

/// 幅 `width` のタイトルバーの、絵の幅。出力の幅 `screen` までに抑え、越える分は単色で埋める(クライアントが決める幅に
/// 比例して、絵が大きくならないように)。
fn painted_width(width: i32, screen: i32) -> i32 {
    width.min(screen.max(MIN_PAINTED_WIDTH))
}

/// 抑えた絵の幅の下限(とても狭い出力でも、ボタンとタイトルの始まりが入る幅)。
const MIN_PAINTED_WIDTH: i32 = 512;

impl TitleBar {
    /// 幅 `screen` の出力に出す、タイトルバーの絵を作る。`look` は、ボタンの見た目、`icon` は app_id `app_id` のアイコン。角を欠いた所は透けるので、
    /// 不透明度つきの絵(ARGB)にする。
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        renderer: &mut PixmanRenderer,
        painter: &mut TextPainter,
        screen: i32,
        text: &str,
        width: i32,
        active: bool,
        look: TitleLook,
        app_id: &str,
        icon: &Icon,
    ) -> Self {
        let painted = painted_width(width, screen);
        let pixels = paint_title_bar(painter, text, painted, active, look, icon);
        TitleBar {
            text: text.to_owned(),
            width,
            active,
            look,
            app_id: app_id.to_owned(),
            painted,
            picture: Picture::new(renderer, &pixels, painted, TITLE_BAR_HEIGHT),
        }
    }

    /// 同じ条件で作った絵か(作り直さなくてよいか)。
    pub fn matches(
        &self,
        screen: i32,
        text: &str,
        width: i32,
        active: bool,
        look: TitleLook,
        app_id: &str,
    ) -> bool {
        self.text == text
            && self.width == width
            && self.painted == painted_width(width, screen)
            && self.active == active
            && self.look == look
            && self.app_id == app_id
    }

    /// 左上を `location` に置いた、描画の要素:絵と、抑えた幅を埋める単色の矩形(`(x, y, 幅, 高さ)` と色)。
    ///
    /// 幅を抑えた絵は、ボタンの左で切り、ボタンを右の端へ寄せて、間を埋める。ボタンの左は、タイトルの右の余白で、
    /// いつもタイトルバーの色だけなので、切れ目は見えない。
    pub fn elements(&self, location: Point) -> (Vec<PictureElement>, Option<([i32; 4], Rgb)>) {
        let Some(picture) = &self.picture else {
            return Default::default();
        };
        let (x, y, h) = (location.x, location.y, TITLE_BAR_HEIGHT);
        let gap = self.width - self.painted;
        if gap <= 0 {
            return (vec![picture.part((x, y), 0, self.painted, h)], None);
        }
        let buttons = self.look.buttons.width();
        let left = self.painted - buttons;
        let color = if self.active {
            ACTIVE_BAR
        } else {
            INACTIVE_BAR
        };
        (
            vec![
                picture.part((x, y), 0, left, h),
                picture.part((x + left + gap, y), left, buttons, h),
            ],
            Some(([x + left, y, gap, h], color)),
        )
    }
}

/// 切り替えの一覧の絵と、それを作ったときの条件(候補、いまの候補、出力の大きさ)。
pub struct SwitcherImage {
    entries: Vec<SwitcherEntry>,
    current: usize,
    output: Size,
    layout: SwitcherLayout,
    buffer: MemoryRenderBuffer,
}

impl SwitcherImage {
    /// 一覧の絵を作る。候補が無ければNone。
    pub fn new(
        painter: &mut TextPainter,
        entries: Vec<SwitcherEntry>,
        current: usize,
        output: Size,
    ) -> Option<Self> {
        let layout = switcher_layout(entries.len(), current, output)?;
        let pixels = paint_switcher(painter, &entries, current, &layout);
        let size = layout.rect.size;
        Some(SwitcherImage {
            entries,
            current,
            output,
            buffer: MemoryRenderBuffer::from_slice(
                &pixels,
                Fourcc::Xrgb8888,
                (size.w, size.h),
                1,
                Transform::Normal,
                None,
            ),
            layout,
        })
    }

    /// 同じ条件で作った絵か。
    pub fn matches(&self, entries: &[SwitcherEntry], current: usize, output: Size) -> bool {
        self.entries == entries && self.current == current && self.output == output
    }

    /// 出力の上の位置に置いた、描画の要素。
    pub fn element(
        &self,
        renderer: &mut PixmanRenderer,
    ) -> Option<MemoryRenderBufferRenderElement<PixmanRenderer>> {
        let loc = self.layout.rect.loc;
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            (loc.x as f64, loc.y as f64),
            &self.buffer,
            None,
            None,
            None,
            Kind::Unspecified,
        )
        .map_err(|e| warn!("failed to prepare the window list: {e}"))
        .ok()
    }
}
