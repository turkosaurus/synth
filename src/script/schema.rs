//! Every value Rust reads from Lua, declared once: its fields, their types,
//! and the ranges they may take.
//!
//! Defaults live in the Lua modules; this decides only what is valid. A scene
//! can override any Lua module, so Lua may choose a value but Rust says
//! whether it is allowed.

use super::error::PathSegment;
use super::{field, Error, ErrorKind};

#[derive(Clone, Copy)]
enum Ty {
    Number,
    /// a number with no fractional part
    Integer,
    Function,
    Table,
    Text,
    /// a `synth.osc`, whose stamp the structure walk checks
    Osc,
    /// a `synth.lfo`, whose stamp the structure walk checks
    Lfo,
    /// one of a fixed set of constants on `synth`, which the loader matches
    /// by identity and names when it does not
    Constant,
    Boolean,
}

impl Ty {
    fn name(self) -> &'static str {
        match self {
            Self::Number => "a number",
            Self::Integer => "a whole number",
            Self::Function => "a function",
            Self::Table => "a table",
            Self::Text => "a string",
            Self::Osc => "a synth.osc({…})",
            Self::Lfo => "a synth.lfo({…})",
            Self::Constant => "a constant on synth",
            Self::Boolean => "true or false",
        }
    }
}

/// The values a number may take. Bounds are inclusive unless named `Above` or `Below`.
#[derive(Clone, Copy)]
enum Bound {
    Any,
    AtLeast(f64),
    Above(f64),
    Below(f64),
    Between(f64, f64),
}

impl Bound {
    fn holds(self, value: f64) -> bool {
        value.is_finite()
            && match self {
                Self::Any => true,
                Self::AtLeast(low) => value >= low,
                Self::Above(low) => value > low,
                Self::Below(high) => value < high,
                Self::Between(low, high) => (low..=high).contains(&value),
            }
    }

    fn describe(self) -> String {
        match self {
            Self::Any => "finite".to_string(),
            Self::AtLeast(low) => format!("at least {low}"),
            Self::Above(low) => format!("above {low}"),
            Self::Below(high) => format!("below {high}"),
            Self::Between(low, high) => format!("{low} to {high}"),
        }
    }
}

pub(super) struct Field {
    name: &'static str,
    ty: Ty,
    bound: Bound,
    required: bool,
}

const fn field(name: &'static str, ty: Ty, bound: Bound) -> Field {
    Field {
        name,
        ty,
        bound,
        required: true,
    }
}

const fn optional(name: &'static str, ty: Ty, bound: Bound) -> Field {
    Field {
        name,
        ty,
        bound,
        required: false,
    }
}

pub(super) struct Schema {
    what: &'static str,
    fields: &'static [Field],
}

pub(super) const ENVELOPE: Schema = Schema {
    what: "envelope",
    fields: &[
        field(field::ATTACK, Ty::Number, Bound::AtLeast(0.0)),
        field(field::ATTACK_CURVE, Ty::Function, Bound::Any),
        field(field::DECAY, Ty::Number, Bound::AtLeast(0.0)),
        field(field::DECAY_CURVE, Ty::Function, Bound::Any),
        field(field::SUSTAIN, Ty::Number, Bound::Between(0.0, 1.0)),
        field(field::RELEASE, Ty::Number, Bound::AtLeast(0.0)),
        field(field::RELEASE_CURVE, Ty::Function, Bound::Any),
    ],
};

pub(super) const INSTRUMENT: Schema = Schema {
    what: "instrument",
    fields: &[
        // a label for reports only
        optional(field::NAME, Ty::Text, Bound::Any),
        field(field::OSCILLATOR, Ty::Osc, Bound::Any),
        field(field::ENVELOPE, Ty::Table, Bound::Any),
        // a pool of zero voices could never sound
        field(field::VOICE_COUNT, Ty::Integer, Bound::AtLeast(1.0)),
    ],
};

