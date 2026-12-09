//! 尾巴蒙皮分段。相邻的带状片段沿同一条弯曲链绘制，关节只改变方向。

use super::blend;
use tiny_skia::{Pixmap, Point, Transform};

const SEGMENT_COUNT: usize = 5;
const JOINT_OVERLAP: u32 = 3;

pub fn draw(
    target: &mut Pixmap,
    source: &Pixmap,
    (x, y): (i32, i32),
    root: Transform,
    anchor: Option<Point>,
    angles: [f64; 5],
) {
    let height = source.height();
    if height < SEGMENT_COUNT as u32 {
        blend::draw_affine(target, source, root.pre_translate(x as f32, y as f32), 1.0);
        return;
    }

    let center_x = source.width() as f32 * 0.5;
    let mut joint =
        anchor.unwrap_or_else(|| Point::from_xy(x as f32 + center_x, y as f32 + height as f32));
    root.map_point(&mut joint);

    for (index, angle) in angles.into_iter().enumerate() {
        let top = height - ((index + 1) as u32 * height / SEGMENT_COUNT as u32);
        let bottom = height - (index as u32 * height / SEGMENT_COUNT as u32);
        let clip_top = top.saturating_sub(JOINT_OVERLAP);
        let clip_bottom = (bottom + JOINT_OVERLAP).min(height);
        let Some(mut segment) = Pixmap::new(source.width(), clip_bottom - clip_top) else {
            return;
        };
        copy_rows(source, &mut segment, clip_top, clip_bottom);

        let radians = (angle * std::f64::consts::PI / 180.0) as f32;
        let (sin, cos) = radians.sin_cos();
        let joint_y = (bottom - clip_top) as f32;
        let transform = Transform::from_row(
            cos,
            sin,
            -sin,
            cos,
            joint.x - cos * center_x + sin * joint_y,
            joint.y - sin * center_x - cos * joint_y,
        );
        blend::draw_affine(target, &segment, transform, 1.0);

        let length = (bottom - top) as f32;
        joint.x += sin * length;
        joint.y -= cos * length;
    }
}

fn copy_rows(source: &Pixmap, target: &mut Pixmap, top: u32, bottom: u32) {
    let stride = source.width() as usize * 4;
    let source_pixels = source.data();
    let target_pixels = target.data_mut();
    let source_start = top as usize * stride;
    let target_length = (bottom - top) as usize * stride;
    target_pixels[..target_length]
        .copy_from_slice(&source_pixels[source_start..source_start + target_length]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Color;

    #[test]
    fn tail_tip_follows_the_root_through_the_joint_chain() {
        let Some(mut source) = Pixmap::new(12, 120) else {
            assert!(Pixmap::new(12, 120).is_some());
            return;
        };
        source.fill(Color::WHITE);
        let Some(mut target) = Pixmap::new(220, 180) else {
            assert!(Pixmap::new(220, 180).is_some());
            return;
        };
        draw(
            &mut target,
            &source,
            (20, 15),
            Transform::identity(),
            Some(Point::from_xy(46.0, 135.0)),
            [0.0, 0.0, 15.0, 30.0, 45.0],
        );

        assert!(alpha_at(&target, 46, 134) > 0, "root stays anchored");
        assert!(alpha_at(&target, 81, 28) > 0, "tip follows the joint chain");
        assert_eq!(alpha_at(&target, 46, 28), 0, "tip follows, not the root");
    }

    fn alpha_at(pixmap: &Pixmap, x: u32, y: u32) -> u8 {
        let offset = ((y * pixmap.width() + x) * 4 + 3) as usize;
        pixmap.data()[offset]
    }
}
