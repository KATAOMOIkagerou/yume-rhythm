//! 角色动作：节拍律动、眨眼、音符粒子（功能清单第 8 节）。
//!
//! 姿态每帧推进一次。输出单位是**屏幕像素**
//! （缩放 100% 时），渲染时再按角色包的 `display_scale` 换算成画布像素。
//!
//! 跟拍律动是**拍内相位的函数**（见 [`clock`]）：头部、尾巴、翅膀的位移都由「距上一拍
//! 过去了多少」直接算出，极值正落在拍点上。不用自由弹簧加瞬时冲量，所以不会随速度
//! 变化而过冲、撞限位，也不会比拍点迟到或抢拍。

pub mod blink;
pub mod clock;
pub mod easing;
pub mod notes;
#[cfg(test)]
mod tests;

use crate::pack::manifest::Motion;
use clock::BeatClock;
use yume_beat::{MotionFrame, locked_beat_nod};
use yume_core::derive::PetScene;
use yume_core::model::settings::HeadBeatStyle;

/// 物理参数按 60 fps 的帧间隔标定。
const FRAME_MS: f64 = 16.667;
/// 单帧最大步长，避免卡顿后律动突跳。
const MAX_DT_MS: f64 = 48.0;
/// 点头位移放大 1.45 倍显示。
const NOD_VISUAL_SCALE: f64 = 1.45;
/// 拍点力度 = 基准 + 力度 × 增益（沿用检测器的力度范围 0.5–1.7）。
const HIT_BASE: f64 = 0.85;
const HIT_GAIN: f64 = 1.15;
/// 拍点力度的典型值，用来把点头曲线归一化成 1 左右的脉冲。
const HIT_NOMINAL: f64 = 2.0;
/// 力度为典型值时 `locked_beat_nod` 的峰值（像素）。
const NOD_UNIT: f64 = 3.4 * HIT_NOMINAL;
/// 拍点力度的平滑时间常数（毫秒）：力度换拍时不至于让点头幅度跳变。
const HIT_SMOOTH_MS: f64 = 120.0;
/// 左右晃头的位移（屏幕像素）与倾角（度）。
const SWAY_PX: f64 = 9.5;
const SWAY_TILT_DEG: f64 = 6.8;
/// 左右晃头时身体保持轻微下沉的比例（相对点头幅度）。
const SWAY_BODY_DIP: f64 = 0.4;
/// 尾巴待机时自然停在身体右侧的角度（度）。
const TAIL_IDLE_DEG: f64 = 52.0;
/// 尾巴跟拍时在身体左/右两侧停留的基准角度（度）。
const TAIL_BEAT_DEG: f64 = 52.0;
/// 五节尾巴后四节逐级延迟跟随的平滑系数（按 60 fps 标定）。
const TAIL_JOINT_FOLLOW: [f64; 4] = [0.21, 0.17, 0.13, 0.10];
/// 回环仍在监听时，给短暂的音频空隙留出余量，再让律动淡出回正。
const SILENCE_HOLD_MS: f64 = 150.0;
/// 拍内摆动区间：上一拍后 `SWING_START` 之前停在原侧，`SWING_END` 之后停在对侧，
/// 拍点落在两侧极值上。
const SWING_START: f64 = 0.2;
const SWING_END: f64 = 0.8;
/// 拍点上头部与身体的挤压比例。
const SQUASH: f64 = 0.03;
/// 身体随点头同向下沉的比例。
const BODY_FOLLOW: f64 = 0.2;
/// 拍点上翅膀的收折量（1 = 完全收拢到 `0.40` 的宽度收缩与 22° 的内旋）。
const WING_FOLD: f64 = 0.5;
/// 律动淡入、淡出所需的时长（毫秒）。
const GROOVE_IN_MS: f64 = 150.0;
const GROOVE_OUT_MS: f64 = 400.0;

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
    clock: BeatClock,
    /// 跟拍律动的混合系数：0 为纯待机，1 为完全跟拍。
    groove: f64,
    /// 平滑后的拍点力度及其目标值。
    hit: f64,
    hit_target: f64,
    /// 最近一次的拍内曲线值：失锁后保持不变，随律动一起淡出。
    swing: f64,
    dip: f64,
    tail_joint_angles: [f64; 4],
    wing_phase: f64,
    wing_music_weight: f64,
    doze_blend: f64,
    ring_progress: f64,
    prev_beats: Option<u32>,
    last_time: Option<f64>,
    silent_since: Option<f64>,
}

impl Default for Rig {
    fn default() -> Self {
        Self {
            clock: BeatClock::default(),
            groove: 0.0,
            hit: 1.8,
            hit_target: 1.8,
            swing: 0.0,
            dip: 0.0,
            tail_joint_angles: [TAIL_IDLE_DEG; 4],
            wing_phase: 0.0,
            wing_music_weight: 0.0,
            doze_blend: 0.0,
            ring_progress: 1.0,
            prev_beats: None,
            last_time: None,
            silent_since: None,
        }
    }
}

