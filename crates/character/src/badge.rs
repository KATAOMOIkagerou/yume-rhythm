//! 桌宠悬浮锁定/解锁图标浮标绘制（预乘 BGRA 字节缓冲）。

use crate::sprite::bgra_color;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// 绘制悬浮锁定浮标（`size × size` 预乘 BGRA）。
#[must_use]
pub fn render_lock_badge(size: u32, locked: bool, hovered: bool) -> Vec<u8> {
    let side = size.max(16);
    let Some(mut pixmap) = Pixmap::new(side, side) else {
        return vec![0; (side * side * 4) as usize];
    };
    #[allow(clippy::cast_precision_loss, reason = "浮标尺寸不超过几百像素")]
    let s = side as f32;
    let c = s * 0.5;
    let r = s * 0.41;

    // 投影
    let mut shadow_paint = Paint::default();
    shadow_paint.set_color(bgra_color(0, 0, 0, if hovered { 64 } else { 44 }));
    shadow_paint.anti_alias = true;
    if let Some(shadow) = circle_path(c, c + s * 0.04, r) {
        pixmap.fill_path(
            &shadow,
            &shadow_paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    // 圆形底托：锁定时带轻微樱粉高亮，未锁定为清透浅底
    let bg = match (locked, hovered) {
        (true, true) => bgra_color(252, 232, 241, 248),
        (true, false) => bgra_color(255, 245, 250, 238),
        (false, true) => bgra_color(255, 255, 255, 248),
        (false, false) => bgra_color(252, 249, 251, 232),
    };
    let mut bg_paint = Paint::default();
    bg_paint.set_color(bg);
    bg_paint.anti_alias = true;
    if let Some(circle) = circle_path(c, c, r) {
        pixmap.fill_path(
            &circle,
            &bg_paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );

        let border_col = if locked {
            bgra_color(214, 85, 140, if hovered { 255 } else { 220 })
        } else if hovered {
            bgra_color(214, 85, 140, 200)
        } else {
            bgra_color(196, 180, 192, 210)
        };
        let mut border_paint = Paint::default();
        border_paint.set_color(border_col);
        border_paint.anti_alias = true;
        let stroke = Stroke {
            width: (s * 0.045).max(1.2),
            ..Stroke::default()
        };
        pixmap.stroke_path(&circle, &border_paint, &stroke, Transform::identity(), None);
    }

    let ink = if locked {
        bgra_color(202, 58, 120, 255)
    } else if hovered {
        bgra_color(184, 52, 110, 255)
    } else {
        bgra_color(84, 72, 94, 245)
    };
    draw_padlock(&mut pixmap, s, ink, locked);
    pixmap.take()
}

fn draw_padlock(pixmap: &mut Pixmap, s: f32, ink: tiny_skia::Color, locked: bool) {
    let cx = s * 0.5;
    let body_w = s * 0.38;
    let body_h = s * 0.30;
    let body_x = cx - body_w * 0.5;
    let body_y = s * 0.48;

    // 锁体圆角矩形
    if let Some(body) = rounded_rect_path(body_x, body_y, body_w, body_h, s * 0.06) {
        let mut paint = Paint::default();
        paint.set_color(ink);
        paint.anti_alias = true;
        pixmap.fill_path(
            &body,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    // 锁孔小竖点（白色镂空效果）
    if let Some(hole) = circle_path(cx, body_y + body_h * 0.50, s * 0.042) {
        let mut paint = Paint::default();
        paint.set_color(bgra_color(255, 255, 255, 235));
        paint.anti_alias = true;
        pixmap.fill_path(
            &hole,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    // 锁梁 U 形圆弧：闭锁贴合锁体，解锁时右上翘起一段展示开锁形态
    let shackle_r = body_w * 0.31;
    let arc_cy = body_y - shackle_r * 0.42;
    let shift_x = if locked { 0.0 } else { shackle_r * 0.58 };
    let lift_y = if locked { 0.0 } else { s * 0.07 };
    let left_x = cx - shackle_r + shift_x;
    let right_x = cx + shackle_r + shift_x;

    let mut pb = PathBuilder::new();
    if locked {
        pb.move_to(left_x, body_y + s * 0.01);
        pb.line_to(left_x, arc_cy);
        pb.cubic_to(
            left_x,
            arc_cy - shackle_r * 1.15,
            right_x,
            arc_cy - shackle_r * 1.15,
            right_x,
            arc_cy,
        );
        pb.line_to(right_x, body_y + s * 0.01);
    } else {
        pb.move_to(cx - shackle_r, body_y + s * 0.01);
        pb.line_to(cx - shackle_r, arc_cy - lift_y);
        pb.cubic_to(
            cx - shackle_r,
            arc_cy - lift_y - shackle_r * 1.15,
            right_x,
            arc_cy - lift_y - shackle_r * 1.15,
            right_x,
            arc_cy - lift_y * 0.4,
        );
    }
    if let Some(shackle) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(ink);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: (s * 0.068).max(1.8),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&shackle, &paint, &stroke, Transform::identity(), None);
    }
}

fn circle_path(cx: f32, cy: f32, r: f32) -> Option<tiny_skia::Path> {
    PathBuilder::from_circle(cx, cy, r)
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h * 0.5);
    let k = r * 0.552_284_8;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_and_unlock_badges_render_distinct_non_empty_pixels() {
        let a = render_lock_badge(36, false, false);
        let b = render_lock_badge(36, true, false);
        let c = render_lock_badge(36, true, true);
        assert_eq!(a.len(), 36 * 36 * 4);
        assert!(a.as_chunks::<4>().0.iter().any(|px| px[3] > 200));
        assert_ne!(a, b);
        assert_ne!(b, c);
    }
}
