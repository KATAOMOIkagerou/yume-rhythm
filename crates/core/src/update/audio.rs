//! 音频的启动、停止与回报（功能清单第 9 节）。

use crate::clock::WallMs;
use crate::command::AudioCommand;
use crate::effect::Effect;
use crate::model::audio::{
    AudioError, AudioSource, AudioStatus, SILENCE_LEVEL, Telemetry, first_audio_file,
};
use crate::state::AppState;

pub(super) fn handle(state: &mut AppState, cmd: AudioCommand, now: WallMs, fx: &mut Vec<Effect>) {
    match cmd {
        AudioCommand::Toggle => {
            if state.audio.status == AudioStatus::Idle {
                let source = state.audio.replay_source();
                start(state, source, fx);
            } else {
                stop(state, fx);
            }
        }
        AudioCommand::StartSystem => start(state, AudioSource::System, fx),
        AudioCommand::Stop => stop(state, fx),
        AudioCommand::FilesDropped(paths) => match first_audio_file(&paths) {
            Some(path) => start(state, AudioSource::File { path: path.clone() }, fx),
            None => state.audio.error = Some(AudioError::UnsupportedFile),
        },
        AudioCommand::SelectDevice(device) => {
            state.settings.audio_device = device;
            // 正在监听系统声音时，切换设备立即生效。
            if state.audio.status != AudioStatus::Idle
                && state.audio.source == Some(AudioSource::System)
            {
                start(state, AudioSource::System, fx);
            }
        }
        AudioCommand::RefreshDevices => fx.push(Effect::ListAudioDevices),
        AudioCommand::ShiftTempo(shift) => {
            if state.audio.is_running() {
                fx.push(Effect::ShiftTempo(shift));
            }
        }
        AudioCommand::Started { request } => {
            if request == state.audio.request && state.audio.status == AudioStatus::Starting {
                state.audio.status = AudioStatus::Running;
                state.audio.started_at = Some(now);
                state.audio.quiet_since = Some(now);
                state.audio.last_source.clone_from(&state.audio.source);
            }
        }
        AudioCommand::Failed { request, error } => {
            if request == state.audio.request && state.audio.status != AudioStatus::Idle {
                go_idle(state);
                state.audio.error = Some(error);
            }
        }
        AudioCommand::Ended { request } => {
            if request == state.audio.request {
                go_idle(state);
            }
        }
        AudioCommand::Telemetry(telemetry) => {
            if state.audio.is_running() {
                if telemetry.level >= SILENCE_LEVEL {
                    state.audio.quiet_since = None;
                } else {
                    state.audio.quiet_since.get_or_insert(now);
                }
                state.audio.telemetry = telemetry;
            }
        }
        AudioCommand::DevicesListed(devices) => state.audio.devices = devices,
    }
}

fn start(state: &mut AppState, source: AudioSource, fx: &mut Vec<Effect>) {
    let audio = &mut state.audio;
    audio.request += 1;
    audio.status = AudioStatus::Starting;
    audio.source = Some(source.clone());
    audio.error = None;
    audio.telemetry = Telemetry::default();
    audio.started_at = None;
    audio.quiet_since = None;
    let device = state.settings.audio_device.clone();
    fx.push(Effect::StartAudio {
        request: audio.request,
        source,
        device,
    });
}

fn stop(state: &mut AppState, fx: &mut Vec<Effect>) {
    if state.audio.status != AudioStatus::Idle {
        fx.push(Effect::StopAudio);
    }
    // 让还在路上的"已启动"回报失效。
    state.audio.request += 1;
    go_idle(state);
}

fn go_idle(state: &mut AppState) {
    let audio = &mut state.audio;
    audio.status = AudioStatus::Idle;
    audio.source = None;
    audio.started_at = None;
    audio.quiet_since = None;
    audio.telemetry = Telemetry::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{Ctx, SplitMix64};
    use crate::command::Command;
    use crate::update::update;

    fn send_at(state: &mut AppState, ms: i64, cmd: AudioCommand) {
        let mut rng = SplitMix64::new(1);
        let mut ctx = Ctx::new(WallMs(ms), &mut rng);
        update(state, Command::Audio(cmd), &mut ctx);
    }

    #[test]
    fn brief_silence_between_songs_does_not_flash_notice() {
        let mut s = AppState::default();
        send_at(&mut s, 1_000, AudioCommand::StartSystem);
        let request = s.audio().request;
        send_at(&mut s, 1_100, AudioCommand::Started { request });
        assert!(!s.audio().silence_hint(WallMs(9_000)));
        assert!(s.audio().silence_hint(WallMs(11_100)));

        // 有声音后立刻消除提示并清空静音计时
        send_at(
            &mut s,
            12_000,
            AudioCommand::Telemetry(Telemetry {
                level: 0.2,
                ..Telemetry::default()
            }),
        );
        assert!(!s.audio().silence_hint(WallMs(12_000)));

        // 短暂无声 4 秒不闪烁提示，满 10 秒才再次提示
        send_at(
            &mut s,
            13_000,
            AudioCommand::Telemetry(Telemetry::default()),
        );
        assert!(!s.audio().silence_hint(WallMs(17_000)));
        assert!(s.audio().silence_hint(WallMs(23_000)));
    }
}
