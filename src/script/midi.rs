use super::{field, Error};
use crate::spec::{Midi, Port, CHANNELS};

/// The `port` that opens the first controller port.
const AUTO: &str = "auto";

/// A patch's `input.midi` table, as `synth.input.midi` built it.
pub(super) fn midi(lua: &mlua::Lua, table: &mlua::Table) -> Result<Midi, Error> {
    super::schema::MIDI.check(table, None)?;
    let port = match table.get::<String>(field::PORT)? {
        name if name == AUTO => Port::Auto,
        name => Port::Named(name),
    };
    let map: mlua::Table = table.get(field::CHANNELS)?;
    let mut channels = [None; CHANNELS];
    for pair in map.pairs::<mlua::Value, mlua::Value>() {
        let (key, value) = pair?;
        let channel = whole(&key)
            .filter(|n| (1..=CHANNELS as i64).contains(n))
            .ok_or_else(|| Error::MidiChannel {
                key: shown(lua, &key),
            })?;
        let instrument =
            whole(&value)
                .filter(|&n| n >= 1)
                .ok_or_else(|| Error::MidiInstrument {
                    channel: channel as usize,
                    value: shown(lua, &value),
                })?;
        channels[channel as usize - 1] = usize::try_from(instrument - 1).ok();
    }
    Ok(Midi { port, channels })
}

/// `value` as a whole number, if it is one.
fn whole(value: &mlua::Value) -> Option<i64> {
    match *value {
        mlua::Value::Integer(n) => Some(n),
        mlua::Value::Number(n) if n.fract() == 0.0 && n.is_finite() => Some(n as i64),
        _ => None,
    }
}

/// `value` as Lua's `tostring` writes it.
fn shown(lua: &mlua::Lua, value: &mlua::Value) -> String {
    lua.coerce_string(value.clone())
        .ok()
        .flatten()
        .and_then(|text| text.to_str().ok().map(|text| text.to_string()))
        .unwrap_or_else(|| value.type_name().to_string())
}
