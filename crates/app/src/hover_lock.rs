//! 桌宠非透明像素区域悬浮 1 秒显示锁头浮标的状态机与定位计算。

use yume_character::Frame;

const HOVER_DELAY_MS: f64 = 1000.0;
const LEAVE_GRACE_MS: f64 = 350.0;

#[derive(Default)]
pub struct HoverLockState {
    hover_since: Option<f64>,
    leave_since: Option<f64>,
    visible: bool,
}

impl HoverLockState {
    /// 按当前时间戳、光标是否在角色不透明像素或浮标内、是否正在拖动推进状态。
    pub fn step(
        &mut self,
        now_ms: f64,
        over_pet_opaque: bool,
        over_badge: bool,
        dragging: bool,
    ) -> bool {
        if dragging {
            self.hover_since = None;
            self.leave_since = None;
            self.visible = false;
            return false;
        }

        let inside = over_pet_opaque || over_badge;
        if self.visible {
            if inside {
                self.leave_since = None;
                return true;
            }
            let left_at = *self.leave_since.get_or_insert(now_ms);
            if now_ms - left_at >= LEAVE_GRACE_MS {
                self.visible = false;
                self.hover_since = None;
                self.leave_since = None;
            }
            return self.visible;
        }

        if over_pet_opaque {
            let started = *self.hover_since.get_or_insert(now_ms);
            if now_ms - started >= HOVER_DELAY_MS {
                self.visible = true;
                self.leave_since = None;
            }
        } else {
            self.hover_since = None;
        }
        self.visible
    }

    pub fn reset(&mut self) {
        self.hover_since = None;
        self.leave_since = None;
        self.visible = false;
    }
}

/// 判断桌宠窗口本地坐标 `(local_x, local_y)` 是否落在非透明像素范围内。
#[must_use]
pub fn frame_alpha_opaque(frame: &Frame, local_x: i32, local_y: i32) -> bool {
    bgra_alpha_opaque(
        frame.bgra(),
        frame.width(),
        frame.height(),
        local_x,
        local_y,
    )
}

fn bgra_alpha_opaque(data: &[u8], width: u32, height: u32, local_x: i32, local_y: i32) -> bool {
    if local_x < 0 || local_y < 0 {
        return false;
    }
    let Ok(x) = u32::try_from(local_x) else {
        return false;
    };
    let Ok(y) = u32::try_from(local_y) else {
        return false;
    };
    if x >= width || y >= height {
        return false;
    }
    let idx = ((y * width + x) * 4 + 3) as usize;
    data.get(idx).is_some_and(|&a| a > 0)
}

/// 计算悬浮锁头图标在虚拟桌面上的固定位置：桌宠窗口底边正中偏上（不随角色点头或缩放帧轮廓抖动）。
#[must_use]
pub fn badge_position(win_pos: (i32, i32), win_size: (i32, i32), badge_size: i32) -> (i32, i32) {
    let (wx, wy) = win_pos;
    let (ww, wh) = win_size;
    (
        wx + (ww - badge_size) / 2,
        wy + (wh - badge_size - 8).max(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_anchors_at_bottom_center() {
        assert_eq!(badge_position((100, 200), (400, 500), 36), (282, 656));
    }

    #[test]
    fn hover_waits_one_second_and_survives_moving_onto_badge() {
        let mut s = HoverLockState::default();
        assert!(!s.step(0.0, false, false, false));
        assert!(!s.step(100.0, true, false, false));
        assert!(!s.step(1099.0, true, false, false));
        assert!(s.step(1100.0, true, false, false));
        // 移出角色进入浮标区域保持显示
        assert!(s.step(1300.0, false, true, false));
        // 离开二者先宽限，满 350ms 后隐藏
        assert!(s.step(1400.0, false, false, false));
        assert!(s.step(1749.0, false, false, false));
        assert!(!s.step(1750.0, false, false, false));
        // 重新悬停满 1s 再由拖动立即关闭
        assert!(!s.step(2000.0, true, false, false));
        assert!(s.step(3000.0, true, false, false));
        assert!(!s.step(3010.0, true, false, true));
    }

    #[test]
    fn opaque_check_matches_alpha_channel() {
        let mut buf = vec![0u8; 4 * 4 * 4];
        buf[(2 * 4 + 1) * 4 + 3] = 200;
        assert!(!bgra_alpha_opaque(&buf, 4, 4, 0, 0));
        assert!(bgra_alpha_opaque(&buf, 4, 4, 1, 2));
        assert!(!bgra_alpha_opaque(&buf, 4, 4, -1, 0));
        assert!(!bgra_alpha_opaque(&buf, 4, 4, 4, 2));
    }
}