pub(super) const CONFIG: Schema = Schema {
    what: "settings.lua",
    // every field optional: the built-in file supplies what a user's leaves out
    fields: &[
        // a release, parsed once read
        optional(field::VERSION, Ty::Text, Bound::Any),
        optional(field::BUFFER, Ty::Table, Bound::Any),
        // fewer slots than a chord's worth of events would drop keys
        optional(field::QUEUE, Ty::Integer, Bound::AtLeast(16.0)),
        // 0 would warn on every scene that plays a note
        optional(field::INSTRUMENTS_WARN, Ty::Integer, Bound::AtLeast(1.0)),
        // "" falls through to the next editor in line
        optional(field::EDITOR, Ty::Text, Bound::Any),
        // faster costs a folder listing each time; slower leaves completion stale
        optional(field::INDEX_POLL, Ty::Number, Bound::Between(50.0, 60000.0)),
        optional(field::INPUT, Ty::Table, Bound::Any),
        optional(field::WATCHDOG, Ty::Table, Bound::Any),
        optional(field::TUI, Ty::Table, Bound::Any),
        optional(field::LOG, Ty::Table, Bound::Any),
    ],
};

pub(super) const CONFIG_INPUT: Schema = Schema {
    what: "settings.lua input",
    fields: &[optional(field::AUDIO, Ty::Table, Bound::Any)],
};

pub(super) const CONFIG_INPUT_AUDIO: Schema = Schema {
    what: "settings.lua input.audio",
    fields: &[
        // 0 is every channel; the device's channel count is checked when
        // it opens
        optional(field::CHANNEL, Ty::Integer, Bound::Between(0.0, 64.0)),
    ],
};

pub(super) const CONFIG_BUFFER: Schema = Schema {
    what: "settings.lua buffer",
    fields: &[
        // 0 leaves it to the platform; the device decides the upper limit,
        // checked when it opens
        optional(field::SIZE, Ty::Integer, Bound::AtLeast(0.0)),
        optional(field::FIXED, Ty::Boolean, Bound::Any),
        optional(field::MAX, Ty::Integer, Bound::Between(16.0, 16_384.0)),
        // called once per size at load, each result checked then
        optional(field::FALLBACK, Ty::Function, Bound::Any),
    ],
};

pub(super) const CONFIG_WATCHDOG: Schema = Schema {
    what: "settings.lua watchdog",
    fields: &[
        // ms; shorter would reopen a stream that is only late
        optional(
            field::THRESHOLD_MS,
            Ty::Number,
            Bound::Between(50.0, 60_000.0),
        ),
        optional(
            field::THRESHOLD_BUFFERS,
            Ty::Integer,
            Bound::Between(1.0, 1024.0),
        ),
        optional(field::STRICT, Ty::Boolean, Bound::Any),
        // ms; shorter would hammer a device that is failing
        optional(field::RETRY_MS, Ty::Number, Bound::Between(10.0, 600_000.0)),
    ],
};

pub(super) const CONFIG_LOG: Schema = Schema {
    what: "settings.lua log",
    fields: &[
        optional(field::LEVEL, Ty::Constant, Bound::Any),
        // a year
        optional(field::AGE, Ty::Integer, Bound::Between(0.0, 8_760.0)),
        // KiB; 1 GiB
        optional(field::SIZE, Ty::Integer, Bound::Between(0.0, 1_048_576.0)),
        optional(field::STRICT, Ty::Boolean, Bound::Any),
    ],
};

pub(super) const CONFIG_TUI: Schema = Schema {
    what: "settings.lua tui",
    fields: &[
        // ms; 0 would spin, and a second between key reads is unusable
        optional(field::POLL, Ty::Number, Bound::Between(1.0, 1000.0)),
        optional(field::METER_HOLD, Ty::Number, Bound::AtLeast(0.0)),
        // the fall rate divides by it
        optional(field::METER_FALL, Ty::Number, Bound::Above(0.0)),
        // the meter's scale divides by it, and 0 dB is full scale
        optional(field::METER_FLOOR, Ty::Number, Bound::Below(0.0)),
        optional(field::METER_LATENCY, Ty::Table, Bound::Any),
        optional(field::METER_FPS, Ty::Table, Bound::Any),
        // one ring per producing thread, allocated when the stream opens;
        // a full ring loses the record, never the count
        optional(field::FAULTS, Ty::Integer, Bound::Between(1.0, 65536.0)),
        optional(field::SOURCE, Ty::Table, Bound::Any),
        optional(field::SCOPE, Ty::Table, Bound::Any),
        optional(field::SPECTRUM, Ty::Table, Bound::Any),
        optional(field::LOG, Ty::Table, Bound::Any),
    ],
};

