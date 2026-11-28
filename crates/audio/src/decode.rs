//! 音频文件流式解码（symphonia），到结尾自动从头循环。输出交错立体声 f32。

use std::fs::File;
use std::path::{Path, PathBuf};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("不支持的音频格式")]
    Unsupported,
    #[error("无法读取文件：{0}")]
    Io(String),
    #[error("解码失败：{0}")]
    Decode(String),
}

#[derive(Debug, thiserror::Error)]
pub enum ClipError {
    #[error("不支持的音频格式（仅支持 mp3、wav、ogg、flac、m4a、aac）")]
    Unsupported,
    #[error("无法读取音频文件：{0}")]
    Io(String),
    #[error("音频解码失败：{0}")]
    Decode(String),
    #[error("音频文件中没有可播放的声音")]
    Empty,
    #[error("提示音时长超过 {max_seconds} 秒，请选择不超过 {max_seconds} 秒的音频")]
    TooLong { max_seconds: u64 },
}

/// 一次性解码后的短提示音（交错立体声 f32）。
pub struct DecodedClip {
    pub sample_rate: u32,
    pub stereo: Vec<f32>,
    pub duration_ms: u64,
}

/// 将本地音频一次性解码为交错立体声，并强制校验总时长不超过 `max_duration_ms`。
///
/// # Errors
/// 文件不可读、格式不受支持、空音频或时长超限时返回 `ClipError`。
pub fn decode_clip(path: &Path, max_duration_ms: u64) -> Result<DecodedClip, ClipError> {
    let mut inner = FileDecoder::open(path).map_err(|e| match e {
        DecodeError::Unsupported => ClipError::Unsupported,
        DecodeError::Io(s) => ClipError::Io(s),
        DecodeError::Decode(s) => ClipError::Decode(s),
    })?;
    let rate = u64::from(inner.sample_rate.max(1));
    // 保留 20 ms 帧边界容差，避免恰为 15.00 s 的有损压缩帧被误拒。
    let max_frames = max_duration_ms.saturating_mul(rate) / 1000 + rate / 50;
    let mut stereo = Vec::new();
    loop {
        let packet = match inner.format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::ResetRequired) => {
                inner.decoder.reset();
                continue;
            }
            Err(e) => return Err(ClipError::Io(e.to_string())),
        };
        if packet.track_id != inner.track_id {
            continue;
        }
        match inner.decoder.decode(&packet) {
            Ok(buffer) => {
                let channels = buffer.spec().channels().count().max(1);
                inner.scratch.clear();
                buffer.copy_to_vec_interleaved(&mut inner.scratch);
                to_stereo(&inner.scratch, channels, &mut stereo);
                if (stereo.len() / 2) as u64 > max_frames {
                    return Err(ClipError::TooLong {
                        max_seconds: (max_duration_ms / 1000).max(1),
                    });
                }
            }
            Err(SymError::DecodeError(_)) => {}
            Err(e) => return Err(ClipError::Decode(e.to_string())),
        }
    }
    if stereo.is_empty() {
        return Err(ClipError::Empty);
    }
    let frames = (stereo.len() / 2) as u64;
    let duration_ms = frames.saturating_mul(1000) / rate;
    Ok(DecodedClip {
        sample_rate: inner.sample_rate,
        stereo,
        duration_ms,
    })
}

pub struct FileDecoder {
    path: PathBuf,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    sample_rate: u32,
    scratch: Vec<f32>,
}

