use std::collections::HashMap;

use super::{Error, ErrorKind, PathSegment};
use crate::spec::{Diagnostic, DiagnosticKind, Key, Keymap};

/// The raw keyboard layout as written in Lua. Field names live here, in
/// the same snake_case the Lua side uses.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyboardConfig {
    layout: Layout,
    stop: Vec<String>,
    #[serde(default)]
    scope: Vec<String>,
    #[serde(default)]
    scroll_up: Vec<String>,
    #[serde(default)]
    scroll_down: Vec<String>,
    #[serde(default)]
    page_up: Vec<String>,
    #[serde(default)]
    page_down: Vec<String>,
    #[serde(default)]
    scroll_top: Vec<String>,
    #[serde(default)]
    scroll_end: Vec<String>,
    #[serde(default)]
    pick: Vec<String>,
    quit: Vec<String>,
    quit_now: Vec<String>,
    // ms, implied rather than spelled in the Lua name
    #[serde(rename = "gate")]
    gate_ms: f64,
    #[serde(rename = "autorepeat_threshold")]
    autorepeat_ms: f64,
    #[serde(rename = "doubletap_threshold")]
    doubletap_ms: f64,
    velocity: u8,
    octave: i32,
    octave_low: i32,
    octave_high: i32,
}

/// Which character plays which note, and which keys a layout keeps for
/// control, since a key one layout spends on a note another spends on an
/// octave.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    /// Absent when a scene writes its own `notes` without naming them.
    #[serde(default)]
    name: Option<String>,
    /// Character to MIDI note. A float survives here so the range check
    /// below can name it, rather than serde rejecting it unnamed.
    notes: HashMap<String, f64>,
    octave_up: Vec<String>,
    octave_down: Vec<String>,
    help: Vec<String>,
}

/// The keymap `table` describes. A key bound to two controls stays with
/// one of them, and `warnings` gets which.
pub(super) fn keymap(
    lua: &mlua::Lua,
    table: &mlua::Table,
    warnings: &mut Vec<Diagnostic>,
) -> Result<Keymap, Error> {
    super::schema::KEYBOARD.check(table, None)?;
    let config: KeyboardConfig =
        mlua::LuaSerdeExt::from_value(lua, mlua::Value::Table(table.clone())).map_err(
            |source| ErrorKind::Convert {
                what: "keyboard layout",
                source,
            },
        )?;

    let notes = notes(config.layout.notes)?;

    // a binding is a character or a key name; an unrecognised name is an
    // error rather than a silently dead key
    let bindings = |list: Vec<String>, what: &str| -> Result<Vec<_>, Error> {
        list.into_iter()
            .map(|name| {
                binding(&name).ok_or_else(|| {
                    let error = Error::from(ErrorKind::UnknownKey { key: name });
                    std::iter::once("keyboard")
                        .chain(what.split('.'))
                        .rev()
                        .fold(error, |error, field| {
                            error.within(PathSegment::Field(field.to_string()))
                        })
                })
            })
            .collect()
    };

    let mut controls = [
        ("stop", bindings(config.stop, "stop")?),
        ("scope", bindings(config.scope, "scope")?),
        ("scroll_up", bindings(config.scroll_up, "scroll_up")?),
        ("scroll_down", bindings(config.scroll_down, "scroll_down")?),
        ("page_up", bindings(config.page_up, "page_up")?),
        ("page_down", bindings(config.page_down, "page_down")?),
        ("scroll_top", bindings(config.scroll_top, "scroll_top")?),
        ("scroll_end", bindings(config.scroll_end, "scroll_end")?),
        ("pick", bindings(config.pick, "pick")?),
        ("quit", bindings(config.quit, "quit")?),
        ("quit_now", bindings(config.quit_now, "quit_now")?),
        (
            "octave_up",
            bindings(config.layout.octave_up, "layout.octave_up")?,
        ),
        (
            "octave_down",
            bindings(config.layout.octave_down, "layout.octave_down")?,
        ),
        ("help", bindings(config.layout.help, "layout.help")?),
    ];
    let set = super::structure::set(table)?;
    for warning in once_each(&mut controls, |what| set.contains(what))? {
        let mut warning = Diagnostic::new(warning);
        warning.at = super::structure::made_at(table)?;
        warnings.push(warning);
    }
    let [(_, stop), (_, scope), (_, scroll_up), (_, scroll_down), (_, page_up), (_, page_down), (_, scroll_top), (_, scroll_end), (_, pick), (_, quit), (_, quit_now), (_, octave_up), (_, octave_down), (_, help)] =
        controls;

    // a live instrument with no way to silence a stuck note is a trap, and
    // quitting is the only other recovery
    if stop.is_empty() {
        return Err(ErrorKind::NoStopKey.into());
    }
    // signals aside, a key is the only way out of the TUI
    if quit.is_empty() && quit_now.is_empty() {
        return Err(ErrorKind::NoQuitKey.into());
    }
    // the others may be empty; a layout without help leaves it unreachable

    // a control is checked before a note, so a key bound to both never
    // plays its note
    for (what, keys) in [
        ("layout.octave_up", &octave_up),
        ("layout.octave_down", &octave_down),
        ("stop", &stop),
        ("scope", &scope),
        ("scroll_up", &scroll_up),
        ("scroll_down", &scroll_down),
        ("page_up", &page_up),
        ("page_down", &page_down),
        ("scroll_top", &scroll_top),
        ("scroll_end", &scroll_end),
        ("pick", &pick),
        ("layout.help", &help),
        ("quit", &quit),
        ("quit_now", &quit_now),
    ] {
        for key in keys {
            if let Key::Char(ch) = key {
                if let Some(&note) = notes.get(ch) {
                    return Err(ErrorKind::KeyConflict {
                        what,
                        key: *ch,
                        note,
                    }
                    .into());
                }
            }
        }
    }

    // gate, both thresholds, velocity, and octave ranges: schema::KEYBOARD

    Ok(Keymap {
        notes,
        name: config.layout.name,
        octave_up,
        octave_down,
        stop,
        scope,
        scroll_up,
        scroll_down,
        page_up,
        page_down,
        scroll_top,
        scroll_end,
        pick,
        help,
        quit,
        quit_now,
        gate: std::time::Duration::from_secs_f64(config.gate_ms / 1000.0),
        autorepeat: std::time::Duration::from_secs_f64(config.autorepeat_ms / 1000.0),
        doubletap: std::time::Duration::from_secs_f64(config.doubletap_ms / 1000.0),
        velocity: config.velocity,
        octave: config.octave,
        octave_low: config.octave_low,
        octave_high: config.octave_high,
        // filled from the keyboard's connections once instruments are baked
        instruments: Vec::new(),
    })
}

