/// What a diagnostic is about, with what it found. Its `Display` is the
/// only wording; tests compare the variant and its values.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum DiagnosticKind {
    #[error("{}waveform exceeded -1.0..1.0 at {points} points and was flattened", waves(*.wave))]
    WaveClamped { wave: Option<usize>, points: usize },
    #[error("{}waveform does not wrap smoothly (seam {seam:.4}); expect a buzz", waves(*.wave))]
    Seam { wave: Option<usize>, seam: f32 },
    #[error("{}waveform has a DC offset of {dc:.4}", waves(*.wave))]
    DcOffset { wave: Option<usize>, dc: f32 },
    #[error(
        "{}waveform never rises through 0, so notes start at phase 0 as written",
        waves(*.wave)
    )]
    NoRisingZero { wave: Option<usize> },
    #[error("{}waveform peaks at only {peak:.3}", waves(*.wave))]
    LowPeak { wave: Option<usize>, peak: f32 },
    #[error("release = 0 cuts the note mid-cycle and will click")]
    ReleaseZero,
    #[error("envelope.{field} left 0..1 at {points} points and was clamped")]
    CurveClamped { field: &'static str, points: usize },
    #[error("lfo wave exceeded -1.0..1.0 at {points} points and was flattened")]
    LfoClamped { points: usize },
    #[error("osc slopes[{index}] left 0..1 at {points} points and was clamped")]
    SlopeClamped { index: usize, points: usize },
    #[error(
        "cutoff {cutoff} Hz is above the {ceiling:.0} Hz ceiling at {sample_rate} Hz \
         and plays as {ceiling:.0} Hz"
    )]
    CutoffAbove {
        cutoff: f64,
        ceiling: f64,
        sample_rate: u32,
    },
    #[error("cutoff {cutoff} Hz is below the {floor} Hz floor and plays as {floor} Hz")]
    CutoffBelow { cutoff: f64, floor: f64 },
    #[error(
        "tuning: {} above Nyquist ({nyquist} Hz at {sample_rate} Hz) and fold to lower pitches",
        notes(*.first, *.last, *.count)
    )]
    AboveNyquist {
        first: u8,
        last: u8,
        count: usize,
        nyquist: f32,
        sample_rate: u32,
    },
    #[error("osc has one waveform, so `{field}` does nothing")]
    OneWaveform { field: &'static str },
    #[error(
        "the scene plays {built} instruments, more than {most}; each call to \
         synth.instrument is a new one, so build it once and keep it in a `local`"
    )]
    Instruments { built: usize, most: usize },
    #[error(
        "keyboard is connected to nothing, so its keys play no notes; \
         route them with keys:connect(instrument)"
    )]
    KeyboardUnconnected,
    #[error(
        "midi is connected to nothing, so its notes play nothing; \
         route them with pads:connect(instrument)"
    )]
    MidiUnconnected,
    #[error("keyboard: {key} is {written} here, so {default} {}", kept(.left))]
    KeyTaken {
        key: String,
        written: &'static str,
        default: &'static str,
        /// the keys `default` keeps
        left: Vec<String>,
    },
    #[error("instrument/{name}.lua is left out of the picker: {error}")]
    LeftOut { name: String, error: String },
    /// what a scene passed to `synth.log` at this severity
    #[error("{message}")]
    Log { severity: Severity, message: String },
}

fn waves(wave: Option<usize>) -> String {
    wave.map(|k| format!("waves[{k}]: ")).unwrap_or_default()
}

fn notes(first: u8, last: u8, count: usize) -> String {
    if first == last {
        format!("note {first} is")
    } else {
        format!("{count} notes from {first} to {last} are")
    }
}

fn kept(left: &[String]) -> String {
    match left {
        [] => "has no key".to_string(),
        keys => format!("keeps {}", keys.join(" and ")),
    }
}

/// The group a diagnostic is shown under. Deciding how serious each is
/// stays out of the checks, so a stricter policy later changes one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Category {
    /// a baked shape that will sound wrong: flattened, buzzing, off-center,
    /// or clicking
    Shape,
    /// a value outside the range the engine plays, used anyway or clamped
    Range,
    /// a field set where it has no effect
    Unused,
    /// what a scene passed to `synth.log` at this severity
    Log(Severity),
    /// a scene built in a way that is likely a mistake, such as a new
    /// instrument per note
    Build,
}

/// How serious a diagnostic or log event is: one scale for tracing,
/// diagnostics, and `synth.log`. Only [`Category::severity`] decides
/// a diagnostic's.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Severity {
    Debug,
    Info,
    Warn,
    Error,
}

impl Severity {
    /// As it is printed, from any source: tracing's own name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    /// As it is written: in Lua, `settings.lua`, `--log-level`, and filters.
    pub fn name(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }

    /// The OpenTelemetry `SeverityNumber`: the first of each level's range.
    pub fn otel(self) -> u8 {
        match self {
            Self::Debug => 5,
            Self::Info => 9,
            Self::Warn => 13,
            Self::Error => 17,
        }
    }
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::Shape => "shape",
            Self::Range => "range",
            Self::Unused => "unused",
            Self::Log(_) => "log",
            Self::Build => "build",
        }
    }

    pub fn severity(self) -> Severity {
        match self {
            Self::Shape | Self::Range | Self::Unused | Self::Build => Severity::Warn,
            Self::Log(severity) => severity,
        }
    }
}

impl DiagnosticKind {
    pub fn category(&self) -> Category {
        match self {
            Self::WaveClamped { .. }
            | Self::Seam { .. }
            | Self::DcOffset { .. }
            | Self::NoRisingZero { .. }
            | Self::LowPeak { .. }
            | Self::ReleaseZero => Category::Shape,
            Self::CurveClamped { .. }
            | Self::LfoClamped { .. }
            | Self::SlopeClamped { .. }
            | Self::CutoffAbove { .. }
            | Self::CutoffBelow { .. }
            | Self::AboveNyquist { .. } => Category::Range,
            Self::OneWaveform { .. } => Category::Unused,
            Self::Instruments { .. }
            | Self::KeyboardUnconnected
            | Self::MidiUnconnected
            | Self::KeyTaken { .. }
            | Self::LeftOut { .. } => Category::Build,
            Self::Log { severity, .. } => Category::Log(*severity),
        }
    }
}

/// Something the loader noticed about a scene that does not stop it loading.
#[derive(Clone, Debug, PartialEq, miette::Diagnostic)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    /// `file:line` of the constructor that built the value it is about,
    /// filled in once the scene's structure is known
    pub at: Option<String>,
    /// what the scene attached, in its order: `synth.log` fields
    pub fields: Vec<(String, serde_json::Value)>,
}

impl Diagnostic {
    pub(crate) fn new(kind: DiagnosticKind) -> Self {
        Self {
            kind,
            at: None,
            fields: Vec::new(),
        }
    }

    /// The message, then each field as `key=value`.
    pub fn text(&self) -> String {
        let mut text = self.kind.to_string();
        for (key, value) in &self.fields {
            text.push_str(&format!(" {key}={value}"));
        }
        text
    }

    pub fn severity(&self) -> Severity {
        self.kind.category().severity()
    }
}

impl std::error::Error for Diagnostic {}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.at {
            Some(at) => write!(
                f,
                "{}  ({at}, {})",
                self.text(),
                self.kind.category().label()
            ),
            None => write!(f, "{}  ({})", self.text(), self.kind.category().label()),
        }
    }
}
