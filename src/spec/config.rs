use std::path::PathBuf;
use std::time::Duration;

/// Settings for the machine synth runs on, from `config.lua`, as opposed to
/// a scene, which a song carries from one machine to another. Every field is set:
/// the embedded `lua/config/options.lua` supplies whatever a user file omits.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Config {
    /// Frames per device callback. `None` leaves it to the platform.
    pub buffer_frames: Option<u32>,
    /// Events the input side can queue before the audio thread reads them.
    pub queue: usize,
    /// Where `require` looks after the scene's own folder. `None` when there
    /// is no home directory to put the default in.
    pub custom_dir: Option<PathBuf>,
    /// A scene playing more instruments than this gets a warning.
    pub instruments_warn: usize,
    pub input: InputConfig,
    pub tui: TuiConfig,
    pub log: LogConfig,
}

/// Inputs: `input.*` in `config.lua`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct InputConfig {
    pub audio: InputAudioConfig,
}

/// Hardware device input: `input.audio` in `config.lua`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct InputAudioConfig {
    /// Which device input channel the input.audio meter shows (1-indexed,
    /// 0: loudest).
    pub channel: usize,
}

/// Configure `log.jsonl` records and retention.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct LogConfig {
    /// the least severe event recorded
    pub level: super::Severity,
    /// hours of rotated files kept
    pub age_hours: u64,
    /// KiB of log kept, the current file included; the current file
    /// rotates once it alone reaches this
    pub size_kb: u64,
    /// true: prune on any limit being met;
    /// false: prune only on all limits being met.
    pub strict: bool,
}

/// How the terminal view runs and draws.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TuiConfig {
    /// Time between redraws, and the longest a key read waits.
    pub poll: Duration,
    /// How long a peak marker holds before it falls.
    pub meter_hold: Duration,
    /// How long a fall across the whole meter takes.
    pub meter_fall: Duration,
    /// The quietest level the meter shows, in dB below full scale.
    pub meter_floor_db: f32,
    /// How far back each latency row's readings reach.
    pub latency_window: Duration,
    /// Timing records the callback can push before the view drains them;
    /// the ring is allocated once, when the session opens.
    pub latency_records: usize,
    /// The latency scale's left end, in ms; below `latency_ceil_ms`.
    pub latency_floor_ms: f32,
    /// The latency scale's right end, in ms.
    pub latency_ceil_ms: f32,
    pub input_budget: Budget,
    pub midi_budget: Budget,
    pub render_budget: Budget,
    pub output_budget: Budget,
    pub total_budget: Budget,
    /// Frames per second below which the view's rate turns yellow, then
    /// red; `danger` is below `warn`, since a higher rate is better.
    pub fps: Budget,
    /// Faults each producing thread can push before the view drains them;
    /// each ring is allocated once, when the stream opens.
    pub faults: usize,
    /// The stream the scope reads at start.
    pub source_stream: StreamName,
    /// The channel the scope reads at start, from 1; 0 is the mix of all.
    pub source_channel: usize,
    /// How much of each stream its tee holds for the view to drain.
    pub source_tee: Duration,
    /// How much of its source the scope keeps to find a trigger in.
    pub scope_history: Duration,
    /// Cycles of the sounding pitch the scope's window spans.
    pub scope_cycles: f32,
    /// How much of its source the scope spans when no pitch is found.
    pub scope_window: Duration,
    /// How alike, 0 to 1, one period must be to the next to be a pitch.
    pub scope_clarity: f32,
    /// The lowest pitch the scope finds, in hz, at the bottom of its marker.
    pub scope_floor_hz: f32,
    /// The highest pitch the scope finds, in hz, at the top of its marker.
    pub scope_ceil_hz: f32,
    /// Samples per spectrum transform, a power of two.
    pub spectrum_size: usize,
    /// The quietest level the spectrum shows, in dB below full scale.
    pub spectrum_floor_db: f32,
    /// Percent of the scope pane the spectrum takes.
    pub spectrum_height: f32,
}

/// A stream of frames a view can read, by the name `config.lua` gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum StreamName {
    /// what the device plays, after the clamp
    OutputAudio,
    /// what hardware device input hears
    InputAudio,
}

impl StreamName {
    pub const ALL: [Self; 2] = [Self::InputAudio, Self::OutputAudio];

    pub fn name(self) -> &'static str {
        match self {
            Self::OutputAudio => "output.audio",
            Self::InputAudio => "input.audio",
        }
    }
}

/// Where a reading turns yellow, then red: ms for a latency stage, where
/// `warn` is below `danger`, or frames per second for the view.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Budget {
    pub warn: f32,
    pub danger: f32,
}