/// Leaves each key with one of `controls`, named as the keyboard options
/// name them: a binding the scene `set` takes its key from a default one,
/// and a warning says so. Two the scene set, or two defaults, on one key
/// is an error.
fn once_each<const N: usize>(
    controls: &mut [(&'static str, Vec<Key>); N],
    set: impl Fn(&str) -> bool,
) -> Result<Vec<DiagnosticKind>, Error> {
    let mut warnings = Vec::new();
    for first in 0..N {
        for second in first + 1..N {
            let shared: Vec<Key> = controls[first]
                .1
                .iter()
                .filter(|key| controls[second].1.contains(key))
                .copied()
                .collect();
            for key in shared {
                let (written, default) = match (set(controls[first].0), set(controls[second].0)) {
                    (true, false) => (first, second),
                    (false, true) => (second, first),
                    _ => {
                        return Err(ErrorKind::KeyBoundTwice {
                            key: key.name(),
                            first: controls[first].0,
                            second: controls[second].0,
                        }
                        .into())
                    }
                };
                let loses = &mut controls[default].1;
                loses.retain(|bound| *bound != key);
                let left = loses.iter().map(|key| key.name()).collect();
                warnings.push(DiagnosticKind::KeyTaken {
                    key: key.name(),
                    written: controls[written].0,
                    default: controls[default].0,
                    left,
                });
            }
        }
    }
    Ok(warnings)
}

/// Checks each entry of `notes`: one character to one MIDI note. A
/// key event carries a single character, so a longer string could never
/// be pressed.
fn notes(raw: HashMap<String, f64>) -> Result<HashMap<char, u8>, Error> {
    let mut notes = HashMap::with_capacity(raw.len());
    for (key, note) in raw {
        let mut chars = key.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            return Err(ErrorKind::NoteKey { key }.into());
        };
        if !(note.fract() == 0.0 && (0.0..=127.0).contains(&note)) {
            return Err(ErrorKind::NoteRange { key, value: note }.into());
        }
        notes.insert(ch, note as u8);
    }
    Ok(notes)
}

/// Parses a binding from the keymap. A single character is that key; anything
/// longer is a name, because keys like backspace have no character to write.
fn binding(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    if let (Some(ch), None) = (chars.next(), chars.next()) {
        return Some(Key::Char(ch));
    }
    let lower = name.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("ctrl-") {
        let mut chars = rest.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            return Some(Key::Ctrl(ch));
        }
        return None;
    }
    Some(match lower.as_str() {
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "enter" | "return" => Key::Enter,
        "tab" => Key::Tab,
        "space" => Key::Char(' '),
        "esc" | "escape" => Key::Esc,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        _ => return None,
    })
}
