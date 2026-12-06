//! 角色动作：节拍弹跳、锁拍点头、呼吸律动、打瞌睡下垂、节拍光环（功能清单第 8 节）。
//!
//! 物理模型每帧推进一次。输出单位是**屏幕像素**
//! （缩放 100% 时），渲染时再按角色包的 `display_scale` 换算成画布像素。

pub mod blink;
pub mod easing;
pub mod notes;
#[cfg(test)]
mod tests;

use crate::pack::manifest::Motion;
use yume_beat::{MotionFrame, locked_beat_nod};
use yume_core::Random;
use yume_core::derive::PetScene;
use yume_core::model::settings::HeadBeatStyle;

/// 物理参数按 60 fps 的帧间隔标定。
const FRAME_MS: f64 = 16.667;
/// 单帧最大步长，避免卡顿后弹簧爆冲。
const MAX_DT_MS: f64 = 48.0;
/// 点头位移放大 1.45 倍显示。
const NOD_VISUAL_SCALE: f64 = 1.45;
/// 尾巴待机时自然停在身体右侧的角度（度）。
const TAIL_IDLE_DEG: f64 = 52.0;
/// 尾巴跟拍时在身体左/右两侧停留的基准角度（度）。
const TAIL_BEAT_DEG: f64 = 52.0;

/// 某一帧的姿态。位移单位为屏幕像素，角度单位为度。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub head_x: f64,
    pub head_y: f64,
    pub head_rotation: f64,
    pub head_scale_x: f64,
    pub head_scale_y: f64,
    pub body_x: f64,
    pub body_y: f64,
    pub body_scale_x: f64,
    pub body_scale_y: f64,
    pub wings_y: f64,
    pub wings_scale_x: f64,
    pub wings_scale_y: f64,
    pub wing_left_rotation: f64,
    pub wing_right_rotation: f64,
    pub tail_y: f64,
    pub tail_rotation: f64,
    pub cat_ears_x: f64,
    pub cat_ears_y: f64,
    pub cat_ears_rotation: f64,
    pub cat_ears_scale_x: f64,
    pub cat_ears_scale_y: f64,
    pub halo_x: f64,
    pub halo_y: f64,
    pub halo_rotation: f64,
    pub halo_scale: f64,
    /// 节拍光环进度（已缓动，0–1）。`None` 表示不显示。
    pub ring: Option<f64>,
}

/// 本帧是否触发了一次节拍（用于生成音符）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    pub pose: Pose,
    pub beat: bool,
}

#[derive(Clone, Debug)]
pub struct Rig {
    head_y: f64,
    head_vy: f64,
    head_rot: f64,
    head_vrot: f64,
    sway_x: f64,
    sway_vx: f64,
    tail_rot: f64,
    tail_vrot: f64,
    wing_fold: f64,
    wing_vfold: f64,
    halo_lag_x: f64,
    halo_lag_y: f64,
    beat_sign: f64,
    beat_active: bool,
    scale_pulse: f64,
    scale_v: f64,
    squash_y: f64,
    doze_blend: f64,
    hit_strength: f64,
    ring_progress: f64,
    prev_beats: Option<u32>,
    last_time: Option<f64>,
}

impl Default for Rig {
    fn default() -> Self {
        Self {
            head_y: 0.0,
            head_vy: 0.0,
            head_rot: 0.0,
            head_vrot: 0.0,
            sway_x: 0.0,
            sway_vx: 0.0,
            tail_rot: TAIL_IDLE_DEG,
            tail_vrot: 0.0,
            wing_fold: 0.0,
            wing_vfold: 0.0,
            halo_lag_x: 0.0,
            halo_lag_y: 0.0,
            beat_sign: 1.0,
            beat_active: false,
            scale_pulse: 1.0,
            scale_v: 0.0,
            squash_y: 1.0,
            doze_blend: 0.0,
            hit_strength: 1.8,
            ring_progress: 1.0,
            prev_beats: None,
            last_time: None,
        }
    }
}

