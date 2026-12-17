use super::*;

#[test]
fn the_root_reexports_every_module() {
    let lua = mlua::Lua::new();
    lua_register(&lua, None, None).unwrap();

    // the constructors' helpers are theirs, not a scene's
    for (name, _) in MODULES
        .iter()
        .filter(|(name, _)| ![module::CONSTRUCT, module::CONNECT].contains(name))
    {
        let Some(short) = name.strip_prefix("synth.") else {
            continue;
        };
        // the same table, not a copy: a module is loaded once per state
        let same: bool = lua
            .load(format!(
                r#"return rawequal(require("synth").{short}, require("{name}"))"#
            ))
            .eval()
            .unwrap();
        assert!(same, "synth.{short} is not re-exported by the root");
    }
}

#[test]
fn structure_records_every_constructed_table_by_path() {
    let scene = load_source(
        &case("structure_records_every_constructed_table_by_path"),
        "song.lua",
        48000,
    )
    .unwrap();
    let found: Vec<(&str, &str, &str)> = scene
        .structure
        .iter()
        .map(|node| (node.path.as_str(), node.kind.as_str(), node.at.as_str()))
        .collect();
    assert_eq!(
        found,
        vec![
            // the root is a tail call, so it is named by its file
            ("", "scene", "song.lua"),
            ("play[1]", "sequence", "song.lua:5"),
            // once, at the first note that plays it; notes are not recorded
            ("play[1].steps[1][1].instrument", "instrument", "song.lua:1"),
            (
                "play[1].steps[1][1].instrument.envelope",
                "envelope",
                "song.lua:3"
            ),
            (
                "play[1].steps[1][1].instrument.oscillator",
                "osc",
                "song.lua:2"
            ),
        ]
    );
}

#[test]
fn the_default_scene_loads_clean() {
    // what `synth tui` plays with no file; nothing else exercises it
    let scene = live(None, 48000, None, warn()).unwrap();
    assert!(scene.clean(), "default.lua raised warnings");
    assert_eq!(scene.structure[0].kind, "scene");
    // plays from any controller plugged in
    use crate::spec::{Device, MidiInput};
    assert_eq!(
        scene.midi,
        vec![MidiInput {
            device: Device::Auto,
            channel: None,
            instruments: vec![0],
        }]
    );
}

/// Calls a constructor module, which is a table with `__call`, as Lua would.
fn construct(lua: &mlua::Lua, module: &str, opts: mlua::Table) -> mlua::Table {
    let require: mlua::Function = lua.globals().get("require").unwrap();
    let table: mlua::Table = require.call(module).unwrap();
    let call: mlua::Function = table.metatable().unwrap().get("__call").unwrap();
    call.call((table, opts)).unwrap()
}

#[test]
fn every_lua_default_passes_rust_validation() {
    // Lua owns the defaults and Rust owns what is valid; this keeps the two
    // from drifting apart
    let lua = mlua::Lua::new();
    lua_register(&lua, None, None).unwrap();
    let empty = || lua.create_table().unwrap();

    let envelope = construct(&lua, "synth.envelope", empty());
    super::schema::ENVELOPE.check(&envelope, None).unwrap();
    let instrument = construct(&lua, "synth.instrument", empty());
    super::schema::INSTRUMENT.check(&instrument, None).unwrap();
    let keyboard = construct(&lua, "synth.input.keyboard", empty());
    super::schema::KEYBOARD.check(&keyboard, None).unwrap();

    // a sequence needs one note to resolve, which takes every note default
    let opts: mlua::Table = lua
        .load(case("every_lua_default_passes_rust_validation"))
        .eval()
        .unwrap();
    let sequence = construct(&lua, "synth.sequence", opts);
    super::schema::SEQUENCE.check(&sequence, None).unwrap();
    let steps: mlua::Table = sequence.get("steps").unwrap();
    for step in steps.sequence_values::<mlua::Table>() {
        for note in step.unwrap().sequence_values::<mlua::Table>() {
            super::schema::NOTE.check(&note.unwrap(), None).unwrap();
        }
    }
}
