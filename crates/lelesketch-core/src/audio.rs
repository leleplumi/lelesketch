//! Audio track storage, waveform peak extraction, trimming, timeline slicing, and WAV encoding.

use std::io::Write;
use std::path::Path;

/// Number of waveform peak buckets computed per second of audio.
pub const PEAKS_PER_SECOND: usize = 100;

/// Decoded PCM audio track attached to a project timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrack {
    pub name: String,
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved normalized samples in `-1.0..=1.0`.
    pub samples: Vec<f32>,
    /// Precomputed `(min, max)` amplitude buckets at [`PEAKS_PER_SECOND`] Hz.
    pub peaks: Vec<(f32, f32)>,
    /// Playback gain multiplier (`0.0..=1.5`).
    pub volume: f32,
    pub muted: bool,
    /// Timeline frame offset (`> 0` delays audio start; `< 0` trims leading timeline silence).
    pub offset_frames: i32,
    /// Non-destructive trim-in point inside the raw audio clip (seconds).
    pub trim_start_secs: f64,
    /// Non-destructive trim-out point inside the raw audio clip (`None` = full raw end).
    pub trim_end_secs: Option<f64>,
}

impl AudioTrack {
    /// Creates an [`AudioTrack`] from interleaved `f32` PCM samples and builds its waveform peaks.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        sample_rate: u32,
        channels: u16,
        samples: Vec<f32>,
    ) -> Self {
        let mut track = Self {
            name: name.into(),
            sample_rate: sample_rate.max(1),
            channels: channels.max(1),
            samples,
            peaks: Vec::new(),
            volume: 1.0,
            muted: false,
            offset_frames: 0,
            trim_start_secs: 0.0,
            trim_end_secs: None,
        };
        track.rebuild_peaks();
        track
    }

    /// Total duration of the raw untrimmed audio clip in seconds.
    #[must_use]
    pub fn duration_secs(&self) -> f64 {
        let frame_count = self.samples.len() / usize::from(self.channels);
        (frame_count as f64) / f64::from(self.sample_rate)
    }

    /// Clamped trim-in timestamp in seconds (`0.0..=duration_secs()`).
    #[must_use]
    pub fn effective_start_secs(&self) -> f64 {
        self.trim_start_secs.clamp(0.0, self.duration_secs())
    }

    /// Clamped trim-out timestamp in seconds (`effective_start_secs()..=duration_secs()`).
    #[must_use]
    pub fn effective_end_secs(&self) -> f64 {
        let raw = self.duration_secs();
        let start = self.effective_start_secs();
        self.trim_end_secs.unwrap_or(raw).clamp(start, raw)
    }

    /// Playable duration of the trimmed clip in seconds.
    #[must_use]
    pub fn clipped_duration_secs(&self) -> f64 {
        (self.effective_end_secs() - self.effective_start_secs()).max(0.0)
    }

    /// Resets In/Out trim markers back to the full clip bounds.
    pub fn reset_trim(&mut self) {
        self.trim_start_secs = 0.0;
        self.trim_end_secs = None;
    }

    /// Recomputes downsampled waveform `(min, max)` peak buckets for fast UI rendering.
    pub fn rebuild_peaks(&mut self) {
        self.peaks.clear();
        let ch = usize::from(self.channels);
        let total_frames = self.samples.len() / ch;
        if total_frames == 0 {
            return;
        }
        let frames_per_bucket = ((self.sample_rate as usize) / PEAKS_PER_SECOND).max(1);
        for chunk in self.samples.chunks(frames_per_bucket * ch) {
            let mut min_v = f32::INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for frame in chunk.chunks_exact(ch) {
                let mono = frame.iter().copied().sum::<f32>() / (ch as f32);
                min_v = min_v.min(mono);
                max_v = max_v.max(mono);
            }
            if min_v.is_finite() && max_v.is_finite() {
                self.peaks
                    .push((min_v.clamp(-1.0, 1.0), max_v.clamp(-1.0, 1.0)));
            }
        }
    }

    fn trimmed_sample_bounds(&self) -> (usize, usize) {
        let ch = usize::from(self.channels);
        let total_frames = self.samples.len() / ch;
        let start_f = (self.effective_start_secs() * f64::from(self.sample_rate)).round() as usize;
        let end_f = (self.effective_end_secs() * f64::from(self.sample_rate)).round() as usize;
        let s = start_f.min(total_frames);
        let e = end_f.clamp(s, total_frames);
        (s * ch, e * ch)
    }

    /// Extracts an interleaved `f32` slice starting at timeline `timeline_secs` for live playback.
    ///
    /// Returns `(leading_silence_secs, samples)` honoring `offset_frames` and trim points.
    #[must_use]
    pub fn slice_for_playback(&self, timeline_secs: f64, fps: f32) -> (f64, Vec<f32>) {
        if self.muted || self.volume <= 0.0 || self.samples.is_empty() {
            return (0.0, Vec::new());
        }
        let (trim_s, trim_e) = self.trimmed_sample_bounds();
        if trim_e <= trim_s {
            return (0.0, Vec::new());
        }
        let ch = usize::from(self.channels);
        let gain = self.volume.clamp(0.0, 1.5);
        let offset_secs = f64::from(self.offset_frames) / f64::from(fps.max(1.0));
        let rel_secs = timeline_secs - offset_secs;

        if rel_secs < 0.0 {
            let scaled = self.samples[trim_s..trim_e]
                .iter()
                .map(|&s| (s * gain).clamp(-1.0, 1.0))
                .collect();
            return (-rel_secs, scaled);
        }

        let start_frame = (rel_secs * f64::from(self.sample_rate)).round() as usize;
        let start_idx = trim_s.saturating_add(start_frame.saturating_mul(ch));
        if start_idx >= trim_e {
            return (0.0, Vec::new());
        }
        let scaled = self.samples[start_idx..trim_e]
            .iter()
            .map(|&s| (s * gain).clamp(-1.0, 1.0))
            .collect();
        (0.0, scaled)
    }

    /// Extracts a short windowed audio grain (~80–120ms) at `timeline_secs` for timeline scrubbing.
    #[must_use]
    pub fn slice_scrub_grain(&self, timeline_secs: f64, fps: f32, grain_secs: f64) -> Vec<f32> {
        if self.muted || self.volume <= 0.0 || self.samples.is_empty() {
            return Vec::new();
        }
        let (trim_s, trim_e) = self.trimmed_sample_bounds();
        if trim_e <= trim_s {
            return Vec::new();
        }
        let offset_secs = f64::from(self.offset_frames) / f64::from(fps.max(1.0));
        let rel_secs = timeline_secs - offset_secs;
        if rel_secs < 0.0 {
            return Vec::new();
        }
        let ch = usize::from(self.channels);
        let start_frame = (rel_secs * f64::from(self.sample_rate)).round() as usize;
        let start_idx = trim_s.saturating_add(start_frame.saturating_mul(ch));
        if start_idx >= trim_e {
            return Vec::new();
        }
        let grain_frames =
            (grain_secs.clamp(0.02, 0.25) * f64::from(self.sample_rate)).round() as usize;
        let end_idx = (start_idx + grain_frames * ch).min(trim_e);
        let count_frames = (end_idx - start_idx) / ch;
        if count_frames == 0 {
            return Vec::new();
        }
        let fade_frames = (count_frames / 6).max(1);
        let gain = self.volume.clamp(0.0, 1.5);
        let mut out = Vec::with_capacity(end_idx - start_idx);
        for f in 0..count_frames {
            let env = if f < fade_frames {
                (f as f32 + 1.0) / (fade_frames as f32)
            } else if f + fade_frames >= count_frames {
                ((count_frames - f) as f32) / (fade_frames as f32)
            } else {
                1.0
            };
            let base = start_idx + f * ch;
            for c in 0..ch {
                out.push((self.samples[base + c] * gain * env).clamp(-1.0, 1.0));
            }
        }
        out
    }

    /// Renders `total_duration_secs` of timeline-aligned 16-bit PCM samples.
    #[must_use]
    pub fn render_timeline_pcm_i16(&self, total_duration_secs: f64, fps: f32) -> Vec<i16> {
        let ch = usize::from(self.channels);
        let total_frames =
            (total_duration_secs.max(0.0) * f64::from(self.sample_rate)).round() as usize;
        let mut out = vec![0_i16; total_frames.saturating_mul(ch)];
        if self.muted || self.volume <= 0.0 || self.samples.is_empty() || total_frames == 0 {
            return out;
        }

        let (trim_s, trim_e) = self.trimmed_sample_bounds();
        let clip_frames = (trim_e.saturating_sub(trim_s)) / ch;
        if clip_frames == 0 {
            return out;
        }

        let gain = self.volume.clamp(0.0, 1.5);
        let offset_secs = f64::from(self.offset_frames) / f64::from(fps.max(1.0));
        let offset_frames_pcm = (offset_secs * f64::from(self.sample_rate)).round() as isize;

        for dst_f in 0..total_frames {
            let src_f = (dst_f as isize) - offset_frames_pcm;
            if src_f < 0 || (src_f as usize) >= clip_frames {
                continue;
            }
            let s_base = trim_s + (src_f as usize) * ch;
            let d_base = dst_f * ch;
            for c in 0..ch {
                let v = (self.samples[s_base + c] * gain).clamp(-1.0, 1.0);
                out[d_base + c] = (v * f32::from(i16::MAX)).round() as i16;
            }
        }
        out
    }

    /// Encodes timeline-aligned 16-bit PCM audio as a standard RIFF/WAVE byte buffer.
    #[must_use]
    pub fn encode_wav_bytes(&self, total_duration_secs: f64, fps: f32) -> Vec<u8> {
        let pcm = self.render_timeline_pcm_i16(total_duration_secs, fps);
        let data_bytes = (pcm.len() * 2) as u32;
        let block_align = self.channels * 2;
        let byte_rate = self.sample_rate * u32::from(block_align);

        let mut buf = Vec::with_capacity(44 + data_bytes as usize);
        let _ = buf.write_all(b"RIFF");
        let _ = buf.write_all(&(36 + data_bytes).to_le_bytes());
        let _ = buf.write_all(b"WAVE");
        let _ = buf.write_all(b"fmt ");
        let _ = buf.write_all(&16_u32.to_le_bytes());
        let _ = buf.write_all(&1_u16.to_le_bytes()); // PCM
        let _ = buf.write_all(&self.channels.to_le_bytes());
        let _ = buf.write_all(&self.sample_rate.to_le_bytes());
        let _ = buf.write_all(&byte_rate.to_le_bytes());
        let _ = buf.write_all(&block_align.to_le_bytes());
        let _ = buf.write_all(&16_u16.to_le_bytes());
        let _ = buf.write_all(b"data");
        let _ = buf.write_all(&data_bytes.to_le_bytes());
        for sample in pcm {
            let _ = buf.write_all(&sample.to_le_bytes());
        }
        buf
    }

    /// Writes timeline-aligned audio to a `.wav` file on disk.
    pub fn export_wav_to_file(
        &self,
        path: &Path,
        total_duration_secs: f64,
        fps: f32,
    ) -> Result<(), String> {
        let bytes = self.encode_wav_bytes(total_duration_secs, fps);
        std::fs::write(path, bytes).map_err(|e| format!("Failed to write WAV: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_encoding_writes_valid_riff_header_and_offset() {
        let track = AudioTrack::new("beep", 8000, 1, vec![0.5; 4000]);
        let wav = track.encode_wav_bytes(1.0, 12.0);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 8000 * 2);

        let mut offset_track = track;
        offset_track.offset_frames = 6; // 0.5s delay at 12 FPS
        let pcm = offset_track.render_timeline_pcm_i16(1.0, 12.0);
        assert_eq!(pcm[0], 0);
        assert!(pcm[4500] > 1000);
    }

    #[test]
    fn trim_in_out_slices_audio_and_scrub_grain_cleanly() {
        let mut samples = Vec::new();
        for i in 0..8000 {
            samples.push(if i < 4000 { 0.1 } else { 0.8 });
        }
        let mut track = AudioTrack::new("split", 8000, 1, samples);
        track.trim_start_secs = 0.5;
        track.trim_end_secs = Some(0.75);
        assert!((track.clipped_duration_secs() - 0.25).abs() < 1e-4);

        let (_, playback) = track.slice_for_playback(0.0, 12.0);
        assert_eq!(playback.len(), 2000);
        assert!((playback[0] - 0.8).abs() < 1e-4);

        let grain = track.slice_scrub_grain(0.05, 12.0, 0.08);
        assert!(!grain.is_empty());
    }
}
