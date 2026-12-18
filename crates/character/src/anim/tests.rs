use super::*;
use yume_core::model::events::ActivityMode;

fn scene(follow: bool, dozing: bool) -> PetScene {
    PetScene {
        activity: ActivityMode::Chill,
        music: follow,
        follow_beat: follow,
        head_beat_style: HeadBeatStyle::Nod,
        accessories_visible: [true, true, true],
        hide_body: false,
        timer_running: false,
        base_expression: "neutral".into(),
        accessory_expression: None,
        event: None,
        dozing,
    }
}

fn run(rig: &mut Rig, scene: &PetScene, frames: &[MotionFrame], from: f64) -> Vec<Step> {
    let motion = Motion::default();
    frames
        .iter()
        .enumerate()
        .map(|(i, f)| rig.step(from + i as f64 * FRAME_MS, scene, f, &motion, 620.0))
        .collect()
}

/// 模拟锁拍后的检测器：拍点在 `first + k·period`。
struct Synth {
    first: f64,
    period: f64,
    strength: f64,
}

impl Synth {
    fn frame(&self, now: f64) -> MotionFrame {
        // 已经过去的拍数；下一拍严格晚于 `now`。
        let passed = if now >= self.first {
            ((now - self.first) / self.period).floor() + 1.0
        } else {
            0.0
        };
        MotionFrame {
            strength: self.strength,
            level: 0.4,
            beats: u32::try_from(passed as i64).unwrap_or(0),
            locked: true,
            next_beat_at: Some(self.first + passed * self.period),
            period_ms: Some(self.period),
            ..MotionFrame::default()
        }
    }

    fn frames(&self, count: usize) -> Vec<MotionFrame> {
        (0..count)
            .map(|i| self.frame(i as f64 * FRAME_MS))
            .collect()
    }
}

/// 第 `beat` 拍（拍点在 `first + beat·period`）前 2 帧的帧号。
fn before_beat(first: f64, period: f64, beat: usize) -> usize {
    let at = first + beat as f64 * period;
    ((at - 2.0 * FRAME_MS) / FRAME_MS).round() as usize
}

/// 两拍正中间（摆动经过中线）的帧号。
fn mid_beat(first: f64, period: f64, beat: usize) -> usize {
    let at = first + (beat as f64 + 0.5) * period;
    (at / FRAME_MS).round() as usize
}

