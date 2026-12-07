/// Why a patch failed to load. Each variant names where in the patch it
/// failed, so a caller can match on the reason and still print the place.
#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("{what}: unknown field `{field}`; expected one of {}", .expected.join(", "))]
    UnknownField {
        what: String,
        field: String,
        expected: Vec<&'static str>,
    },

    #[error("{what}: `{field}` is missing")]
    MissingField { what: String, field: &'static str },

    #[error("{what}: `{field}` must be {expected}, got {got}")]
    WrongType {
        what: String,
        field: &'static str,
        expected: &'static str,
        got: String,
    },

    #[error("{what}: `{field}` is {value}; must be {bound}")]
    OutOfRange {
        what: String,
        field: &'static str,
        value: f64,
        bound: String,
    },

    #[error(
        "{what}: expected {}, got {} made at {at}",
        article(expected),
        article(got)
    )]
    WrongKind {
        what: String,
        expected: &'static str,
        got: String,
        at: String,
    },

    #[error(
        "{what}: expected {}, got a plain table; build it with {}",
        article(expected),
        constructor(expected)
    )]
    PlainTable {
        what: String,
        expected: &'static str,
    },

    #[error("{what}: expected {}, got a {got}", article(expected))]
    NotATable {
        what: String,
        expected: &'static str,
        got: &'static str,
    },

    #[error(
        "a patch must return an instrument or a sequence, got {} made at {at}",
        article(got)
    )]
    RootKind { got: String, at: String },

    #[error(
        "a patch must return synth.instrument({{…}}) or synth.sequence({{…}}), got a plain table"
    )]
    RootPlainTable,

    #[error(
        "{what}: `{field}` applies only to the patch's root; \
         set it on the sequence (instrument made at {at})"
    )]
    RootOnly {
        what: String,
        field: &'static str,
        at: String,
    },

    #[error("{what} contains itself; a patch cannot hold a cycle")]
    Cycle { what: String },

    /// Lua's message follows as the source, as context would add it.
    #[error("{what}")]
    Convert {
        what: &'static str,
        #[source]
        source: mlua::Error,
    },

    #[error("{what}: unknown key '{key}'")]
    UnknownKey { what: String, key: String },

    #[error("keyboard.stop must name at least one key to silence with")]
    NoStopKey,

    #[error("keyboard.quit and keyboard.quit_now must name at least one key between them")]
    NoQuitKey,

    #[error("keyboard.layout plays note {note} on '{key}', which keyboard.{what} also binds")]
    KeyConflict {
        what: &'static str,
        key: char,
        note: u8,
    },

    #[error("keyboard.layout.notes: key '{key}' must be one character")]
    NoteKey { key: String },

    #[error("keyboard.layout.notes['{key}'] is {value}; must be a whole number 0 to 127")]
    NoteRange { key: String, value: f64 },

    #[error("tuning must return Hz for note {note}")]
    TuningCall {
        note: u8,
        #[source]
        source: mlua::Error,
    },

    #[error("tuning returned {} Hz for note {note}; must be positive and finite", hz_shown(*hz))]
    TuningHz { note: u8, hz: f64 },

    #[error("{what}: {problem}")]
    FrequencyDepth { what: String, problem: &'static str },

    #[error("lfo wave must return a number for every phase")]
    LfoWave {
        #[source]
        source: mlua::Error,
    },

    #[error("waveform must return a number for every phase")]
    Waveform {
        #[source]
        source: mlua::Error,
    },

    #[error("osc waveforms[{index}] must return a number for every phase")]
    Wave {
        index: usize,
        #[source]
        source: mlua::Error,
    },

    #[error(
        "osc slopes[{index}] returned a function, not a number: a curve \
         constructor needs its (), as in synth.slope.exponential(2)"
    )]
    SlopeUncalled { index: usize },

    #[error("osc slopes[{index}] must return a number from 0 to 1, got {got}")]
    SlopeType { index: usize, got: &'static str },

    #[error("osc slopes[{index}] returned {value} at t = {t}; must be a number from 0 to 1")]
    SlopeNotFinite { index: usize, value: f64, t: f64 },

    #[error(
        "envelope.{field} returned a function, not a number: a curve \
         constructor needs its (), as in synth.slope.exponential(2)"
    )]
    CurveUncalled { field: &'static str },

    #[error("envelope.{field} must return a number from 0 to 1, got {got}")]
    CurveType {
        field: &'static str,
        got: &'static str,
    },

    #[error("envelope.{field} returned {value} at t = {t}; must be a number from 0 to 1")]
    CurveNotFinite {
        field: &'static str,
        value: f64,
        t: f64,
    },

    #[error(transparent)]
    Instrument(#[from] crate::spec::InstrumentError),

    #[error(transparent)]
    Freqs(#[from] crate::spec::FreqsError),

    #[error("step {step} has a note but no instrument is in effect")]
    NoInstrument { step: usize },

    #[error("step {step} names instrument `{name}`, which is not defined")]
    UndefinedInstrument { step: usize, name: String },

    /// The source is shared so `Error` stays `Clone`.
    #[error("{action} {}", path.display())]
    Io {
        action: &'static str,
        path: std::path::PathBuf,
        #[source]
        source: std::sync::Arc<std::io::Error>,
    },

    #[error("{what} must return a table, got {got}")]
    ReturnNotATable { what: String, got: &'static str },

    #[error("running {name}")]
    Run {
        name: String,
        #[source]
        source: mlua::Error,
    },

    #[error("config.lua: `custom_dir` starts with ~/, but there is no home directory")]
    CustomDirNoHome,

    #[error(
        "config.lua: `custom_dir` is {setting:?}; must be absolute, start with ~/, or be \"\""
    )]
    CustomDirRelative { setting: String },

    #[error(
        "{name}: `version` is {version:?}; must be MAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH-beta.N"
    )]
    ConfigVersion { name: String, version: String },

    /// A rebuilt file that would not load as the user's did; nothing is
    /// written.
    #[error("{name}: rebuilt from the template, it would not load the same")]
    ConfigRebuild { name: String },

    /// Two settings each in bounds, but in the wrong order.
    #[error(
        "{what}: `{low}` is {low_value}, `{high}` is {high_value}; `{low}` must be below `{high}`"
    )]
    ConfigOrder {
        what: String,
        low: &'static str,
        low_value: f64,
        high: &'static str,
        high_value: f64,
    },

    /// The source is shared so `Error` stays `Clone`.
    #[error("reading {name} as JSON")]
    Json {
        name: String,
        #[source]
        source: std::sync::Arc<serde_json::Error>,
    },

    #[error("{name}: must be an object whose `workspace.library` is a list")]
    Luarc { name: String },

    #[error("config.lua tui spectrum: `size` is {size}; must be a power of two")]
    SpectrumSize { size: usize },

    #[error("config.lua tui source: `stream` is {stream:?}; must be one of {expected}")]
    UnknownStream { stream: String, expected: String },

    #[error("{what} is not callable")]
    NotCallable { what: &'static str },

    /// Lua's own message already says what failed, so it is shown as is.
    #[error(transparent)]
    Lua(mlua::Error),
}