pub(super) const CONFIG_TUI_LOG: Schema = Schema {
    what: "settings.lua tui log",
    fields: &[
        // the stats pane grows by this many rows, plus its header
        optional(field::ROWS, Ty::Integer, Bound::Between(1.0, 64.0)),
        // allocated when the TUI starts and drained every redraw; a full
        // queue loses the event, never the count
        optional(field::QUEUE, Ty::Integer, Bound::Between(1.0, 65536.0)),
        // kept to scroll back through, allocated as it fills
        optional(field::HISTORY, Ty::Integer, Bound::Between(1.0, 65536.0)),
    ],
};

pub(super) const CONFIG_SOURCE: Schema = Schema {
    what: "settings.lua tui source",
    fields: &[
        // a name, checked against the streams once read
        optional(field::STREAM, Ty::Constant, Bound::Any),
        // 0 is the mix; the device's channel count is checked when it opens
        optional(field::CHANNEL, Ty::Integer, Bound::Between(0.0, 64.0)),
        // ms; one ring per stream, allocated when the session opens and
        // drained every redraw, so it needs only outlast a slow frame
        optional(field::TEE, Ty::Number, Bound::Between(1.0, 10_000.0)),
    ],
};

pub(super) const CONFIG_SCOPE: Schema = Schema {
    what: "settings.lua tui scope",
    fields: &[
        // ms; allocated once, and searched for a trigger every redraw
        optional(field::HISTORY, Ty::Number, Bound::Between(1.0, 10_000.0)),
        // a window shorter than a quarter cycle shows no shape
        optional(field::CYCLES, Ty::Number, Bound::Between(0.25, 64.0)),
    ],
};

pub(super) const CONFIG_SPECTRUM: Schema = Schema {
    what: "settings.lua tui spectrum",
    fields: &[
        // transformed every redraw on the UI thread; that it is a power of
        // two is checked once read
        optional(field::SIZE, Ty::Integer, Bound::Between(256.0, 32_768.0)),
        // the spectrum's scale divides by it, and 0 dB is full scale
        optional(field::FLOOR, Ty::Number, Bound::Below(0.0)),
        // both panes keep at least a row
        optional(field::HEIGHT, Ty::Number, Bound::Between(1.0, 99.0)),
    ],
};

pub(super) const CONFIG_LATENCY: Schema = Schema {
    what: "settings.lua tui meter_latency",
    fields: &[
        optional(field::WINDOW, Ty::Number, Bound::Above(0.0)),
        // one ring, allocated when the session opens; the view drains it
        // every frame, so far fewer than the maximum are ever waiting
        optional(field::RECORDS, Ty::Integer, Bound::Between(1.0, 65536.0)),
        // the log scale divides by both ends; their order is checked once
        // both are known
        optional(field::FLOOR, Ty::Number, Bound::Above(0.0)),
        optional(field::CEIL, Ty::Number, Bound::Above(0.0)),
        optional(field::INPUT, Ty::Table, Bound::Any),
        optional(field::MIDI, Ty::Table, Bound::Any),
        optional(field::RENDER, Ty::Table, Bound::Any),
        optional(field::OUTPUT, Ty::Table, Bound::Any),
        optional(field::TOTAL, Ty::Table, Bound::Any),
    ],
};

/// A stage's budget in ms, or the view's frame rate thresholds. Their
/// order is checked once both are known, since it differs between them.
pub(super) const CONFIG_BUDGET: Schema = Schema {
    what: "settings.lua budget",
    fields: &[
        optional(field::WARN, Ty::Number, Bound::AtLeast(0.0)),
        optional(field::DANGER, Ty::Number, Bound::AtLeast(0.0)),
    ],
};

