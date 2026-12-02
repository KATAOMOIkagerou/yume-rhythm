//! 角色动作：节拍弹跳、锁拍点头、呼吸律动、打瞌睡下垂、节拍光环（功能清单第 8 节）。
//!
//! 物理模型每帧推进一次。输出单位是**屏幕像素**
//! （缩放 100% 时），渲染时再按角色包的 `display_scale` 换算成画布像素。

pub mod blink;
pub mod easing;
pub mod notes;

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
    beat_sign: f64,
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
            tail_rot: 0.0,
            tail_vrot: 0.0,
            beat_sign: 1.0,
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

        let prev = self.prev_beats.replace(frame.beats).unwrap_or(frame.beats);
        let beat = !idle && frame.beats > prev;
        if beat {
            self.beat_sign = -self.beat_sign;
            let strength = 0.85 + frame.strength.min(2.0) * 1.15;
            self.hit_strength = strength;
            // 尾巴在监听跟拍时始终随节拍左右摆动打拍子
            self.tail_vrot += self.beat_sign * strength * 4.2;
            if sway_mode {
                self.sway_vx += self.beat_sign * strength * 2.5;
                self.head_vrot += self.beat_sign * strength * 1.9;
                self.head_vy += strength * 0.35;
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

        // 左右晃头与尾巴打拍弹簧。
        self.sway_vx += -0.105 * self.sway_x * dt;
        self.sway_vx *= 0.85f64.powf(dt);
        self.sway_x += self.sway_vx * dt;
        self.tail_vrot += -0.11 * self.tail_rot * dt;
        self.tail_vrot *= 0.86f64.powf(dt);
        self.tail_rot += self.tail_vrot * dt;

        // 歪头与缩放脉冲。
        self.head_vrot += -0.09 * self.head_rot * dt;
        self.head_vrot *= 0.9f64.powf(dt);
        self.head_rot += self.head_vrot * dt;
        self.scale_v += -0.22 * (self.scale_pulse - 1.0) * dt;
        self.scale_v *= 0.84f64.powf(dt);
        self.scale_pulse = (self.scale_pulse + self.scale_v * dt).clamp(0.6, 1.6);
        let target_squash = 1.0 - (self.head_y * 0.004).clamp(-0.1, 0.1);
        self.squash_y += (target_squash - self.squash_y) * (0.25 * dt).min(1.0);

        // 呼吸、打瞌睡下垂（身体仅保留上下变化，不做左右摆动）。
        // 空闲时待机呼吸节奏很缓，按 80ms 对齐采样避免多个独立配饰错峰触发无谓重绘；
        // 听歌跟拍时使用连续时间保持全帧率丝滑。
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
            (self.sway_x * nod * 0.9).clamp(-18.0, 18.0)
        } else {
            0.0
        };
        let head_y = self.head_y * nod + breath + doze_y;
        let head_rotation = self.head_rot * f64::from(motion.nod_tilt) + doze_rot;
        let head_scale_x = 2.0 - self.squash_y + pulse;
        let head_scale_y = self.squash_y + pulse;
        let body_y = -self.head_y * 0.22 * nod + breath * 0.4;

        // 四件配饰各自拥有独立待机呼吸，并在听歌时随人物律动（尾巴随节拍左右打拍子）。
        let wings_wave = (breath_t / 520.0 + 0.6).sin();
        let wings_flap = if idle { 0.0 } else { pulse * 14.0 };
        let wings_y = body_y + wings_wave * 1.2 * breath_mul
            - if idle { 0.0 } else { self.head_y * 0.14 * nod };
        let wings_scale_x = 1.0 + wings_wave * 0.022 * breath_mul + wings_flap;
        let wings_scale_y = 1.0 - wings_wave * 0.012 * breath_mul + wings_flap * 0.25;

        let tail_idle = (breath_t / 760.0).sin() * 3.2 * breath_mul;
        let tail_rotation = if idle {
            tail_idle
        } else {
            (self.tail_rot * 1.45 + (now / 620.0).sin() * 1.6).clamp(-22.0, 22.0)
        };
        let tail_y = body_y * 0.55;

        let ear_wave = (breath_t / 460.0 + 1.1).sin();
        let cat_ears_x = head_x;
        let cat_ears_y = head_y - ear_wave.max(0.0) * 0.95 * breath_mul;
        let cat_ears_rotation = head_rotation;
        let cat_ears_scale_x = head_scale_x;
        let cat_ears_scale_y =
            head_scale_y + ear_wave * 0.02 * breath_mul + if idle { 0.0 } else { pulse * 2.5 };

        let halo_wave = (breath_t / 620.0 + 0.4).sin();
        let halo_x = head_x * 0.85;
        let halo_y =
            head_y * 0.72 + halo_wave * 2.2 * breath_mul - if idle { 0.0 } else { pulse * 140.0 };
        let halo_rotation = head_rotation * 0.35 + (breath_t / 980.0).sin() * 1.4 * breath_mul;
        let halo_scale =
            1.0 + halo_wave * 0.014 * breath_mul + if idle { 0.0 } else { pulse * 1.5 };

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

#[cfg(test)]
mod tests {
    use super::*;
    use yume_core::SplitMix64;
    use yume_core::model::events::ActivityMode;

    fn scene(follow: bool, dozing: bool) -> PetScene {
        PetScene {
            activity: ActivityMode::Chill,
            music: follow,
            follow_beat: follow,
            head_beat_style: HeadBeatStyle::Nod,
            timer_running: false,
            base_expression: "neutral".into(),
            accessory_expression: None,
            event: None,
            dozing,
        }
    }

    fn run(rig: &mut Rig, scene: &PetScene, frames: &[MotionFrame], from: f64) -> Vec<Step> {
        let mut rng = SplitMix64::new(4);
        let motion = Motion::default();
        frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                rig.step(
                    from + i as f64 * FRAME_MS,
                    scene,
                    f,
                    &motion,
                    620.0,
                    &mut rng,
                )
            })
            .collect()
    }

    #[test]
    fn beat_kicks_head_and_ring_only_when_following() {
        let quiet = MotionFrame::default();
        let hit = MotionFrame {
            beats: 1,
            strength: 1.0,
            ..MotionFrame::default()
        };
        let steps = run(
            &mut Rig::default(),
            &scene(true, false),
            &[quiet, hit, hit, hit],
            0.0,
        );
        assert!(steps[1].beat && steps[1].pose.ring.is_some());
        assert!(steps[3].pose.head_y > steps[0].pose.head_y);

        let steps = run(
            &mut Rig::default(),
            &scene(false, false),
            &[quiet, hit],
            0.0,
        );
        assert!(!steps[1].beat && steps[1].pose.ring.is_none());
    }

    #[test]
    fn dozing_droops_head_gradually() {
        let frames = vec![MotionFrame::default(); 240];
        let steps = run(&mut Rig::default(), &scene(false, true), &frames, 0.0);
        let awake = run(&mut Rig::default(), &scene(false, false), &frames, 0.0);
        let last = steps.len() - 1;
        assert!(steps[last].pose.head_y > awake[last].pose.head_y + 4.0);
        assert!(steps[last].pose.head_rotation < awake[last].pose.head_rotation);
    }

    #[test]
    fn body_moves_only_vertically_in_idle_and_music() {
        let idle_frames = vec![MotionFrame::default(); 180];
        let idle_steps = run(&mut Rig::default(), &scene(false, false), &idle_frames, 0.0);
        let music_frames: Vec<_> = (0..180)
            .map(|i| MotionFrame {
                beats: u32::try_from(i / 30).unwrap_or(0),
                strength: 1.2,
                level: 0.6,
                ..MotionFrame::default()
            })
            .collect();
        let music_steps = run(&mut Rig::default(), &scene(true, false), &music_frames, 0.0);

        for steps in [&idle_steps, &music_steps] {
            let mut min_y = f64::INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for step in steps {
                assert!((step.pose.body_x - 0.0).abs() < f64::EPSILON);
                assert!((step.pose.body_scale_x - 1.0).abs() < f64::EPSILON);
                min_y = min_y.min(step.pose.body_y);
                max_y = max_y.max(step.pose.body_y);
            }
            assert!(
                max_y - min_y > 0.5,
                "body_y span too small: {min_y}..{max_y}"
            );
        }
    }

    #[test]
    fn accessories_breathe_in_idle_and_tail_swings_with_beats_and_head_sway_mode() {
        let idle_frames = vec![MotionFrame::default(); 420];
        let idle_steps = run(&mut Rig::default(), &scene(false, false), &idle_frames, 0.0);
        let wings_span = idle_steps
            .iter()
            .map(|s| s.pose.wings_scale_x)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        let halo_span = idle_steps
            .iter()
            .map(|s| s.pose.halo_y)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        assert!(wings_span.1 - wings_span.0 > 0.005);
        assert!(halo_span.1 - halo_span.0 > 1.5);

        let music_frames: Vec<_> = (0..180)
            .map(|i| MotionFrame {
                beats: u32::try_from(i / 30).unwrap_or(0),
                strength: 1.2,
                level: 0.6,
                ..MotionFrame::default()
            })
            .collect();
        let mut sway_scene = scene(true, false);
        sway_scene.head_beat_style = HeadBeatStyle::Sway;
        let sway_steps = run(&mut Rig::default(), &sway_scene, &music_frames, 0.0);
        let min_tail = sway_steps
            .iter()
            .map(|s| s.pose.tail_rotation)
            .fold(f64::INFINITY, f64::min);
        let max_tail = sway_steps
            .iter()
            .map(|s| s.pose.tail_rotation)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            min_tail < -4.0 && max_tail > 4.0,
            "tail: {min_tail}..{max_tail}"
        );

        let min_hx = sway_steps
            .iter()
            .map(|s| s.pose.head_x)
            .fold(f64::INFINITY, f64::min);
        let max_hx = sway_steps
            .iter()
            .map(|s| s.pose.head_x)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(min_hx < -2.0 && max_hx > 2.0, "head_x: {min_hx}..{max_hx}");
    }
}