impl FileDecoder {
    /// # Errors
    /// 文件打不开、格式不支持或没有音轨。
    pub fn open(path: &Path) -> Result<Self, DecodeError> {
        let file = File::open(path).map_err(|e| DecodeError::Io(e.to_string()))?;
        let stream = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(map_open_error)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or(DecodeError::Unsupported)?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or(DecodeError::Unsupported)?;
        let sample_rate = params.sample_rate.ok_or(DecodeError::Unsupported)?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(map_open_error)?;
        let track_id = track.id;
        Ok(Self {
            path: path.to_path_buf(),
            format,
            decoder,
            track_id,
            sample_rate,
            scratch: Vec::new(),
        })
    }

    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// 解码下一段并追加到 `out`（交错立体声）。到文件尾时重新打开文件循环播放。
    ///
    /// # Errors
    /// 文件在播放中变得不可读，或整个文件解不出任何声音。
    pub fn next_stereo(&mut self, out: &mut Vec<f32>) -> Result<(), DecodeError> {
        let mut empty_loops = 0;
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    empty_loops += 1;
                    if empty_loops > 1 {
                        return Err(DecodeError::Decode("文件中没有可播放的声音".into()));
                    }
                    *self = Self::open(&self.path)?;
                    continue;
                }
                Err(SymError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => return Err(DecodeError::Io(e.to_string())),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buffer) => {
                    let channels = buffer.spec().channels().count().max(1);
                    self.scratch.clear();
                    buffer.copy_to_vec_interleaved(&mut self.scratch);
                    to_stereo(&self.scratch, channels, out);
                    return Ok(());
                }
                // 个别损坏的帧直接跳过。
                Err(SymError::DecodeError(_)) => {}
                Err(e) => return Err(DecodeError::Decode(e.to_string())),
            }
        }
    }
}

fn map_open_error(e: SymError) -> DecodeError {
    match e {
        SymError::Unsupported(_) => DecodeError::Unsupported,
        SymError::IoError(e) => DecodeError::Io(e.to_string()),
        other => DecodeError::Decode(other.to_string()),
    }
}

/// 单声道复制到两个声道；多声道取前两个。
fn to_stereo(input: &[f32], channels: usize, out: &mut Vec<f32>) {
    match channels {
        1 => out.extend(input.iter().flat_map(|&s| [s, s])),
        2 => out.extend_from_slice(input),
        n => out.extend(input.chunks_exact(n).flat_map(|f| [f[0], f[1]])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(path: &Path, rate: u32, samples: &[i16]) {
        let data_len = u32::try_from(samples.len() * 2).unwrap();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2).to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        bytes.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn decodes_mono_wav_to_stereo_and_loops() {
        let path = std::env::temp_dir().join(format!("yume-decode-{}.wav", std::process::id()));
        wav(&path, 22_050, &[0, 16_384, -16_384, 0]);
        let mut d = FileDecoder::open(&path).unwrap();
        assert_eq!(d.sample_rate(), 22_050);
        let mut out = Vec::new();
        for _ in 0..3 {
            d.next_stereo(&mut out).unwrap();
        }
        assert!(out.len() >= 8 * 2, "循环后应持续有输出");
        assert!((out[2] - 0.5).abs() < 1e-3 && (out[3] - 0.5).abs() < 1e-3);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_non_audio() {
        let path = std::env::temp_dir().join(format!("yume-decode-{}.mp3", std::process::id()));
        std::fs::write(&path, b"definitely not audio").unwrap();
        assert!(FileDecoder::open(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn decode_clip_accepts_short_and_rejects_over_limit() {
        let ok_path = std::env::temp_dir().join(format!("yume-clip-ok-{}.wav", std::process::id()));
        let long_path =
            std::env::temp_dir().join(format!("yume-clip-long-{}.wav", std::process::id()));
        wav(&ok_path, 8_000, &vec![1000i16; 8_000]);
        let clip = decode_clip(&ok_path, 15_000).unwrap();
        assert_eq!(clip.sample_rate, 8_000);
        assert!((900..=1100).contains(&clip.duration_ms));

        wav(&long_path, 8_000, &vec![1000i16; 8_000 * 3]);
        let err = decode_clip(&long_path, 2_000);
        assert!(matches!(err, Err(ClipError::TooLong { max_seconds: 2 })));

        let _ = std::fs::remove_file(ok_path);
        let _ = std::fs::remove_file(long_path);
    }
}