impl Error {
    pub(super) fn io(action: &'static str, path: &std::path::Path, source: std::io::Error) -> Self {
        Self::Io {
            action,
            path: path.to_path_buf(),
            source: source.into(),
        }
    }
}

impl From<mlua::Error> for Error {
    /// `FromLua` can only fail with an `mlua::Error`, so a check there
    /// crosses as an external error. Only a bare wrapper is unwrapped:
    /// a callback's traceback is part of its message.
    fn from(error: mlua::Error) -> Self {
        if let mlua::Error::ExternalError(external) = &error {
            if let Some(inner) = external.downcast_ref::<Error>() {
                return inner.clone();
            }
        }
        Error::Lua(trimmed(error))
    }
}

/// `error` with its traceback cut to frames in user Lua: a frame in C or
/// in an embedded module names nothing a patch author can change.
pub(super) fn trimmed(error: mlua::Error) -> mlua::Error {
    match error {
        mlua::Error::RuntimeError(message) => mlua::Error::RuntimeError(trim(&message)),
        mlua::Error::CallbackError { traceback, cause } => mlua::Error::CallbackError {
            traceback: trim(&traceback),
            cause: std::sync::Arc::new(trimmed((*cause).clone())),
        },
        mlua::Error::WithContext { context, cause } => mlua::Error::WithContext {
            context,
            cause: std::sync::Arc::new(trimmed((*cause).clone())),
        },
        other => other,
    }
}

const TRACEBACK: &str = "stack traceback:";

/// `text` with internal frames dropped from its traceback, and the
/// traceback dropped whole when no frame is left.
fn trim(text: &str) -> String {
    let (head, frames) = match text.strip_prefix(TRACEBACK) {
        Some(frames) => ("", frames),
        None => match text.split_once(&format!("\n{TRACEBACK}")) {
            Some(split) => split,
            None => return text.to_string(),
        },
    };
    let kept: Vec<&str> = frames
        .lines()
        .filter(|line| !line.trim().is_empty() && !internal(line.trim_start()))
        .collect();
    if kept.is_empty() {
        return head.to_string();
    }
    let sep = if head.is_empty() { "" } else { "\n" };
    format!("{head}{sep}{TRACEBACK}\n{}", kept.join("\n"))
}

/// Whether a traceback frame is in C (Rust callbacks included) or in an
/// embedded module.
fn internal(frame: &str) -> bool {
    frame.starts_with("[C]")
        || super::MODULES
            .iter()
            .any(|(module, _)| frame.starts_with(&format!("[string \"{module}\"]")))
}

/// `an envelope`, `a keyboard`.
fn article(kind: &str) -> String {
    match kind.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'u') => format!("an {kind}"),
        _ => format!("a {kind}"),
    }
}

/// How to build a value of `kind`, for an error about an untagged table.
fn constructor(kind: &str) -> String {
    match kind {
        // filters have one constructor per type
        "filter" => "synth.filter.lowpass({…}) or another synth.filter constructor".to_string(),
        other => format!("synth.{other}({{…}})"),
    }
}

/// Exponent form only where plain digits would run on.
fn hz_shown(hz: f64) -> String {
    if hz.abs() >= 1e9 {
        format!("{hz:e}")
    } else {
        format!("{hz}")
    }
}
