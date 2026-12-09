//! 每帧都要做的两种贴图：整数位置贴图、带仿射变换的双线性贴图。
//!
//! tiny-skia 的通用管线在这两种场景下约 7–15 ns/像素，200% 缩放时一帧要 8 ms 以上，
//! 所以这里用整数运算单独实现：全透明像素直接跳过，不透明像素直接拷贝，
//! 其余用 SWAR（一个 u32 同时算两个通道）做预乘 alpha 混合。
//! 像素格式与 `sprite` 一致：预乘 BGRA，按小端读成 u32 时 alpha 在最高字节。

use tiny_skia::{Pixmap, Transform};

const LOW: u32 = 0x00FF_00FF;

#[inline]
fn load(data: &[u8], index: usize) -> u32 {
    let i = index * 4;
    u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]])
}

#[inline]
fn store(data: &mut [u8], index: usize, px: u32) {
    data[index * 4..index * 4 + 4].copy_from_slice(&px.to_le_bytes());
}

/// 各通道乘以 `w / 256`（`w` ∈ 0..=256）。
#[inline]
fn scale(px: u32, w: u32) -> u32 {
    let rb = (((px & LOW) * w) >> 8) & LOW;
    let ag = ((((px >> 8) & LOW) * w) >> 8) & LOW;
    rb | (ag << 8)
}

/// `p` 与 `q` 按 `w / 256` 插值。
#[inline]
fn lerp(p: u32, q: u32, w: u32) -> u32 {
    let iw = 256 - w;
    let rb = (((p & LOW) * iw + (q & LOW) * w) >> 8) & LOW;
    let ag = ((((p >> 8) & LOW) * iw + ((q >> 8) & LOW) * w) >> 8) & LOW;
    rb | (ag << 8)
}

/// 预乘 src-over。
#[inline]
fn over(src: u32, dst: u32) -> u32 {
    let sa = src >> 24;
    match sa {
        255 => src,
        0 => dst,
        _ => src + scale(dst, 256 - sa),
    }
}

/// 把 `src` 以左上角 `(x, y)` 贴到 `dst` 上。
pub fn blit_over(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32) {
    let (dw, dh) = (to_i32(dst.width()), to_i32(dst.height()));
    let (sw, sh) = (to_i32(src.width()), to_i32(src.height()));
    let (x0, y0) = (x.max(0), y.max(0));
    let (x1, y1) = ((x + sw).min(dw), (y + sh).min(dh));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let src_px = src.data().as_chunks::<4>().0;
    let dst_px = dst.data_mut().as_chunks_mut::<4>().0;
    let (sw_u, dw_u) = (to_usize(sw), to_usize(dw));
    let (sx0, dx0, len) = (to_usize(x0 - x), to_usize(x0), to_usize(x1 - x0));
    for row in y0..y1 {
        let s_start = to_usize(row - y) * sw_u + sx0;
        let d_start = to_usize(row) * dw_u + dx0;
        let s_row = &src_px[s_start..s_start + len];
        let d_row = &mut dst_px[d_start..d_start + len];
        for (&sb, db) in s_row.iter().zip(d_row.iter_mut()) {
            let s = u32::from_le_bytes(sb);
            let sa = s >> 24;
            if sa == 0 {
                continue;
            }
            if sa == 255 {
                *db = sb;
            } else {
                *db = over(s, u32::from_le_bytes(*db)).to_le_bytes();
            }
        }
    }
}

/// 以仿射变换 `to_dst`（源像素坐标 → 目标像素坐标）把 `src` 双线性采样后贴到 `dst`。
/// `opacity` ∈ 0–1。
pub fn draw_affine(dst: &mut Pixmap, src: &Pixmap, to_dst: Transform, opacity: f32) {
    draw_affine_slice(dst, src.data(), src.width(), src.height(), to_dst, opacity);
}