pub(super) const KEYBOARD: Schema = Schema {
    what: "keyboard",
    fields: &[
        // its name and notes are checked by keymap
        field(field::LAYOUT, Ty::Table, Bound::Any),
        field(field::STOP, Ty::Table, Bound::Any),
        // optional, so a keyboard table written before it still loads
        optional(field::SCOPE, Ty::Table, Bound::Any),
        optional(field::SCROLL_UP, Ty::Table, Bound::Any),
        optional(field::SCROLL_DOWN, Ty::Table, Bound::Any),
        optional(field::PAGE_UP, Ty::Table, Bound::Any),
        optional(field::PAGE_DOWN, Ty::Table, Bound::Any),
        optional(field::SCROLL_TOP, Ty::Table, Bound::Any),
        optional(field::SCROLL_END, Ty::Table, Bound::Any),
        optional(field::PICK, Ty::Table, Bound::Any),
        // at least one of them is checked by keymap
        field(field::QUIT, Ty::Table, Bound::Any),
        field(field::QUIT_NOW, Ty::Table, Bound::Any),
        // a zero gate would end each note on the poll after it starts
        field(field::GATE, Ty::Number, Bound::Above(0.0)),
        // zero turns autorepeat detection off
        field(field::AUTOREPEAT_THRESHOLD, Ty::Number, Bound::AtLeast(0.0)),
        // zero turns the double tap off; past a second it is two taps
        field(
            field::DOUBLETAP_THRESHOLD,
            Ty::Number,
            Bound::Between(0.0, 1000.0),
        ),
        // 0 is MIDI's note-off spelled as a note-on; above 127 is not MIDI
        field(field::VELOCITY, Ty::Integer, Bound::Between(1.0, 127.0)),
        // past 10 octaves every shift leaves MIDI's note range
        field(field::OCTAVE, Ty::Integer, Bound::Between(-10.0, 10.0)),
        field(field::OCTAVE_LOW, Ty::Integer, Bound::Between(0.0, 10.0)),
        field(field::OCTAVE_HIGH, Ty::Integer, Bound::Between(0.0, 10.0)),
    ],
};

pub(super) const MIDI: Schema = Schema {
    what: "midi",
    fields: &[
        // its kind is checked by the structure walk
        field(field::DEVICE, Ty::Table, Bound::Any),
        // MIDI's own 16, as its players number them
        optional(field::CHANNEL, Ty::Integer, Bound::Between(1.0, 16.0)),
    ],
};

/// A `synth.input.midi.device({ name })`; `device.auto` is known by
/// identity and never checked here.
pub(super) const DEVICE: Schema = Schema {
    what: "device",
    fields: &[field(field::NAME, Ty::Text, Bound::Any)],
};

/// The table `synth.sequence` builds, not the one a scene passes it: the
/// Lua constructor checks its own input's field names.
pub(super) const SEQUENCE: Schema = Schema {
    what: "sequence",
    fields: &[
        field(field::DIVISION, Ty::Number, Bound::Above(0.0)),
        field(field::STEPS, Ty::Table, Bound::Any),
        field(field::CHAIN, Ty::Integer, Bound::AtLeast(0.0)),
        field(field::LOOP, Ty::Integer, Bound::AtLeast(1.0)),
    ],
};

/// What a file returns. Each field's kind is checked by the structure walk.
pub(super) const SCENE: Schema = Schema {
    what: "scene",
    fields: &[
        field(field::BPM, Ty::Number, Bound::Above(0.0)),
        optional(field::PLAY, Ty::Table, Bound::Any),
        optional(field::INPUT, Ty::Table, Bound::Any),
        optional(field::TUNING, Ty::Function, Bound::Any),
        optional(field::FILTER, Ty::Table, Bound::Any),
    ],
};

/// A `synth.lfo` on `position`, as its constructor and `synth.osc` fill
/// it. `depth` is in position's units, so 0 to 1.
pub(super) const LFO: Schema = Schema {
    what: "lfo",
    fields: &[
        field(field::WAVE, Ty::Function, Bound::Any),
        field(field::RATE, Ty::Number, Bound::AtLeast(0.0)),
        field(field::DEPTH, Ty::Number, Bound::Between(0.0, 1.0)),
    ],
};

