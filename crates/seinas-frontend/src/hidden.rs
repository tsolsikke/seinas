//! 画面に見えないウィンドウを見分ける所。見えないウィンドウは描かず、飾りの絵も持たない。
//!
//! 迷ったら、見えるほうに倒す(描き漏れのほうが、むだに描くより困る)。見えないとするのは、ウィンドウが描く所の全部
//! (飾りの影と、ウィンドウの幾何の外へ出ている面も含む)が、次のどちらかのときだけ。最小化しているウィンドウは、
//! 初めから並べない(`Stack::iter_shown`)。
//!
//! - 画面の外にある。
//! - 手前の 1 つのウィンドウの、不透明な矩形に収まる。いくつかを合わせて隠れる形は、見えるものとして扱う。

use crate::geometry::Size;

/// 画面の上の範囲(左、上、右、下)。クライアントの決める大きさと位置を足しても溢れないよう、i64 で持つ。
pub type Extent = [i64; 4];

/// 2 つの範囲を囲む、いちばん小さい範囲。
pub fn union(a: Extent, b: Extent) -> Extent {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// 手前から順にウィンドウを見ていく間の、不透明な矩形の記録。
pub struct Covers {
    screen: Size,
    opaque: Vec<Extent>,
}

impl Covers {
    pub fn new(screen: Size) -> Self {
        Covers {
            screen,
            opaque: Vec::new(),
        }
    }

    /// 描く所の全部が `extent` のウィンドウが、見えないか。
    pub fn hides(&self, extent: Extent) -> bool {
        // 画面の中の部分だけを見る。
        let [left, top, right, bottom] = [
            extent[0].max(0),
            extent[1].max(0),
            extent[2].min(i64::from(self.screen.w)),
            extent[3].min(i64::from(self.screen.h)),
        ];
        left >= right
            || top >= bottom
            || self.opaque.iter().any(|cover| {
                cover[0] <= left && cover[1] <= top && cover[2] >= right && cover[3] >= bottom
            })
    }

    /// これより奥のウィンドウを隠す、不透明な矩形を足す。
    pub fn add(&mut self, opaque: Extent) {
        self.opaque.push(opaque);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Size = Size::new(640, 480);

    fn covers(opaque: &[Extent]) -> Covers {
        let mut covers = Covers::new(SCREEN);
        for &extent in opaque {
            covers.add(extent);
        }
        covers
    }

    #[test]
    fn a_window_outside_the_screen_is_hidden_and_one_pixel_inside_is_not() {
        let covers = covers(&[]);
        for (outside, inside) in [
            ([-100, 10, 0, 50], [-100, 10, 1, 50]),
            ([640, 10, 700, 50], [639, 10, 700, 50]),
            ([10, -100, 50, 0], [10, -100, 50, 1]),
            ([10, 480, 50, 500], [10, 479, 50, 500]),
        ] {
            assert!(covers.hides(outside), "{outside:?}");
            assert!(!covers.hides(inside), "{inside:?}");
        }
    }

    #[test]
    fn a_window_inside_one_opaque_rectangle_is_hidden_and_one_pixel_out_is_not() {
        let covers = covers(&[[100, 100, 300, 300]]);
        assert!(covers.hides([100, 100, 300, 300]));
        for out in [
            [99, 100, 300, 300],
            [100, 99, 300, 300],
            [100, 100, 301, 300],
            [100, 100, 300, 301],
        ] {
            assert!(!covers.hides(out), "{out:?}");
        }
    }

    #[test]
    fn only_the_part_on_the_screen_has_to_be_covered() {
        // 画面の全部を覆うもの(最大化したウィンドウなど)は、画面からはみ出すウィンドウも隠す。
        let covers = covers(&[[0, 0, 640, 480]]);
        assert!(covers.hides([-50, -50, 5000, 5000]));
    }

    #[test]
    fn rectangles_that_cover_a_window_only_together_do_not_hide_it() {
        let covers = covers(&[[0, 0, 200, 480], [200, 0, 640, 480]]);
        assert!(!covers.hides([100, 100, 300, 300]));
    }

    #[test]
    fn the_union_holds_both() {
        assert_eq!(union([0, 5, 10, 20], [-3, 8, 4, 30]), [-3, 5, 10, 30]);
    }
}