/// 与 [`draw_affine`] 相同，但直接读取调用方提供的预乘 BGRA 切片（零分配、零拷贝）。
pub fn draw_affine_slice(
    dst: &mut Pixmap,
    src_data: &[u8],
    src_w: u32,
    src_h: u32,
    to_dst: Transform,
    opacity: f32,
) {
    if opacity <= 0.0 || src_w == 0 || src_h == 0 {
        return;
    }
    let src_px = src_data.as_chunks::<4>().0;
    let sw_u = src_w as usize;
    let sh_u = src_h as usize;
    if src_px.len() < sw_u.saturating_mul(sh_u) {
        return;
    }
    let Some(inv) = to_dst.invert() else { return };
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "不透明度 0–1"
    )]
    let op = (opacity.clamp(0.0, 1.0) * 256.0).round() as u32;
    let (sw, sh) = (to_i32(src_w), to_i32(src_h));
    let Some((x0, y0, x1, y1)) = dest_bounds(dst, to_dst, sw, sh) else {
        return;
    };

    const ONE: f32 = 65536.0;
    #[allow(clippy::cast_possible_truncation, reason = "定点数，坐标远小于 32768")]
    let (step_x, step_y) = ((inv.sx * ONE) as i32, (inv.ky * ONE) as i32);
    let dw = to_usize(to_i32(dst.width()));
    let dst_px = dst.data_mut().as_chunks_mut::<4>().0;
    // 四个采样点都在图内的范围：0 <= ix < sw-1，0 <= iy < sh-1（用无符号比较一次判断两端）。
    #[allow(clippy::cast_sign_loss, reason = "宽高至少为 1")]
    let (inner_w, inner_h) = ((sw - 1) as u32, (sh - 1) as u32);
    #[allow(clippy::cast_precision_loss, reason = "图片不超过 4096")]
    let (sw_f, sh_f) = (sw as f32, sh as f32);
    for row in y0..y1 {
        #[allow(clippy::cast_precision_loss, reason = "坐标远小于 2^24")]
        let cy = row as f32 + 0.5;
        // 按行把列区间裁剪到源图 [-1, sw) × [-1, sh) 内，跳过旋转后包围盒的空白角。
        let mut lo = x0;
        let mut hi = x1;
        if !clip_linear_span(
            inv.sx,
            inv.kx * cy + inv.tx - 0.5,
            -1.0,
            sw_f,
            &mut lo,
            &mut hi,
        ) || !clip_linear_span(
            inv.ky,
            inv.sy * cy + inv.ty - 0.5,
            -1.0,
            sh_f,
            &mut lo,
            &mut hi,
        ) {
            continue;
        }
        #[allow(clippy::cast_precision_loss, reason = "坐标远小于 2^24")]
        let cx = lo as f32 + 0.5;
        let sx = inv.sx * cx + inv.kx * cy + inv.tx - 0.5;
        let sy = inv.ky * cx + inv.sy * cy + inv.ty - 0.5;
        #[allow(clippy::cast_possible_truncation, reason = "定点数，坐标远小于 32768")]
        let (mut fx, mut fy) = ((sx * ONE) as i32, (sy * ONE) as i32);
        let d_start = to_usize(row) * dw + to_usize(lo);
        let d_row = &mut dst_px[d_start..d_start + to_usize(hi - lo)];
        for db in d_row {
            let (cur_fx, cur_fy) = (fx, fy);
            fx = fx.wrapping_add(step_x);
            fy = fy.wrapping_add(step_y);
            let (ix, iy) = (cur_fx >> 16, cur_fy >> 16);
            #[allow(clippy::cast_sign_loss, reason = "负数转无符号后必然越界，正好被排除")]
            let [a, b, c, d] = if (ix as u32) < inner_w && (iy as u32) < inner_h {
                let i = to_usize(iy) * sw_u + to_usize(ix);
                let j = i + sw_u;
                [
                    u32::from_le_bytes(src_px[i]),
                    u32::from_le_bytes(src_px[i + 1]),
                    u32::from_le_bytes(src_px[j]),
                    u32::from_le_bytes(src_px[j + 1]),
                ]
            } else if ix >= -1 && iy >= -1 && ix < sw && iy < sh {
                let texel = |x: i32, y: i32| {
                    if x < 0 || y < 0 || x >= sw || y >= sh {
                        0
                    } else {
                        u32::from_le_bytes(src_px[to_usize(y) * sw_u + to_usize(x)])
                    }
                };
                [
                    texel(ix, iy),
                    texel(ix + 1, iy),
                    texel(ix, iy + 1),
                    texel(ix + 1, iy + 1),
                ]
            } else {
                continue;
            };
            if (a | b | c | d) >> 24 == 0 {
                continue;
            }
            #[allow(clippy::cast_sign_loss, reason = "取低 8 位作为权重")]
            let (wx, wy) = (((cur_fx >> 8) & 0xFF) as u32, ((cur_fy >> 8) & 0xFF) as u32);
            let mut s = lerp(lerp(a, b, wx), lerp(c, d, wx), wy);
            if op < 256 {
                s = scale(s, op);
            }
            let sa = s >> 24;
            if sa == 0 {
                continue;
            }
            if sa == 255 {
                *db = s.to_le_bytes();
            } else {
                *db = over(s, u32::from_le_bytes(*db)).to_le_bytes();
            }
        }
    }
}

