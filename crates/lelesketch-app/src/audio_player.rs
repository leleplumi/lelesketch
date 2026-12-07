//! Audio file decoding and timeline-synced playback powered by `rodio`.

use std::fs::File;
use std::num::NonZero;
use std::path::Path;
use std::time::Duration;

use lelesketch_core::AudioTrack;
use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

/// Manages live OS audio playback synchronized to the animation timeline.
pub(crate) struct AudioPlaybackEngine {
    sink_handle: Option<MixerDeviceSink>,
    player: Option<Player>,
}

impl AudioPlaybackEngine {
    /// Opens the default audio output stream if available on this host.
    #[must_use]
    pub(crate) fn new() -> Self {
        match DeviceSinkBuilder::open_default_sink() {
            Ok(handle) => {
                let player = Player::connect_new(handle.mixer());
                Self {
                    sink_handle: Some(handle),
                    player: Some(player),
                }
            }
            Err(_) => Self {
                sink_handle: None,
                player: None,
            },
        }
    }

    /// Starts playing `track` from timeline position `timeline_secs`.
    pub(crate) fn start_at(&mut self, track: &AudioTrack, timeline_secs: f64, fps: f32) {
        self.stop();
        if self.sink_handle.is_none() || track.muted {
            return;
        }
        let (delay_secs, samples) = track.slice_for_playback(timeline_secs, fps);
        if samples.is_empty() {
            return;
        }
        let Some(ch) = NonZero::new(track.channels) else {
            return;
        };
        let Some(sr) = NonZero::new(track.sample_rate) else {
            return;
        };

        if let Some(player) = &self.player {
            let src = SamplesBuffer::new(ch, sr, samples);
            if delay_secs > 0.001 {
                let delayed = src.delay(Duration::from_secs_f64(delay_secs));
                player.append(delayed);
            } else {
                player.append(src);
            }
            player.play();
        }
    }

    /// Plays a short windowed scrub grain at `timeline_secs` while dragging or clicking frames.
    pub(crate) fn play_scrub_grain(&mut self, track: &AudioTrack, timeline_secs: f64, fps: f32) {
        if self.sink_handle.is_none() || track.muted {
            return;
        }
        let samples = track.slice_scrub_grain(timeline_secs, fps, 0.09);
        if samples.is_empty() {
            return;
        }
        let Some(ch) = NonZero::new(track.channels) else {
            return;
        };
        let Some(sr) = NonZero::new(track.sample_rate) else {
            return;
        };
        if let Some(player) = &self.player {
            player.stop();
            player.append(SamplesBuffer::new(ch, sr, samples));
            player.play();
        }
    }

    /// Stops any currently playing timeline audio immediately.
    pub(crate) fn stop(&mut self) {
        if let Some(player) = &self.player {
            player.stop();
        }
    }

    /// Returns `true` if audio is actively outputting samples right now.
    #[must_use]
    pub(crate) fn is_active(&self) -> bool {
        self.player.as_ref().is_some_and(|p| !p.empty())
    }
}

/// Decodes a WAV/MP3/OGG/FLAC file into an [`AudioTrack`] ready for waveform display and sync.
pub(crate) fn decode_audio_file(path: &Path) -> Result<AudioTrack, String> {
    let file = File::open(path).map_err(|e| format!("Failed to open audio file: {e}"))?;
    let decoder = Decoder::try_from(file).map_err(|e| format!("Failed to decode audio: {e}"))?;
    let channels = decoder.channels().get();
    let sample_rate = decoder.sample_rate().get();
    let samples: Vec<f32> = decoder.collect();
    if samples.is_empty() {
        return Err("Audio file contained zero playable samples".to_owned());
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("audio")
        .to_owned();
    Ok(AudioTrack::new(name, sample_rate, channels, samples))
}