impl Rig {
    /// 推进一帧。`ring_ms` 是光环扩散时长。
    pub fn step(
        &mut self,
        now: f64,
        scene: &PetScene,
        frame: &MotionFrame,
        motion: &Motion,
        ring_ms: f64,
        rng: &mut dyn Random,
    ) -> Step {
        let dt_ms = self
            .last_time
            .map_or(0.0, |t| (now - t).clamp(0.0, MAX_DT_MS));
        self.last_time = Some(now);
        let dt = dt_ms / FRAME_MS;
        let idle = !scene.follow_beat;
        let sway_mode = scene.head_beat_style == HeadBeatStyle::Sway;

        if idle {
            self.beat_active = false;
        }

        let prev = self.prev_beats.replace(frame.beats).unwrap_or(frame.beats);
        let beat = !idle && frame.beats > prev;
        if beat {
            // 第一拍翻转为 -1.0（左），第二拍翻转为 +1.0（右），左—右—左—右往复。
            self.beat_sign = -self.beat_sign;
            self.beat_active = true;
            let strength = 0.85 + frame.strength.min(2.0) * 1.15;
            self.hit_strength = strength;
            // 尾巴向目标侧加一点瞬时“点一下”的过冲速度。
            self.tail_vrot += self.beat_sign * strength * 4.5;
            // 翅膀打拍触发一次向内收折再弹开的折叠脉冲。
            self.wing_vfold += strength * 0.24;
            if sway_mode {
                // 左右晃头：向本拍目标侧轻推并伴随轻微下压“点一下”。
                self.sway_vx += self.beat_sign * strength * 1.1;
                self.head_vrot += self.beat_sign * strength * 1.0;
                self.head_vy += strength * 0.58;
            } else {
                self.head_vy += strength * 1.2;
                self.head_vrot += (rng.next_f64() - 0.4) * strength * 0.6;
            }
            self.scale_v += strength * 0.09;
            self.ring_progress = 0.0;
        }

        let level = frame.level;
        let level = if idle && level <= 0.03 { 0.1 } else { level };

        // 竖直弹簧；上下点头模式下锁拍时由预测拍位置直接给出点头曲线。
        self.head_vy += -0.115 * self.head_y * dt;
        self.head_vy *= 0.86f64.powf(dt);
        self.head_y += self.head_vy * dt;
        let locked_y = if !idle && !sway_mode && frame.locked {
            locked_beat_nod(now, frame.next_beat_at, frame.period_ms, self.hit_strength)
        } else {
            None
        };
        if let Some(y) = locked_y {
            self.head_y = y;
            self.head_vy = 0.0;
        }

        // 左右晃头弹簧：目标在左/右两侧交替保持，绝不中途拉回正中。
        let sway_target = if !idle && sway_mode && self.beat_active {
            self.beat_sign * 9.5 * f64::from(motion.sway)
        } else {
            0.0
        };
        self.sway_vx += -0.14 * (self.sway_x - sway_target) * dt;
        self.sway_vx *= 0.78f64.powf(dt);
        self.sway_x += self.sway_vx * dt;

        // 头部旋转弹簧：左右晃头模式下与位移同向倾斜并停在对应侧；点头模式下围绕 0 弹性回位。
        let rot_target = if !idle && sway_mode && self.beat_active {
            self.beat_sign * 6.8
        } else {
            0.0
        };
        let rot_k = if sway_mode && self.beat_active {
            0.13
        } else {
            0.09
        };
        let rot_damp = if sway_mode && self.beat_active {
            0.79f64
        } else {
            0.9f64
        };
        self.head_vrot += -rot_k * (self.head_rot - rot_target) * dt;
        self.head_vrot *= rot_damp.powf(dt);
        self.head_rot += self.head_vrot * dt;

        // 尾巴打拍弹簧：第 1 拍停在身体左侧，第 2 拍停在身体右侧，待机时平滑回到右侧呼吸。
        let tail_target = if !idle && self.beat_active {
            self.beat_sign * TAIL_BEAT_DEG
        } else {
            TAIL_IDLE_DEG
        };
        self.tail_vrot += -0.145 * (self.tail_rot - tail_target) * dt;
        self.tail_vrot *= 0.78f64.powf(dt);
        self.tail_rot = (self.tail_rot + self.tail_vrot * dt).clamp(-68.0, 68.0);

        // 翅膀打拍折叠弹簧（0 = 自然张开，正向 = 向内折叠收拢，负向过冲 = 弹性舒展）。
        self.wing_vfold += -0.18 * self.wing_fold * dt;
        self.wing_vfold *= 0.80f64.powf(dt);
        self.wing_fold = (self.wing_fold + self.wing_vfold * dt).clamp(-0.25, 1.0);

        // 缩放脉冲与挤压。
        self.scale_v += -0.22 * (self.scale_pulse - 1.0) * dt;
        self.scale_v *= 0.84f64.powf(dt);
        self.scale_pulse = (self.scale_pulse + self.scale_v * dt).clamp(0.6, 1.6);
        let target_squash = 1.0 - (self.head_y * 0.004).clamp(-0.1, 0.1);
        self.squash_y += (target_squash - self.squash_y) * (0.25 * dt).min(1.0);

        // 呼吸、打瞌睡下垂（身体仅保留上下变化，不做左右摆动）。
        // 空闲时待机呼吸按 80ms 对齐采样避免多个独立配饰错峰触发无谓重绘；听歌跟拍时连续采样。
        let breath_t = if idle {
            (now / 80.0).floor() * 80.0
        } else {
            now
        };
        let breath_mul = f64::from(motion.breath);
        let breath = (breath_t / 340.0).sin() * (1.1 + level * 2.6) * breath_mul;
        let target_doze = if idle && scene.dozing { 1.0 } else { 0.0 };
        self.doze_blend += (target_doze - self.doze_blend) * (0.06 * dt).min(1.0);
        let doze_y = self.doze_blend * (9.5 + (breath_t / 650.0).sin() * 3.5);
        let doze_rot = self.doze_blend * (-3.2 + (breath_t / 900.0).sin() * 1.6);

        let nod = NOD_VISUAL_SCALE * f64::from(motion.nod_amplitude);
        let pulse = (self.scale_pulse - 1.0).max(0.0) * 0.03;

        let ring = if self.ring_progress < 1.0 {
            self.ring_progress = (self.ring_progress + dt_ms / ring_ms.max(1.0)).min(1.0);
            Some(1.0 - (1.0 - self.ring_progress).powi(3))
        } else {
            None
        };

        let head_x = if sway_mode {
            (self.sway_x * nod * 0.85).clamp(-18.0, 18.0)
        } else {
            0.0
        };
        let head_y = self.head_y * nod + breath + doze_y;
        let head_rotation = self.head_rot * f64::from(motion.nod_tilt) + doze_rot;
        let head_scale_x = 2.0 - self.squash_y + pulse;
        let head_scale_y = self.squash_y + pulse;
        let body_y = -self.head_y * 0.22 * nod + breath * 0.4;

        // 翅膀：待机对称缓慢开合呼吸；听歌跟拍时做向内收折再舒展的折翼动态。
        let wings_wave = (breath_t / 520.0 + 0.6).sin();
        let fold = if idle { 0.0 } else { self.wing_fold };
        let wings_y = body_y + wings_wave * 1.2 * breath_mul
            - if idle {
                0.0
            } else {
                self.head_y * 0.14 * nod - fold * 2.4
            };
        let wings_scale_x = (1.0 + wings_wave * 0.022 * breath_mul - fold * 0.40).clamp(0.54, 1.14);
        let wings_scale_y = (1.0 - wings_wave * 0.012 * breath_mul + fold * 0.06).clamp(0.92, 1.12);
        let wing_fold_deg = fold * 22.0 + wings_wave * 2.2 * breath_mul;
        // 左翅枢轴在右侧肩胛，正角度向内下折；右翅镜像相反。
        let wing_left_rotation = wing_fold_deg;
        let wing_right_rotation = -wing_fold_deg;

        // 尾巴：待机在右侧轻摆呼吸；听歌时由弹簧在左(-52°)/右(+52°)交替点拍。
        let tail_idle_wave = (breath_t / 760.0).sin() * 3.2 * breath_mul;
        let tail_rotation = if idle {
            self.tail_rot + tail_idle_wave
        } else {
            self.tail_rot
        };
        let tail_y = body_y * 0.55;

        // 猫耳：紧跟头部，拍点叠加轻微压耳弹性。
        let ear_wave = (breath_t / 460.0 + 1.1).sin();
        let ear_fold = if idle { 0.0 } else { fold.max(0.0) };
        let cat_ears_x = head_x;
        let cat_ears_y = head_y - ear_wave.max(0.0) * 0.95 * breath_mul + ear_fold * 1.6;
        let cat_ears_rotation = head_rotation;
        let cat_ears_scale_x = head_scale_x + ear_fold * 0.04;
        let cat_ears_scale_y = (head_scale_y + ear_wave * 0.02 * breath_mul - ear_fold * 0.08
            + if idle { 0.0 } else { pulse * 2.5 })
        .clamp(0.84, 1.18);

        // 光环：听歌时轻盈延迟追随头部，待机直接对齐避免空闲无谓重绘。
        let halo_target_x = head_x * 0.85;
        let halo_target_y = head_y * 0.72;
        if idle {
            self.halo_lag_x = halo_target_x;
            self.halo_lag_y = halo_target_y;
        } else {
            let follow = (0.24 * dt).min(1.0);
            self.halo_lag_x += (halo_target_x - self.halo_lag_x) * follow;
            self.halo_lag_y += (halo_target_y - self.halo_lag_y) * follow;
        }
        let halo_wave = (breath_t / 620.0 + 0.4).sin();
        let halo_x = self.halo_lag_x;
        let halo_y =
            self.halo_lag_y + halo_wave * 2.2 * breath_mul - if idle { 0.0 } else { pulse * 140.0 };
        let halo_rotation = head_rotation * 0.42 + (breath_t / 980.0).sin() * 1.4 * breath_mul;
        let halo_scale =
            1.0 + halo_wave * 0.014 * breath_mul + if idle { 0.0 } else { pulse * 1.6 };

        let pose = Pose {
            head_x,
            head_y,
            head_rotation,
            head_scale_x,
            head_scale_y,
            body_x: 0.0,
            body_y,
            body_scale_x: 1.0,
            body_scale_y: 2.0 - self.squash_y,
            wings_y,
            wings_scale_x,
            wings_scale_y,
            wing_left_rotation,
            wing_right_rotation,
            tail_y,
            tail_rotation,
            cat_ears_x,
            cat_ears_y,
            cat_ears_rotation,
            cat_ears_scale_x,
            cat_ears_scale_y,
            halo_x,
            halo_y,
            halo_rotation,
            halo_scale,
            ring,
        };
        Step { pose, beat }
    }
}