/// 求解 `lo <= col < hi` 中满足 `min_v <= a * (col + 0.5) + b < max_v` 的保守整数区间。
fn clip_linear_span(a: f32, b: f32, min_v: f32, max_v: f32, lo: &mut i32, hi: &mut i32) -> bool {
    if a.abs() < 1e-6 {
        return b >= min_v - 1.0 && b <= max_v + 1.0;
    }
    let t0 = (min_v - b) / a - 0.5;
    let t1 = (max_v - b) / a - 0.5;
    let (c_min, c_max) = if t0 <= t1 { (t0, t1) } else { (t1, t0) };
    #[allow(clippy::cast_possible_truncation, reason = "列范围裁剪后在画布内")]
    let new_lo = (c_min.floor() as i32 - 1).max(*lo);
    #[allow(clippy::cast_possible_truncation, reason = "列范围裁剪后在画布内")]
    let new_hi = (c_max.ceil() as i32 + 1).min(*hi);
    *lo = new_lo;
    *hi = new_hi;
    new_lo < new_hi
}

/// 抗锯齿圆环：按像素到圆心的距离直接算覆盖率，只遍历环带附近的像素。
/// `color` 为满覆盖时的预乘 BGRA。
pub fn stroke_ring(dst: &mut Pixmap, center: (f32, f32), radius: f32, width: f32, color: u32) {
    let (cx, cy) = center;
    let half = width / 2.0;
    let (outer, inner) = (radius + half + 1.0, (radius - half - 1.0).max(0.0));
    let (dw, dh) = (to_i32(dst.width()), to_i32(dst.height()));
    #[allow(clippy::cast_possible_truncation, reason = "坐标在输出范围附近")]
    let (y0, y1) = (
        ((cy - outer).floor() as i32).max(0),
        ((cy + outer).ceil() as i32).min(dh),
    );
    let data = dst.data_mut();
    for y in y0..y1 {
        #[allow(clippy::cast_precision_loss, reason = "坐标远小于 2^24")]
        let dy = y as f32 + 0.5 - cy;
        let outer_x = (outer * outer - dy * dy).max(0.0).sqrt();
        let inner_x = if dy.abs() < inner {
            (inner * inner - dy * dy).sqrt()
        } else {
            0.0
        };
        for (from, to) in [(cx - outer_x, cx - inner_x), (cx + inner_x, cx + outer_x)] {
            #[allow(clippy::cast_possible_truncation, reason = "坐标在输出范围附近")]
            let (x0, x1) = ((from.floor() as i32).max(0), (to.ceil() as i32).min(dw));
            for x in x0..x1 {
                #[allow(clippy::cast_precision_loss, reason = "坐标远小于 2^24")]
                let dx = x as f32 + 0.5 - cx;
                let coverage =
                    (half + 0.5 - ((dx * dx + dy * dy).sqrt() - radius).abs()).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "覆盖率 0–1"
                )]
                let w = (coverage * 256.0) as u32;
                let i = to_usize(y) * to_usize(dw) + to_usize(x);
                store(data, i, over(scale(color, w), load(data, i)));
            }
        }
    }
}