#[test]
fn beat_ring_only_when_following() {
    let frames = Synth {
        first: 1000.0,
        period: 500.0,
        strength: 1.0,
    }
    .frames(120);

    let steps = run(&mut Rig::default(), &scene(true, false), &frames, 0.0);
    let at = (1000.0 / FRAME_MS).round() as usize;
    assert!(steps[at].beat && steps[at].pose.ring.is_some());
    assert!(!steps[at - 1].beat && steps[at - 1].pose.ring.is_none());

    let steps = run(&mut Rig::default(), &scene(false, false), &frames, 0.0);
    assert!(steps.iter().all(|s| !s.beat && s.pose.ring.is_none()));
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
    let music_frames = Synth {
        first: 500.0,
        period: 500.0,
        strength: 1.2,
    }
    .frames(180);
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
fn nod_peaks_on_the_beat_and_body_follows_down() {
    let synth = Synth {
        first: 1000.0,
        period: 500.0,
        strength: 1.0,
    };
    let steps = run(
        &mut Rig::default(),
        &scene(true, false),
        &synth.frames(240),
        0.0,
    );
    for beat in 2..4 {
        let at = ((synth.first + beat as f64 * synth.period) / FRAME_MS).round() as usize;
        let peak = steps[at].pose;
        // 拍点前后 4 帧（67 毫秒）点头幅度都应低于拍点。
        for offset in [-4, -2, 2, 4] {
            let other = steps[(at as i64 + offset) as usize].pose;
            assert!(
                peak.head_y > other.head_y + 0.5,
                "beat {beat}: 拍点 head_y={} 不高于偏移 {offset} 帧的 {}",
                peak.head_y,
                other.head_y
            );
        }
        // 点头时身体同向下沉、不上顶。
        assert!(peak.body_y > 0.5, "beat {beat}: body_y={}", peak.body_y);
        assert!(peak.head_x.abs() < f64::EPSILON);
    }
}

#[test]
fn sway_and_tail_rest_on_alternate_sides_at_each_beat() {
    let synth = Synth {
        first: 1000.0,
        period: 750.0,
        strength: 1.2,
    };
    let mut sway_scene = scene(true, false);
    sway_scene.head_beat_style = HeadBeatStyle::Sway;
    let steps = run(&mut Rig::default(), &sway_scene, &synth.frames(300), 0.0);

    // 拍点在 1000、1750、2500、3250、4000 毫秒：依次落在左、右、左、右、左。
    for (beat, sign) in [(2, -1.0), (3, 1.0), (4, -1.0)] {
        let pose = steps[before_beat(synth.first, synth.period, beat)].pose;
        assert!(
            pose.tail_rotation * sign > 35.0,
            "beat {beat} tail should rest on side {sign}: {}",
            pose.tail_rotation
        );
        assert!(
            pose.head_x * sign > 6.0 && pose.head_rotation * sign > 4.0,
            "beat {beat} head should rest on side {sign}: x={}, rot={}",
            pose.head_x,
            pose.head_rotation
        );
    }
    // 两拍之间摆过中线，而不是停在某一侧。
    let mid = steps[mid_beat(synth.first, synth.period, 2)].pose;
    assert!(
        mid.tail_rotation.abs() < 15.0,
        "mid tail {}",
        mid.tail_rotation
    );
    assert!(mid.head_x.abs() < 3.0, "mid head_x {}", mid.head_x);
}

#[test]
fn wings_swing_smoothly_over_two_beats_and_head_nod_sway_are_strictly_separated() {
    let synth = Synth {
        first: 1000.0,
        period: 500.0,
        strength: 1.4,
    };
    let frames = synth.frames(240);

    // 1. 0.4.5 翅膀动态：两拍（1000ms）完整正弦平滑摆动，对称反向，且摆角在 wing_swing_deg 范围内。
    let nod_steps = run(&mut Rig::default(), &scene(true, false), &frames, 0.0);
    let max_left = nod_steps
        .iter()
        .map(|s| s.pose.wing_left_rotation)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_left = nod_steps
        .iter()
        .map(|s| s.pose.wing_left_rotation)
        .fold(f64::INFINITY, f64::min);
    assert!(
        max_left > 1.5 && min_left < -1.5,
        "翅膀应在 ±wing_swing_deg 内平滑往复：{min_left}..{max_left}"
    );
    for s in &nod_steps {
        assert!(
            (s.pose.wing_left_rotation + s.pose.wing_right_rotation).abs() < 1e-9,
            "左右翅膀应严格镜像对称"
        );
        // 上下点头模式：头部完全不做左右横移、不做左右歪头。
        assert_eq!(s.pose.head_x, 0.0, "上下点头不应有横向位移");
        assert_eq!(s.pose.head_rotation, 0.0, "上下点头不应有左右歪头");
    }

    // 2. 左右晃头模式：头部只做左右横移与倾角往复，不混入上下点头（与纯呼吸一致）。
    let mut sway_scene = scene(true, false);
    sway_scene.head_beat_style = HeadBeatStyle::Sway;
    let sway_steps = run(&mut Rig::default(), &sway_scene, &frames, 0.0);
    let at = (1500.0 / FRAME_MS).round() as usize;
    let breath_at = (at as f64 * FRAME_MS / 340.0).sin() * (1.1 + 0.4 * 2.6);
    assert!(
        (sway_steps[at].pose.head_y - breath_at).abs() < 1e-6,
        "左右晃头模式下头部竖直位置应仅保留呼吸：actual={}, breath={}",
        sway_steps[at].pose.head_y,
        breath_at
    );
    assert!(
        nod_steps[at].pose.head_y - breath_at > 5.0,
        "上下点头模式下头部应在拍点明显下沉"
    );
}

#[test]
fn pose_stays_continuous_while_following() {
    // 检测器每 200 毫秒把拍点网格挪动 ±8 毫秒，力度逐拍变化。
    let mut frames = Vec::new();
    for i in 0..600 {
        let now = i as f64 * FRAME_MS;
        let base = Synth {
            first: 1000.0,
            period: 500.0,
            strength: if (i / 30) % 2 == 0 { 1.3 } else { 0.8 },
        };
        let nudge = ((now / 200.0) as i64 % 3 - 1) as f64 * 8.0;
        let mut frame = base.frame(now);
        frame.next_beat_at = frame.next_beat_at.map(|n| n + nudge);
        frames.push(frame);
    }
    let mut sway_scene = scene(true, false);
    sway_scene.head_beat_style = HeadBeatStyle::Sway;
    let steps = run(&mut Rig::default(), &sway_scene, &frames, 0.0);

    let mut previous = steps[0].pose;
    for step in &steps[1..] {
        let pose = step.pose;
        let limit = |delta: f64, max: f64, name: &str| {
            assert!(delta.abs() <= max, "{name} 单帧变化 {delta} 超过 {max}");
        };
        limit(pose.head_x - previous.head_x, 2.5, "head_x");
        limit(pose.head_y - previous.head_y, 2.5, "head_y");
        limit(
            pose.head_rotation - previous.head_rotation,
            1.6,
            "head_rotation",
        );
        limit(pose.body_y - previous.body_y, 0.8, "body_y");
        limit(
            pose.wings_scale_x - previous.wings_scale_x,
            0.05,
            "wings_scale_x",
        );
        limit(
            pose.tail_rotation - previous.tail_rotation,
            10.0,
            "tail_rotation",
        );
        previous = pose;
    }
}

#[test]
fn groove_fades_out_when_the_lock_is_lost() {
    let synth = Synth {
        first: 1000.0,
        period: 500.0,
        strength: 1.2,
    };
    let mut frames = synth.frames(150);
    frames.extend(vec![MotionFrame::default(); 60]);
    let steps = run(&mut Rig::default(), &scene(true, false), &frames, 0.0);

    let mut previous = steps[0].pose;
    for step in &steps[1..] {
        let pose = step.pose;
        assert!(
            (pose.tail_rotation - previous.tail_rotation).abs() <= 10.0,
            "淡出时尾巴跳变：{} -> {}",
            previous.tail_rotation,
            pose.tail_rotation
        );
        previous = pose;
    }
    // 失锁 1 秒后回到待机姿态：尾巴回到右侧，律动项归零。
    let idle = steps[steps.len() - 1].pose;
    assert!(
        (idle.tail_rotation - TAIL_IDLE_DEG).abs() < 4.0,
        "{}",
        idle.tail_rotation
    );
    assert!(idle.head_y.abs() < 3.0, "head_y {}", idle.head_y);
    assert!(
        idle.wings_scale_x > 0.95,
        "wings_scale_x {}",
        idle.wings_scale_x
    );
}

#[test]
fn idle_pose_ignores_beat_frames_entirely() {
    let synth = Synth {
        first: 500.0,
        period: 500.0,
        strength: 1.4,
    };
    let quiet = vec![MotionFrame::default(); 300];
    // 音量与静音帧一致，只让节拍信息不同。
    let loud: Vec<_> = synth
        .frames(300)
        .into_iter()
        .map(|mut f| {
            f.level = 0.0;
            f
        })
        .collect();
    let idle = run(&mut Rig::default(), &scene(false, false), &quiet, 0.0);
    let idle_with_beats = run(&mut Rig::default(), &scene(false, false), &loud, 0.0);
    for (a, b) in idle.iter().zip(&idle_with_beats) {
        assert_eq!(a.pose, b.pose, "待机时不应受节拍帧影响");
        assert_eq!(a.pose.head_x, 0.0);
        assert_eq!(a.pose.head_scale_x, 1.0);
        assert_eq!(a.pose.body_scale_y, 1.0);
        assert!((a.pose.tail_rotation - TAIL_IDLE_DEG).abs() <= 3.2);
    }
}

#[test]
fn accessories_breathe_in_idle() {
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
}

#[test]
fn tail_joint_chain_lags_and_halo_shares_head_motion() {
    let synth = Synth {
        first: 500.0,
        period: 500.0,
        strength: 1.2,
    };
    let mut sway = scene(true, false);
    sway.head_beat_style = HeadBeatStyle::Sway;
    let steps = run(&mut Rig::default(), &sway, &synth.frames(120), 0.0);

    // 换向中段：尾根已开始转向，尾尖相对尾根存在明显延迟弯曲。
    let mid = steps[mid_beat(500.0, 500.0, 1)].pose;
    assert!(
        (mid.tail_angles[0] - mid.tail_angles[4]).abs() > 8.0,
        "尾尖应相对尾根延迟跟随：{:?}",
        mid.tail_angles
    );

    // 光环与头部共用平移和倾角，只保留独立的呼吸缩放。
    for step in &steps {
        assert!((step.pose.halo_x - step.pose.head_x).abs() < 1e-9);
        assert!((step.pose.halo_y - step.pose.head_y).abs() < 1e-9);
        assert!((step.pose.halo_rotation - step.pose.head_rotation).abs() < 1e-9);
    }
}

#[test]
fn sustained_silence_fades_groove_back_to_center_even_while_locked() {
    let synth = Synth {
        first: 500.0,
        period: 500.0,
        strength: 1.2,
    };
    let mut frames = synth.frames(160);
    // 第 90 帧起持续静音（level = 0, onset = false），但检测器仍保持 locked。
    for frame in &mut frames[90..] {
        frame.level = 0.0;
        frame.onset = false;
    }
    let mut sway = scene(true, false);
    sway.head_beat_style = HeadBeatStyle::Sway;
    let steps = run(&mut Rig::default(), &sway, &frames, 0.0);

    // 静音前头部明显偏离中线；连续静音超过 150ms + 400ms 淡出后平滑回正。
    assert!(steps[88].pose.head_x.abs() > 4.0);
    let end = steps[steps.len() - 1].pose;
    assert!(end.head_x.abs() < 1e-6, "静音后头部应回正：{}", end.head_x);
    assert!(
        end.head_rotation.abs() < 1e-6,
        "静音后倾角应回正：{}",
        end.head_rotation
    );
}
