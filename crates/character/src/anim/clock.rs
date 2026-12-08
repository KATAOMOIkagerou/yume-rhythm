//! 拍内相位时钟：把节拍检测器给出的「下一拍时间 + 周期」换算成连续的拍内相位。
//!
//! 检测器的拍点网格并不固定：锁拍期间每 200 毫秒最多微调 ±8 毫秒，改锁时还会整体
//! 换成另一条网格。动画不直接用这条网格，而是自己维护一条，每帧只向检测器的网格
//! 靠拢一小步。这样拍内相位始终连续，姿态曲线不会因为网格变动而跳变。

use yume_beat::MotionFrame;

/// 可用的锁拍周期范围（毫秒），与 `locked_beat_nod` 一致。
const MIN_PERIOD_MS: f64 = 250.0;
const MAX_PERIOD_MS: f64 = 1600.0;
/// 每帧靠拢相位差的比例。
const SLEW_GAIN: f64 = 0.15;
/// 每帧最多靠拢的相位量（占帧间隔的比例）：拍内相位最快以 1.5 倍速前进、最慢以半速前进，
/// 改锁时姿态只会短暂变快或变慢，不会瞬间甩过去。
const MAX_SLEW_RATIO: f64 = 0.5;
/// 失锁不超过这么多拍时保留原网格继续靠拢，超过则重新对齐（此时律动已淡出）。
const RESYNC_PERIODS: f64 = 2.0;
/// 单帧最多补过的拍数，防止陈旧的帧让循环空转。
const MAX_CATCH_UP: u32 = 8;

/// 某一时刻的拍内相位。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeatPhase {
    /// 距上一拍已过去的比例：0 为正落在拍点上，越接近 1 越接近下一拍。
    pub elapsed: f64,
    /// 上一拍所在的一侧：+1 右，-1 左。下一拍换到对侧。
    pub side: f64,
    /// 拍周期（毫秒）。
    pub period: f64,
    /// 动画网格的下一拍时间（单调时钟毫秒）。
    pub next: f64,
}

/// 动画自己的拍点网格。
#[derive(Clone, Debug)]
pub struct BeatClock {
    /// 上一帧检测器是否锁拍。
    active: bool,
    /// 是否已经对齐过检测器的网格。
    synced: bool,
    next: f64,
    period: f64,
    side: f64,
}

impl Default for BeatClock {
    fn default() -> Self {
        Self {
            active: false,
            synced: false,
            next: 0.0,
            period: 500.0,
            // 第一拍落在左侧。
            side: 1.0,
        }
    }
}