/// 变换后源图在目标中的像素范围（已裁剪到目标内）。
fn dest_bounds(dst: &Pixmap, t: Transform, sw: i32, sh: i32) -> Option<(i32, i32, i32, i32)> {
    #[allow(clippy::cast_precision_loss, reason = "图片不超过 4096")]
    let corners = [
        (0.0, 0.0),
        (sw as f32, 0.0),
        (0.0, sh as f32),
        (sw as f32, sh as f32),
    ];
    let mapped = corners.map(|(x, y)| (t.sx * x + t.kx * y + t.tx, t.ky * x + t.sy * y + t.ty));
    let min_x = mapped.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let max_x = mapped.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
    let min_y = mapped.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let max_y = mapped.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    if !(min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite()) {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "已检查有限，坐标在输出范围附近"
    )]
    let (x0, y0) = (
        (min_x.floor() as i32 - 1).max(0),
        (min_y.floor() as i32 - 1).max(0),
    );
    #[allow(
        clippy::cast_possible_truncation,
        reason = "已检查有限，坐标在输出范围附近"
    )]
    let (x1, y1) = (
        (max_x.ceil() as i32 + 1).min(to_i32(dst.width())),
        (max_y.ceil() as i32 + 1).min(to_i32(dst.height())),
    );
    (x0 < x1 && y0 < y1).then_some((x0, y0, x1, y1))
}

fn to_i32(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

fn to_usize(v: i32) -> usize {
    usize::try_from(v).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixmap(w: u32, h: u32, px: [u8; 4]) -> Pixmap {
        let mut p = Pixmap::new(w, h).unwrap();
        for c in p.data_mut().as_chunks_mut::<4>().0 {
            *c = px;
        }
        p
    }

    #[test]
    fn over_matches_premultiplied_formula() {
        let mut dst = pixmap(1, 1, [200, 100, 50, 255]);
        blit_over(&mut dst, &pixmap(1, 1, [64, 0, 0, 128]), 0, 0);
        let d = dst.data();
        assert!((i32::from(d[0]) - (64 + 200 * 127 / 255)).abs() <= 1);
        assert_eq!(d[3], 255);
    }

    #[test]
    fn identity_affine_equals_blit() {
        let mut src = Pixmap::new(4, 3).unwrap();
        for (i, c) in src.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let a = (i * 20) as u8;
            *c = [a / 2, a / 3, a, a];
        }
        let mut a = pixmap(8, 8, [10, 20, 30, 255]);
        let mut b = a.clone();
        blit_over(&mut a, &src, 2, 3);
        draw_affine(&mut b, &src, Transform::from_translate(2.0, 3.0), 1.0);
        let diff = a
            .data()
            .iter()
            .zip(b.data())
            .map(|(x, y)| x.abs_diff(*y))
            .max();
        assert!(diff <= Some(1), "差异 {diff:?}");
    }

    #[test]
    fn clips_outside_target() {
        let mut dst = pixmap(4, 4, [0, 0, 0, 0]);
        let src = pixmap(4, 4, [255, 255, 255, 255]);
        blit_over(&mut dst, &src, -2, -2);
        draw_affine(
            &mut dst,
            &src,
            Transform::from_translate(3.0, 3.0).pre_rotate(30.0),
            0.5,
        );
        assert_eq!(dst.data()[3], 255);
    }
}