/// A `synth.lfo` on a frequency such as cutoff. Exactly one depth is
/// given, which the reader checks; past the cutoff's range it clamps.
pub(super) const LFO_FREQUENCY: Schema = Schema {
    what: "lfo",
    fields: &[
        field(field::WAVE, Ty::Function, Bound::Any),
        field(field::RATE, Ty::Number, Bound::AtLeast(0.0)),
        optional(field::DEPTH_HZ, Ty::Number, Bound::AtLeast(0.0)),
        optional(field::DEPTH_OCTAVES, Ty::Number, Bound::AtLeast(0.0)),
    ],
};

/// A `synth.osc`, as its constructor fills it.
pub(super) const OSC: Schema = Schema {
    what: "osc",
    fields: &[
        field(field::WAVEFORMS, Ty::Table, Bound::Any),
        field(field::SLOPES, Ty::Table, Bound::Any),
        field(field::POSITION, Ty::Number, Bound::Between(0.0, 1.0)),
        optional(field::POSITION_MOD, Ty::Lfo, Bound::Any),
    ],
};

/// One note, as `instrument:note` builds it. Its instrument's kind is
/// checked by the structure walk.
pub(super) const NOTE: Schema = Schema {
    what: "note",
    fields: &[
        field(field::INSTRUMENT, Ty::Table, Bound::Any),
        field(field::NOTE, Ty::Integer, Bound::Between(0.0, 127.0)),
        field(field::DURATION, Ty::Number, Bound::Above(0.0)),
        field(field::VELOCITY, Ty::Integer, Bound::Between(1.0, 127.0)),
    ],
};

impl Schema {
    /// Fails on an unknown field, a missing one, a wrong type, or a number
    /// out of range, naming where the value was made when a constructor
    /// stamped it. `name` replaces the schema's own name, as `step 3`.
    pub(super) fn check(&self, table: &mlua::Table, name: Option<&str>) -> Result<(), Error> {
        let at = super::structure::made_at(table)?;
        let failed = |kind: ErrorKind, field: Option<&str>| {
            let made = at.as_deref().filter(|_| name.is_none());
            let error = Error::named(kind, name.unwrap_or(self.what), made);
            match field {
                Some(field) => error.under(PathSegment::Field(field.to_string())),
                None => error,
            }
        };

        for pair in table.pairs::<mlua::Value, mlua::Value>() {
            let (key, _) = pair?;
            // non-string keys are array entries, which these tables never use
            let Some(key) = key.as_string().and_then(|s| s.to_str().ok()) else {
                continue;
            };
            if !self.fields.iter().any(|field| field.name == &*key) {
                return Err(failed(
                    ErrorKind::UnknownField {
                        field: key.to_string(),
                        expected: self.fields.iter().map(|field| field.name).collect(),
                    },
                    None,
                ));
            }
        }

        for field in self.fields {
            let value: mlua::Value = table.raw_get(field.name)?;
            if value.is_nil() {
                if field.required {
                    return Err(failed(ErrorKind::MissingField, Some(field.name)));
                }
                continue;
            }
            let number = match (&value, field.ty) {
                (mlua::Value::Integer(n), Ty::Number | Ty::Integer) => Some(*n as f64),
                (mlua::Value::Number(n), Ty::Number) => Some(*n),
                (mlua::Value::Number(n), Ty::Integer) if n.fract() == 0.0 => Some(*n),
                (mlua::Value::Function(_), Ty::Function)
                | (mlua::Value::Table(_), Ty::Table)
                | (mlua::Value::String(_), Ty::Text)
                | (mlua::Value::Boolean(_), Ty::Boolean)
                | (mlua::Value::Table(_), Ty::Osc | Ty::Lfo)
                | (_, Ty::Constant) => None,
                (_, ty) => {
                    return Err(failed(
                        ErrorKind::WrongType {
                            expected: ty.name(),
                            got: shown(&value),
                        },
                        Some(field.name),
                    ))
                }
            };
            if let Some(number) = number {
                if !field.bound.holds(number) {
                    return Err(failed(
                        ErrorKind::OutOfRange {
                            value: number,
                            bound: field.bound.describe(),
                        },
                        Some(field.name),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// A value as an error message shows it: numbers as written, others by type.
pub(super) fn shown(value: &mlua::Value) -> String {
    match value {
        mlua::Value::Integer(n) => n.to_string(),
        mlua::Value::Number(n) => n.to_string(),
        other => format!("a {}", other.type_name()),
    }
}