impl BeatClock {
    /// 用最新的节拍帧推进时钟，返回此刻的拍内相位。`dt_ms` 是距上一帧的间隔。
    ///
    /// 未锁拍或周期超出范围时返回 `None`，时钟同时停用。
    pub fn update(&mut self, now: f64, dt_ms: f64, frame: &MotionFrame) -> Option<BeatPhase> {
        let (Some(next), Some(period)) = (frame.next_beat_at, frame.period_ms) else {
            self.active = false;
            return None;
        };
        if !(next.is_finite() && (MIN_PERIOD_MS..=MAX_PERIOD_MS).contains(&period)) {
            self.active = false;
            return None;
        }
        if !self.active {
            self.active = true;
            // 首次锁定，或失锁太久后重新锁定：直接对齐。短暂失锁则保留原网格，
            // 免得律动还在淡出时相位突然换掉。
            if !self.synced || now - self.next > self.period * RESYNC_PERIODS {
                self.synced = true;
                self.next = next;
                self.period = period;
            }
        }
        // 周期向检测器靠拢，同时按比例挪动下一拍，让拍内相位保持不变
        // （否则相位会随周期变化而倒退或突进）。
        let period_now = self.period + (period - self.period) * SLEW_GAIN;
        self.next = now + (self.next - now) * period_now / self.period;
        self.period = period_now;
        // 与检测器网格的相位差，折算到 [-period/2, period/2]，每帧只靠拢一小步。
        let delta = next - self.next;
        let err = delta - (delta / period).round() * period;
        let cap = dt_ms.max(0.0) * MAX_SLEW_RATIO;
        self.next += (err * SLEW_GAIN).clamp(-cap, cap);
        // 经过拍点：推进到下一拍并换边。
        for _ in 0..MAX_CATCH_UP {
            if self.next > now {
                break;
            }
            self.next += self.period;
            self.side = -self.side;
        }
        let elapsed = 1.0 - ((self.next - now) / self.period).clamp(0.0, 1.0);
        Some(BeatPhase {
            elapsed,
            side: self.side,
            period: self.period,
            next: self.next,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME_MS: f64 = 1000.0 / 60.0;

    fn locked(next: f64, period: f64) -> MotionFrame {
        MotionFrame {
            locked: true,
            next_beat_at: Some(next),
            period_ms: Some(period),
            ..MotionFrame::default()
        }
    }

    /// 拍点在 `first + k·period` 的检测器：返回此刻的下一拍。
    fn grid_next(now: f64, first: f64, period: f64) -> f64 {
        first + (((now - first) / period).floor() + 1.0) * period
    }

    /// 按 60 fps 推进一帧。
    fn tick(clock: &mut BeatClock, now: f64, frame: &MotionFrame) -> Option<BeatPhase> {
        clock.update(now, FRAME_MS, frame)
    }

    #[test]
    fn unlocked_or_out_of_range_frames_stop_the_clock() {
        let mut clock = BeatClock::default();
        assert!(tick(&mut clock, 0.0, &MotionFrame::default()).is_none());
        assert!(tick(&mut clock, 0.0, &locked(500.0, 200.0)).is_none());
        assert!(tick(&mut clock, 0.0, &locked(500.0, 2000.0)).is_none());
        assert!(tick(&mut clock, 0.0, &locked(f64::NAN, 500.0)).is_none());
        assert!(tick(&mut clock, 0.0, &locked(500.0, 500.0)).is_some());
    }

    #[test]
    fn phase_runs_from_zero_to_one_and_sides_alternate() {
        let mut clock = BeatClock::default();
        let (first, period) = (1000.0, 500.0);
        let mut previous: Option<BeatPhase> = None;
        let mut flips = 0;
        for i in 0..180 {
            let now = f64::from(i) * FRAME_MS;
            let phase = tick(
                &mut clock,
                now,
                &locked(grid_next(now, first, period), period),
            );
            let Some(phase) = phase else {
                panic!("锁拍时不应停用");
            };
            if let Some(before) = previous {
                // 相位连续：每帧前进一小步；越过拍点时回绕并换边。
                let step = phase.elapsed - before.elapsed;
                assert!(
                    (step > 0.0 && step < 0.1) || (step < -0.9 && phase.elapsed < 0.1),
                    "相位应单调前进或在拍点回绕：{before:?} -> {phase:?}"
                );
                if phase.side != before.side {
                    flips += 1;
                }
            }
            // 拍点前后半帧内应正落在拍上。
            let to_beat = (first + ((now - first) / period).round() * period - now).abs();
            if to_beat < FRAME_MS * 0.5 {
                assert!(
                    phase.elapsed < 0.1 || phase.elapsed > 0.9,
                    "{now}: {}",
                    phase.elapsed
                );
            }
            previous = Some(phase);
        }
        // 3 秒内经过 5 个拍点（500、1000、1500、2000、2500）。
        assert_eq!(flips, 5);
    }

    #[test]
    fn grid_nudges_are_slewed_not_jumped() {
        let mut clock = BeatClock::default();
        let period = 500.0;
        let p0 = tick(&mut clock, 600.0, &locked(1000.0, period)).unwrap();
        // 检测器把下一拍往后挪 8 毫秒：只跟一小步，不直接跳过去。
        let p1 = tick(&mut clock, 616.0, &locked(1008.0, period)).unwrap();
        let moved = p1.next - p0.next;
        assert!(
            (moved - 8.0 * SLEW_GAIN).abs() < 1e-9,
            "一帧修正了 {moved} 毫秒"
        );
    }

    #[test]
    fn relock_converges_to_the_new_grid_without_a_jump() {
        let mut clock = BeatClock::default();
        tick(&mut clock, 600.0, &locked(1000.0, 500.0)).unwrap();
        // 改锁到 400 毫秒周期：下一拍在 700 毫秒，相当于原网格的 1100 毫秒，差 100 毫秒。
        let p0 = tick(&mut clock, 600.0, &locked(1000.0, 500.0)).unwrap();
        let p1 = tick(&mut clock, 616.0, &locked(700.0, 400.0)).unwrap();
        let first_step = p1.elapsed - p0.elapsed;
        assert!(
            first_step > 0.0 && first_step < 0.08,
            "首帧相位只应前进一小步：{first_step}"
        );
        let mut before = p1;
        for i in 2..90 {
            let now = 600.0 + f64::from(i) * FRAME_MS;
            let phase = tick(
                &mut clock,
                now,
                &locked(grid_next(now, 700.0, 400.0), 400.0),
            );
            let Some(phase) = phase else {
                panic!("锁拍时不应停用");
            };
            // 相位始终向前走，最快不超过 1.5 倍速。
            let step = phase.elapsed - before.elapsed;
            assert!(
                (step > 0.0 && step < 0.08) || (step < -0.9 && phase.elapsed < 0.1),
                "单帧相位变化过大：{before:?} -> {phase:?}"
            );
            before = phase;
        }
        assert!((clock.period - 400.0).abs() < 1.0, "周期 {}", clock.period);
        let delta = grid_next(before.next, 700.0, 400.0) - before.next;
        let err = delta - (delta / 400.0).round() * 400.0;
        assert!(err.abs() < 1.0, "应已跟上新网格，差 {err} 毫秒");
    }

    #[test]
    fn brief_unlock_keeps_the_grid_and_long_unlock_resyncs() {
        let mut clock = BeatClock::default();
        tick(&mut clock, 600.0, &locked(1000.0, 500.0)).unwrap();
        tick(&mut clock, 616.0, &MotionFrame::default());
        // 短暂失锁后重新锁拍：从原网格继续靠拢。
        let brief = tick(&mut clock, 700.0, &locked(1100.0, 500.0)).unwrap();
        assert!(brief.next < 1100.0, "应从原网格靠拢，next={}", brief.next);

        tick(&mut clock, 900.0, &MotionFrame::default());
        // 失锁 5 秒后重新锁拍：直接对齐。
        let long = tick(&mut clock, 6000.0, &locked(6400.0, 500.0)).unwrap();
        assert_eq!(long.next, 6400.0);
    }
}
