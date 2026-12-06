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
fn tail_and_head_sway_alternate_left_right_without_recentering() {
    // 每 45 帧（750ms）一拍：第 1 拍（帧 45）在左，第 2 拍（帧 90）在右，第 3 拍（帧 135）回左。
    let music_frames: Vec<_> = (0..180)
        .map(|i| MotionFrame {
            beats: u32::try_from(i / 45).unwrap_or(0),
            strength: 1.2,
            level: 0.6,
            ..MotionFrame::default()
        })
        .collect();
    let mut sway_scene = scene(true, false);
    sway_scene.head_beat_style = HeadBeatStyle::Sway;
    let steps = run(&mut Rig::default(), &sway_scene, &music_frames, 0.0);

    // 第 1 拍后段（帧 85，下一拍前夕）头部与尾巴仍稳稳停留在左侧，绝不回正到 0。
    let beat1_hold = steps[85].pose;
    assert!(
        beat1_hold.tail_rotation < -35.0,
        "beat 1 tail should stay on left: {}",
        beat1_hold.tail_rotation
    );
    assert!(
        beat1_hold.head_x < -6.0 && beat1_hold.head_rotation < -4.0,
        "beat 1 head should stay on left: x={}, rot={}",
        beat1_hold.head_x,
        beat1_hold.head_rotation
    );

    // 第 2 拍后段（帧 130）头部与尾巴停留在右侧。
    let beat2_hold = steps[130].pose;
    assert!(
        beat2_hold.tail_rotation > 35.0,
        "beat 2 tail should stay on right: {}",
        beat2_hold.tail_rotation
    );
    assert!(
        beat2_hold.head_x > 6.0 && beat2_hold.head_rotation > 4.0,
        "beat 2 head should stay on right: x={}, rot={}",
        beat2_hold.head_x,
        beat2_hold.head_rotation
    );

    // 第 3 拍后段（帧 175）回到左侧。
    let beat3_hold = steps[175].pose;
    assert!(beat3_hold.tail_rotation < -35.0);
    assert!(beat3_hold.head_x < -6.0);
}

#[test]
fn wings_fold_symmetrically_on_beat_and_accessories_breathe_in_idle() {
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

    let music_frames: Vec<_> = (0..90)
        .map(|i| MotionFrame {
            beats: u32::from(i >= 10),
            strength: 1.4,
            level: 0.6,
            ..MotionFrame::default()
        })
        .collect();
    let steps = run(&mut Rig::default(), &scene(true, false), &music_frames, 0.0);
    let min_scale_x = steps
        .iter()
        .map(|s| s.pose.wings_scale_x)
        .fold(f64::INFINITY, f64::min);
    let max_left_rot = steps
        .iter()
        .map(|s| s.pose.wing_left_rotation)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_right_rot = steps
        .iter()
        .map(|s| s.pose.wing_right_rotation)
        .fold(f64::INFINITY, f64::min);
    assert!(min_scale_x < 0.82, "wings should fold in: {min_scale_x}");
    assert!(
        max_left_rot > 6.0 && min_right_rot < -6.0,
        "left/right wings should fold symmetrically: {max_left_rot} / {min_right_rot}"
    );
}
