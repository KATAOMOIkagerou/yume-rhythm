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
const TAIL_JOINT_FOLLOW: [f64; 4] = [0.21, 0.17, 0.13, 0.10];
/// 回环仍在监听时，给短暂的音频空隙留出余量，再让动作回到待机。
const SILENCE_HOLD_MS: f64 = 150.0;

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
    pub tail_angles: [f64; 5],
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
    tail_joint_angles: [f64; 4],
    wing_phase: f64,
    wing_music_weight: f64,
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
    silent_since: Option<f64>,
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
            tail_joint_angles: [TAIL_IDLE_DEG; 4],
            wing_phase: 0.0,
            wing_music_weight: 0.0,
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
            silent_since: None,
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
        _rng: &mut dyn Random,
    ) -> Step {
        let dt_ms = self
            .last_time
            .map_or(0.0, |t| (now - t).clamp(0.0, MAX_DT_MS));
        self.last_time = Some(now);
        let dt = dt_ms / FRAME_MS;
        let idle = !scene.follow_beat;
        let sway_mode = scene.head_beat_style == HeadBeatStyle::Sway;
        let silent = if frame.level > 0.0 || frame.onset {
            self.silent_since = None;
            false
        } else {
            now - *self.silent_since.get_or_insert(now) >= SILENCE_HOLD_MS
        };
        let tracking_beat = !silent && (frame.locked || frame.onset || frame.beat);

        if idle || !tracking_beat {
            self.beat_active = false;
        }

        let prev = self.prev_beats.replace(frame.beats).unwrap_or(frame.beats);
        let beat = !idle && !silent && frame.beats > prev;
        if beat {
            // 第一拍翻转为 -1.0（左），第二拍翻转为 +1.0（右），左—右—左—右往复。
            self.beat_sign = -self.beat_sign;
            self.beat_active = true;
            let strength = 0.85 + frame.strength.min(2.0) * 1.15;
            self.hit_strength = strength;
            // 尾巴向目标侧加一点瞬时“点一下”的过冲速度。
            self.tail_vrot += self.beat_sign * strength * 4.5;
            // 两种头部动作都明确左右交替，侧摆档给出更明显的舞步幅度。
            self.sway_vx += self.beat_sign * strength * 2.0;
            self.head_vrot += self.beat_sign * strength * if sway_mode { 1.2 } else { 0.65 };
            self.head_vy += strength * if sway_mode { 0.58 } else { 1.2 };
            self.scale_v += strength * 0.09;
            self.ring_progress = 0.0;
        }

        let level = frame.level;
        let level = if idle && level <= 0.03 { 0.1 } else { level };

        // 竖直弹簧；上下点头模式下锁拍时由预测拍位置直接给出点头曲线。
        self.head_vy += -0.115 * self.head_y * dt;
        self.head_vy *= 0.86f64.powf(dt);
        self.head_y += self.head_vy * dt;
        let locked_y = if !idle && !sway_mode && frame.locked && !silent {
            locked_beat_nod(now, frame.next_beat_at, frame.period_ms, self.hit_strength)
        } else {
            None
        };
        if let Some(y) = locked_y {
            self.head_y = y;
            self.head_vy = 0.0;
        }

        // 两档都按拍交替停在左右姿势，侧摆档幅度更大，间拍不回正。
        let sway_amount = if sway_mode { 14.0 } else { 6.5 };
        let sway_target = if !idle && self.beat_active {
            self.beat_sign * sway_amount * f64::from(motion.sway)
        } else {
            0.0
        };
        let sway_spring = if !idle && self.beat_active {
            0.19
        } else {
            0.14
        };
        let sway_damping: f64 = if !idle && self.beat_active {
            0.72
        } else {
            0.78
        };
        self.sway_vx += -sway_spring * (self.sway_x - sway_target) * dt;
        self.sway_vx *= sway_damping.powf(dt);
        self.sway_x += self.sway_vx * dt;

        // 头部旋转与左右位移同向，落到每拍姿势后保持；上下点头档保留更轻的侧倾。
        let rot_amount = if sway_mode { 10.0 } else { 4.5 };
        let rot_target = if !idle && self.beat_active {
            self.beat_sign * rot_amount
        } else {
            0.0
        };
        let rot_k = if self.beat_active { 0.13 } else { 0.09 };
        let rot_damp = if self.beat_active { 0.79f64 } else { 0.9f64 };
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

        let mut tail_angles = [self.tail_rot; 5];
        let mut tail_parent = self.tail_rot;
        for (index, angle) in self.tail_joint_angles.iter_mut().enumerate() {
            let follow = 1.0 - (1.0 - TAIL_JOINT_FOLLOW[index]).powf(dt);
            *angle += (tail_parent - *angle) * follow;
            *angle = angle.clamp(-68.0, 68.0);
            tail_angles[index + 1] = *angle;
            tail_parent = *angle;
        }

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

        let head_x = (self.sway_x * nod * 0.85).clamp(-18.0, 18.0);
        let head_y = self.head_y * nod + breath + doze_y;
        let head_rotation = self.head_rot * f64::from(motion.nod_tilt) + doze_rot;
        let head_scale_x = 2.0 - self.squash_y + pulse;
        let head_scale_y = self.squash_y + pulse;
        let body_y = -self.head_y * 0.22 * nod + breath * 0.4;

        // 翅膀以两拍为一个完整周期，轻柔摆动并平滑衔接锁拍与失锁。
        let wing_period = frame.period_ms.unwrap_or(600.0).clamp(250.0, 1600.0);
        let wing_mix_step = dt_ms / 250.0;
        if !idle && tracking_beat {
            self.wing_music_weight = (self.wing_music_weight + wing_mix_step).min(1.0);
        } else {
            self.wing_music_weight = (self.wing_music_weight - wing_mix_step).max(0.0);
        }
        self.wing_phase = (self.wing_phase + std::f64::consts::PI * dt_ms / wing_period)
            .rem_euclid(std::f64::consts::TAU);
        let idle_wing_wave = (breath_t / 1500.0).sin();
        let wings_wave = easing::lerp(
            idle_wing_wave,
            self.wing_phase.sin(),
            self.wing_music_weight,
        );
        let wings_y = body_y + wings_wave * 0.7 * breath_mul;
        let wings_scale_x = 1.0 + wings_wave * 0.024 * breath_mul;
        let wings_scale_y = 1.0 - wings_wave * 0.012 * breath_mul;
        let wing_fold_deg = wings_wave * f64::from(motion.wing_swing_deg);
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
        let tail_idle_offset = tail_rotation - self.tail_rot;
        for angle in &mut tail_angles {
            *angle += tail_idle_offset;
        }
        let tail_y = body_y * 0.55;

        // 猫耳：紧跟头部，拍点叠加轻微压耳弹性。
        let ear_wave = (breath_t / 460.0 + 1.1).sin();
        let ear_fold = if idle {
            0.0
        } else {
            (wings_wave * 0.1).max(0.0)
        };
        let cat_ears_x = head_x;
        let cat_ears_y = head_y - ear_wave.max(0.0) * 0.95 * breath_mul + ear_fold * 1.6;
        let cat_ears_rotation = head_rotation;
        let cat_ears_scale_x = head_scale_x + ear_fold * 0.04;
        let cat_ears_scale_y = (head_scale_y + ear_wave * 0.02 * breath_mul - ear_fold * 0.08
            + if idle { 0.0 } else { pulse * 2.5 })
        .clamp(0.84, 1.18);

        // 光环与头部使用相同的平移和倾斜幅度，只保留独立的轻微呼吸缩放。
        let halo_wave = (breath_t / 620.0 + 0.4).sin();
        let halo_x = head_x;
        let halo_y = head_y;
        let halo_rotation = head_rotation;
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
            tail_angles,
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