/// 拍内摆动曲线：停在上一拍的一侧，在 `SWING_START`–`SWING_END` 之间平滑摆到对侧。
///
/// 拍点（进度 0 与 1）处正好在极值 +1 与 -1，且速度为零。
fn swing_wave(elapsed: f64) -> f64 {
    let t = ((elapsed - SWING_START) / (SWING_END - SWING_START)).clamp(0.0, 1.0);
    (std::f64::consts::PI * t).cos()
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

        // 节拍边沿：触发光环与音符，并记下这一拍的力度。
        let prev = self.prev_beats.replace(frame.beats).unwrap_or(frame.beats);
        let beat = !idle && !silent && frame.beats > prev;
        if beat {
            self.hit_target = HIT_BASE + frame.strength.min(2.0) * HIT_GAIN;
            self.ring_progress = 0.0;
        }
        self.hit += (self.hit_target - self.hit) * (dt_ms / HIT_SMOOTH_MS).min(1.0);

        // 锁拍且有声音时律动淡入，失锁、连续静音或停止跟拍时淡出，姿态在两者之间平滑过渡。
        let phase = self.clock.update(now, dt_ms, frame);
        let target = if idle || silent || phase.is_none() {
            0.0
        } else {
            1.0
        };
        let step = (target - self.groove).clamp(-dt_ms / GROOVE_OUT_MS, dt_ms / GROOVE_IN_MS);
        self.groove = (self.groove + step).clamp(0.0, 1.0);
        let groove = self.groove;

        // 拍内曲线：swing 在左右两侧之间摆动；dip 在拍点处达到峰值（典型力度时为 1）。
        // 失锁后沿用最后一次的曲线值，随律动一起淡出，不会跳回 0。
        if let Some(p) = phase {
            let nod = locked_beat_nod(now, Some(p.next), Some(p.period), self.hit).unwrap_or(0.0);
            self.swing = p.side * swing_wave(p.elapsed);
            self.dip = nod / NOD_UNIT;
        }
        let (swing, dip) = (self.swing, self.dip);

        let nod = NOD_VISUAL_SCALE * f64::from(motion.nod_amplitude);
        let tilt = f64::from(motion.nod_tilt);
        // 头部上下与左右动态彻底分开：
        // - 上下点头（Nod）：只做纯粹竖直点头，不混入左右横移与左右歪头；
        // - 左右晃头（Sway）：只做纯粹左右水平位移与倾角往复，不混入上下点头。
        let (sway_x, sway_rot, head_dip_scale, body_dip_scale) = if sway_mode {
            (
                SWAY_PX * f64::from(motion.sway) * nod * 0.85,
                SWAY_TILT_DEG * tilt,
                0.0,
                SWAY_BODY_DIP,
            )
        } else {
            (0.0, 0.0, 1.0, 1.0)
        };
        let head_x = groove * swing * sway_x;
        let head_rot = groove * swing * sway_rot;
        let nod_y = groove * dip * head_dip_scale * NOD_UNIT * nod;
        let body_nod_y = groove * dip * body_dip_scale * NOD_UNIT * nod;

        let level = frame.level;
        let level = if idle && level <= 0.03 { 0.1 } else { level };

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

        // 拍点上头部与身体一起被压扁：头下沉，身体同向下沉并略微缩短。
        let squash = groove * SQUASH * dip;
        let head_y = nod_y + breath + doze_y;
        let head_rotation = head_rot + doze_rot;
        let head_scale_x = 1.0 + squash;
        let head_scale_y = 1.0 - squash;
        let body_y = body_nod_y * BODY_FOLLOW + breath * 0.4;

        let ring = if self.ring_progress < 1.0 {
            self.ring_progress = (self.ring_progress + dt_ms / ring_ms.max(1.0)).min(1.0);
            Some(1.0 - (1.0 - self.ring_progress).powi(3))
        } else {
            None
        };

        // 移植 0.4.5（dev_0.4.4.1）翅膀动态：以两拍为一个完整周期，轻柔摆动并平滑衔接锁拍与失锁。
        let tracking_beat = !silent && (frame.locked || frame.onset || frame.beat);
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
        let fold = groove * WING_FOLD * dip;

        // 五节尾巴关节链：尾根按拍内相位在左右两侧摆动，后续四节逐级延迟跟随；待机叠加柔和呼吸。
        let tail_root = TAIL_IDLE_DEG + (swing * TAIL_BEAT_DEG - TAIL_IDLE_DEG) * groove;
        let mut tail_angles = [tail_root; 5];
        let mut tail_parent = tail_root;
        for (index, angle) in self.tail_joint_angles.iter_mut().enumerate() {
            let follow = 1.0 - (1.0 - TAIL_JOINT_FOLLOW[index]).powf(dt);
            *angle += (tail_parent - *angle) * follow;
            *angle = angle.clamp(-68.0, 68.0);
            tail_angles[index + 1] = *angle;
            tail_parent = *angle;
        }
        let tail_idle_wave = (1.0 - groove) * (breath_t / 760.0).sin() * 3.2 * breath_mul;
        for angle in &mut tail_angles {
            *angle += tail_idle_wave;
        }
        let tail_rotation = tail_angles[0];
        let tail_y = body_y * 0.55;

        // 猫耳：紧跟头部，拍点叠加轻微压耳弹性。
        let ear_wave = (breath_t / 460.0 + 1.1).sin();
        let cat_ears_x = head_x;
        let cat_ears_y = head_y - ear_wave.max(0.0) * 0.95 * breath_mul + fold * 1.6;
        let cat_ears_rotation = head_rotation;
        let cat_ears_scale_x = head_scale_x + fold * 0.04;
        let cat_ears_scale_y = (head_scale_y + ear_wave * 0.02 * breath_mul - fold * 0.08
            + groove * dip * 0.012)
            .clamp(0.84, 1.18);

        // 光环与头部共用运动枢轴与倾斜，保留独立的轻微呼吸缩放。
        let halo_wave = (breath_t / 620.0 + 0.4).sin();
        let halo_x = head_x;
        let halo_y = head_y;
        let halo_rotation = head_rotation;
        let halo_scale = 1.0 + halo_wave * 0.014 * breath_mul + groove * dip * 0.008;

        let pose = Pose {
            head_x,
            head_y,
            head_rotation,
            head_scale_x,
            head_scale_y,
            body_x: 0.0,
            body_y,
            body_scale_x: 1.0,
            body_scale_y: 1.0 - squash,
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
