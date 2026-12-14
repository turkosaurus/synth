//! Lua in, `spec` out, and the only place `mlua` appears. Loads a scene,
//! checks it, and bakes it into [`crate::spec`] data; Lua is dropped once
//! the scene is returned.

use tracing::instrument;

mod bake;
pub mod builtins;
mod chunks;
mod config;
mod custom;
pub mod devices;
mod error;
mod feed;
mod filter;
mod keymap;
mod log;
mod midi;
mod sandbox;
pub mod scenes;
mod schema;
pub mod starters;
mod structure;

use crate::spec::{Diagnostic, DiagnosticKind, Freqs, Scene};
#[cfg(test)]
pub(crate) use config::defaults as config_defaults;
pub use config::{
    config, config_path, folders, install_custom_definitions, install_definitions, library_line,
    log_path, luarc, outdated as config_outdated, rebuild as config_rebuild, socket_path,
    template as config_template, Luarc,
};
pub use error::{path_text, At, Error, ErrorKind, Frame, PathSegment};
use feed::Played;
use keymap::keymap;

#[cfg(test)]
pub(crate) mod tests;

const LUA_SLOPE: &str = include_str!("../lua/slope.lua");
const LUA_WAVE: &str = include_str!("../lua/wave.lua");
const LUA_ENVELOPE: &str = include_str!("../lua/envelope.lua");
const LUA_TUNING: &str = include_str!("../lua/tuning.lua");
const LUA_INSTRUMENT: &str = include_str!("../lua/instrument.lua");
const LUA_SEQUENCE: &str = include_str!("../lua/sequence.lua");
const LUA_INPUT: &str = include_str!("../lua/input.lua");
const LUA_KEYBOARD: &str = include_str!("../lua/input/keyboard.lua");
const LUA_MIDI: &str = include_str!("../lua/input/midi.lua");
const LUA_CONNECT: &str = include_str!("../lua/input/connect.lua");
const LUA_INPUT_AUDIO: &str = include_str!("../lua/input/audio.lua");
const LUA_OUTPUT: &str = include_str!("../lua/output.lua");
const LUA_OUTPUT_AUDIO: &str = include_str!("../lua/output/audio.lua");
const LUA_FILTER: &str = include_str!("../lua/filter.lua");
const LUA_OSC: &str = include_str!("../lua/osc.lua");
const LUA_SCENE: &str = include_str!("../lua/scene.lua");
const LUA_LFO: &str = include_str!("../lua/lfo.lua");
const LUA_ROOT: &str = include_str!("../lua/synth.lua");
const LUA_CONSTRUCT: &str = include_str!("../lua/construct.lua");
const LUA_LOADING: &str = include_str!("../lua/loading.lua");

/// Every embedded module, by the name `require` finds it under.
const MODULES: [(&str, &str); 19] = [
    (module::CONSTRUCT, LUA_CONSTRUCT),
    (module::SLOPE, LUA_SLOPE),
    (module::WAVE, LUA_WAVE),
    (module::ENVELOPE, LUA_ENVELOPE),
    (module::TUNING, LUA_TUNING),
    (module::INSTRUMENT, LUA_INSTRUMENT),
    (module::SEQUENCE, LUA_SEQUENCE),
    (module::INPUT, LUA_INPUT),
    (module::CONNECT, LUA_CONNECT),
    (module::KEYBOARD, LUA_KEYBOARD),
    (module::MIDI, LUA_MIDI),
    (module::INPUT_AUDIO, LUA_INPUT_AUDIO),
    (module::OUTPUT, LUA_OUTPUT),
    (module::OUTPUT_AUDIO, LUA_OUTPUT_AUDIO),
    (module::FILTER, LUA_FILTER),
    (module::OSC, LUA_OSC),
    (module::SCENE, LUA_SCENE),
    (module::LFO, LUA_LFO),
    (module::ROOT, LUA_ROOT),
];

/// Installs the one module searcher `require` uses, in place of Lua's own,
/// so nothing resolves from the shell's cwd, the system's Lua folders, or a
/// native library.
///
/// Every name, `synth.*` included, is looked for in `dir`; a built-in
/// name then in `custom`'s edited copies, then among the embedded modules.
/// On disk `a.b` is `a/b.lua` or `a/b/init.lua`. `custom`'s own files are
/// `synth.custom`.
fn lua_register(
    lua: &mlua::Lua,
    dir: Option<std::path::PathBuf>,
    custom: Option<std::path::PathBuf>,
) -> Result<(), Error> {
    lua.set_app_data(chunks::Chunks::new(dir.clone(), custom.clone()));
    let package: mlua::Table = lua.globals().get(field::PACKAGE)?;
    let custom_dir = custom.clone();

    let searcher = lua.create_function(move |lua, name: String| -> mlua::Result<mlua::Value> {
        let Some(relative) = module_path(&name) else {
            return Ok(mlua::Value::String(lua.create_string(format!(
                "\n\t'{name}' is not a module name: use letters, digits, `_` and `-`, \
                 separated by dots"
            ))?));
        };
        let embedded = MODULES.iter().find(|(module, _)| *module == name);
        let mut tried = String::new();
        let mut found = match &dir {
            Some(dir) => find(dir, &relative, &mut tried)?,
            None => None,
        };
        // the custom folder's own files are `synth.custom` values, so it
        // is searched only for edited copies of the built-ins; a copy
        // still matching its built-in is skipped, so an updated built-in
        // is not hidden by a stale copy
        if let (None, Some(custom), Some(_)) = (&found, &custom, embedded) {
            found = builtins::edited(custom, &name);
        }
        if let Some((path, source)) = found {
            return Ok(mlua::Value::Function(wrapped(lua, &path, source)?));
        }
        Ok(match embedded {
            Some((module, src)) => {
                mlua::Value::Function(lua.load(*src).set_name(*module).into_function()?)
            }
            None => mlua::Value::String(lua.create_string(tried)?),
        })
    })?;
    lua.set_named_registry_value(LOADING, lua.create_table()?)?;
    // LuaJIT is Lua 5.1, where the searchers are `package.loaders`
    package.set(field::LOADERS, lua.create_sequence_from([searcher])?)?;
    // unused once the searchers are replaced; cleared so nothing reads them
    package.set(field::PATH, "")?;
    package.set(field::CPATH, "")?;

    // `synth.site` is a Rust function, not Lua: it names the line that
    // called a constructor by reading the call stack directly, so no scene
    // ever needs Lua's debug library, which mlua leaves out anyway
    let loaded: mlua::Table = package.get(field::LOADED)?;
    loaded.set(module::SITE, lua.create_function(|lua, ()| Ok(site(lua)))?)?;
    loaded.set(module::CUSTOM, custom::table(lua, custom_dir)?)?;
    loaded.set(module::LOG, log::table(lua)?)?;
    Ok(())
}

/// The file at `path`, holding `source`, as a function that runs it in the
/// sandbox with its path on the loading stack.
fn wrapped(
    lua: &mlua::Lua,
    path: &std::path::Path,
    source: String,
) -> mlua::Result<mlua::Function> {
    let chunk = sandbox::chunk(lua, source, &format!("@{}", chunks::id(lua, path)))?;
    let loading: mlua::Table = lua.named_registry_value(LOADING)?;
    lua.load(LUA_LOADING).set_name(LOADING).call((
        loading,
        chunk.into_function()?,
        path.display().to_string(),
    ))
}

/// Where a value was made when no Lua line called its constructor.
const BUILT_IN: &str = "built in";

/// The registry stack of files `require` is running, innermost last, and
/// the name of the chunk that keeps it.
const LOADING: &str = "synth.loading";

/// `file:line` of the code that called a constructor. Level 0 is this
/// function, 1 the constructor, 2 whoever called the constructor.
fn site(lua: &mlua::Lua) -> String {
    // called from Rust, as the default keyboard is
    let at = at(lua, 2).unwrap_or_else(|| BUILT_IN.to_string());
    // a module ending in `return synth.instrument({…})` tail-calls it, which
    // leaves the wrapper that runs the module as the caller
    if at.starts_with(&format!("{LOADING}:")) {
        let loading: mlua::Table = match lua.named_registry_value(LOADING) {
            Ok(loading) => loading,
            Err(_) => return at,
        };
        if let Ok(Some(path)) = loading.raw_get::<Option<String>>(loading.raw_len()) {
            return path;
        }
    }
    at
}

/// `file:line` of the function `level` calls up the stack, or `None` when
/// the stack is not that deep.
fn at(lua: &mlua::Lua, level: usize) -> Option<String> {
    lua.inspect_stack(level, |debug| {
        let source = debug.source();
        let file = chunk(lua, source.source.as_deref(), source.short_src.as_deref());
        match debug.current_line() {
            Some(line) => format!("{file}:{line}"),
            None => file,
        }
    })
}

/// The file a chunk came from, as `at` names it.
fn chunk(lua: &mlua::Lua, source: Option<&str>, short_src: Option<&str>) -> String {
    // `short_src` cuts a long path short; `source` keeps all of it
    match source.and_then(|s| s.strip_prefix('@')) {
        Some(id) => chunks::path_of(lua, id),
        None => {
            let short = short_src.unwrap_or_default();
            // embedded modules show as [string "synth.instrument"]
            short
                .strip_prefix("[string \"")
                .and_then(|rest| rest.strip_suffix("\"]"))
                .unwrap_or(short)
                .to_string()
        }
    }
}

// Every name crossing the Lua/Rust boundary, in one place.

/// Names the embedded modules are registered under. Used both to register
/// them and to require them, so the two cannot drift.
mod module {
    /// The helper every constructor builds its value with; not re-exported.
    pub(super) const CONSTRUCT: &str = "synth.construct";
    pub(super) const SLOPE: &str = "synth.slope";
    pub(super) const WAVE: &str = "synth.wave";
    pub(super) const ENVELOPE: &str = "synth.envelope";
    pub(super) const TUNING: &str = "synth.tuning";
    pub(super) const INSTRUMENT: &str = "synth.instrument";
    pub(super) const SEQUENCE: &str = "synth.sequence";
    pub(super) const INPUT: &str = "synth.input";
    /// `:connect`, shared by every input; not re-exported.
    pub(super) const CONNECT: &str = "synth.input.connect";
    pub(super) const KEYBOARD: &str = "synth.input.keyboard";
    pub(super) const MIDI: &str = "synth.input.midi";
    pub(super) const INPUT_AUDIO: &str = "synth.input.audio";
    pub(super) const OUTPUT: &str = "synth.output";
    pub(super) const OUTPUT_AUDIO: &str = "synth.output.audio";
    pub(super) const FILTER: &str = "synth.filter";
    pub(super) const OSC: &str = "synth.osc";
    pub(super) const SCENE: &str = "synth.scene";
    pub(super) const LFO: &str = "synth.lfo";
    /// Re-exports every other module; the sandbox sets it as `synth`.
    pub(super) const ROOT: &str = "synth";
    /// a Rust function, set straight into `package.loaded`
    pub(super) const SITE: &str = "synth.site";
    /// a Rust table, set straight into `package.loaded`
    pub(super) const CUSTOM: &str = "synth.custom";
    /// a Rust table, set straight into `package.loaded`
    pub(super) const LOG: &str = "synth.log";
}

mod field {
    pub(super) const REQUIRE: &str = "require";

    pub(super) const OSCILLATOR: &str = "oscillator";
    pub(super) const WAVEFORMS: &str = "waveforms";
    pub(super) const SLOPES: &str = "slopes";
    pub(super) const POSITION: &str = "position";
    pub(super) const POSITION_MOD: &str = "position_mod";
    pub(super) const WAVE: &str = "wave";
    pub(super) const RATE: &str = "rate";
    pub(super) const DEPTH: &str = "depth";
    pub(super) const DEPTH_HZ: &str = "depth_hz";
    pub(super) const DEPTH_OCTAVES: &str = "depth_octaves";
    pub(super) const ENVELOPE: &str = "envelope";
    pub(super) const VOICE_COUNT: &str = "voice_count";

    pub(super) const ATTACK: &str = "attack";
    pub(super) const ATTACK_CURVE: &str = "attack_curve";
    pub(super) const DECAY: &str = "decay";
    pub(super) const DECAY_CURVE: &str = "decay_curve";
    pub(super) const SUSTAIN: &str = "sustain";
    pub(super) const RELEASE: &str = "release";
    pub(super) const RELEASE_CURVE: &str = "release_curve";

    pub(super) const BPM: &str = "bpm";
    pub(super) const PLAY: &str = "play";
    pub(super) const DIVISION: &str = "division";
    pub(super) const STEPS: &str = "steps";
    pub(super) const CHAIN: &str = "chain";
    pub(super) const LOOP: &str = "loop";

    pub(super) const NAME: &str = "name";
    pub(super) const NOTE: &str = "note";
    pub(super) const INSTRUMENT: &str = "instrument";
    pub(super) const DURATION: &str = "duration";
    pub(super) const VELOCITY: &str = "velocity";

    pub(super) const LAYOUT: &str = "layout";
    pub(super) const STOP: &str = "stop";
    pub(super) const QUIT: &str = "quit";
    pub(super) const QUIT_NOW: &str = "quit_now";
    pub(super) const GATE: &str = "gate";
    pub(super) const AUTOREPEAT_THRESHOLD: &str = "autorepeat_threshold";
    pub(super) const DOUBLETAP_THRESHOLD: &str = "doubletap_threshold";
    pub(super) const OCTAVE: &str = "octave";
    pub(super) const OCTAVE_LOW: &str = "octave_low";
    pub(super) const OCTAVE_HIGH: &str = "octave_high";

    pub(super) const DEVICE: &str = "device";
    pub(super) const AUTO: &str = "auto";

    pub(super) const TUNING: &str = "tuning";
    pub(super) const EQUAL: &str = "equal";

    pub(super) const FILTER: &str = "filter";
    // reserved: stamped by the synth.filter constructors, never by users
    pub(super) const KIND: &str = "_kind";

    // what constructors stamp on the metatable of the table they return
    pub(super) const STAMP_KIND: &str = "kind";
    pub(super) const STAMP_AT: &str = "at";
    /// the instruments `input:connect` routed an input to
    pub(super) const STAMP_CONNECTED: &str = "connected";
    pub(super) const CUTOFF: &str = "cutoff";
    pub(super) const CUTOFF_MOD: &str = "cutoff_mod";
    pub(super) const RESONANCE: &str = "resonance";
    pub(super) const GAIN: &str = "gain";

    // Lua's own, not ours: these can never be renamed, but a typo breaks
    // identically, and `PATH` is also written to
    pub(super) const CALL: &str = "__call";
    pub(super) const INDEX: &str = "__index";
    pub(super) const PACKAGE: &str = "package";

    pub(super) const VERSION: &str = "version";
    pub(super) const BUFFER_FRAMES: &str = "buffer_frames";
    pub(super) const QUEUE: &str = "queue";
    pub(super) const INSTRUMENTS_WARN: &str = "instruments_warn";
    pub(super) const CUSTOM_DIR: &str = "custom_dir";
    pub(super) const AUDIO: &str = "audio";
    pub(super) const TUI: &str = "tui";
    pub(super) const LOG: &str = "log";
    pub(super) const LEVEL: &str = "level";
    pub(super) const AGE: &str = "age";
    pub(super) const STRICT: &str = "strict";
    pub(super) const POLL: &str = "poll";
    pub(super) const METER_HOLD: &str = "meter_hold";
    pub(super) const METER_FALL: &str = "meter_fall";
    pub(super) const METER_FLOOR: &str = "meter_floor";
    pub(super) const METER_LATENCY: &str = "meter_latency";
    pub(super) const METER_FPS: &str = "meter_fps";
    pub(super) const FAULTS: &str = "faults";
    pub(super) const SOURCE: &str = "source";
    pub(super) const STREAM: &str = "stream";
    pub(super) const CHANNEL: &str = "channel";
    pub(super) const TEE: &str = "tee";
    pub(super) const SCOPE: &str = "scope";
    pub(super) const HISTORY: &str = "history";
    pub(super) const CYCLES: &str = "cycles";
    pub(super) const CLARITY: &str = "clarity";
    pub(super) const SPECTRUM: &str = "spectrum";
    pub(super) const SIZE: &str = "size";
    pub(super) const HEIGHT: &str = "height";
    pub(super) const WINDOW: &str = "window";
    pub(super) const RECORDS: &str = "records";
    pub(super) const FLOOR: &str = "floor";
    pub(super) const CEIL: &str = "ceil";
    pub(super) const INPUT: &str = "input";
    pub(super) const MIDI: &str = "midi";
    pub(super) const RENDER: &str = "render";
    pub(super) const OUTPUT: &str = "output";
    pub(super) const TOTAL: &str = "total";
    pub(super) const WARN: &str = "warn";
    pub(super) const DANGER: &str = "danger";
    pub(super) const LOADERS: &str = "loaders";
    pub(super) const CPATH: &str = "cpath";
    pub(super) const LOADED: &str = "loaded";
    pub(super) const PATH: &str = "path";
}

/// One folder per kind in the custom folder, so
/// `instruments/bass.lua` is `synth.custom.instruments.bass`.
pub const KINDS: [&str; 6] = [
    "devices",
    "instruments",
    "keyboards",
    "tunings",
    "patterns",
    "effects",
];

/// What plays when no file is given.
const DEFAULT: &str = include_str!("../lua/default.lua");

/// The default scene. `custom` and `instruments_warn` are as for [`load`].
#[instrument]
pub(crate) fn load_default(
    sample_rate: u32,
    custom: Option<&std::path::Path>,
    instruments_warn: usize,
) -> Result<Scene, Error> {
    load_in(
        DEFAULT,
        "(default)",
        sample_rate,
        None,
        custom,
        instruments_warn,
    )
}

/// The scene at `path`. `require` looks beside it, and `synth.custom`
/// in `custom`, the user's custom folder from `config.lua`. A scene
/// playing more than `instruments_warn` instruments gets a warning.
#[instrument]
pub fn load(
    path: &std::path::Path,
    sample_rate: u32,
    custom: Option<&std::path::Path>,
    instruments_warn: usize,
) -> Result<Scene, Error> {
    let source =
        std::fs::read_to_string(path).map_err(|source| Error::io("reading", path, source))?;
    load_in(
        &source,
        &path.display().to_string(),
        sample_rate,
        path.parent(),
        custom,
        instruments_warn,
    )
}

/// Same as [`load`] but from a string, so sequences can be tested without
/// fixture files on disk.
#[cfg(test)]
pub(crate) fn load_source(source: &str, name: &str, sample_rate: u32) -> Result<Scene, Error> {
    let warn = config_defaults().instruments_warn;
    load_in(source, name, sample_rate, None, None, warn)
}

/// The source of `relative` under `root`, as a `.lua` file or an
/// `init.lua` in its folder. Paths not found are added to `tried`.
fn find(
    root: &std::path::Path,
    relative: &std::path::Path,
    tried: &mut String,
) -> mlua::Result<Option<(std::path::PathBuf, String)>> {
    let file = root.join(relative).with_extension("lua");
    let init = root.join(relative).join("init.lua");
    for path in [file, init] {
        match std::fs::read_to_string(&path) {
            Ok(source) => return Ok(Some((path, source))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                tried.push_str(&format!("\n\tno file '{}'", path.display()));
            }
            Err(error) => {
                return Err(mlua::Error::external(format!(
                    "reading {}: {error}",
                    path.display()
                )))
            }
        }
    }
    Ok(None)
}

/// `a.b` as the relative path `a/b`, or `None` when a part is empty or
/// holds anything but letters, digits, `_` and `-`, so a name cannot reach
/// outside the folder it is looked for in.
fn module_path(name: &str) -> Option<std::path::PathBuf> {
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    };
    name.split('.')
        .all(valid)
        .then(|| name.split('.').collect())
}

fn load_in(
    source: &str,
    name: &str,
    sample_rate: u32,
    dir: Option<&std::path::Path>,
    custom: Option<&std::path::Path>,
    instruments_warn: usize,
) -> Result<Scene, Error> {
    let lua = mlua::Lua::new();
    // a scene in the custom folder itself finds built-in copies only
    // through the edited check, so the folder is not searched twice
    let dir = dir.filter(|dir| Some(*dir) != custom);
    lua_register(
        &lua,
        dir.map(std::path::Path::to_path_buf),
        custom.map(std::path::Path::to_path_buf),
    )?;
    scene(&lua, source, name, sample_rate, custom, instruments_warn).map_err(|error| {
        match lua.app_data_ref::<chunks::Chunks>() {
            Some(chunks) => error.resolved(|id| chunks.path(id)),
            None => error,
        }
    })
}

fn scene(
    lua: &mlua::Lua,
    source: &str,
    name: &str,
    sample_rate: u32,
    custom: Option<&std::path::Path>,
    instruments_warn: usize,
) -> Result<Scene, Error> {
    // eval to a Value first: a syntax error and a wrong return type both fail
    // this call, and they deserve different messages
    // `@` makes Lua show the name as a file: `e.lua:2:`, not
    // `[string "e.lua"]:2:`
    let id = chunks::id(lua, std::path::Path::new(name));
    let returned: mlua::Value = sandbox::chunk(lua, source, &format!("@{id}"))?
        .eval()
        .map_err(Error::from)?;
    let table = match returned {
        mlua::Value::Table(table) => table,
        other => {
            return Err(Error::from(ErrorKind::ReturnNotATable {
                got: other.type_name(),
            })
            .within(PathSegment::Field("file".to_string())))
        }
    };

    // checked before anything is read, so a wrong value is named by its place
    // in the scene and the line that built it, not by the field that tripped
    let structure = structure::walk(&table, name)?;
    schema::SCENE.check(&table, None)?;

    let require: mlua::Function = lua.globals().get(field::REQUIRE)?;

    // a scene may ship its own tuning; otherwise equal temperament at A440
    let to_hz: mlua::Function = match table.get(field::TUNING)? {
        Some(function) => function,
        None => {
            let tuning: mlua::Table = require.call(module::TUNING)?;
            let equal: mlua::Function = tuning.get(field::EQUAL)?;
            equal.call(())?
        }
    };

    let (freqs, tuning_diagnostics) = tune(&to_hz, sample_rate)?;

    let inputs: Vec<mlua::Table> = table.get::<Option<_>>(field::INPUT)?.unwrap_or_default();
    // each input's kind is checked by the structure walk
    let (keyboards, midis): (Vec<_>, Vec<_>) = inputs
        .into_iter()
        .partition(|input| matches!(structure::kind(input), Ok(Some(kind)) if kind == "keyboard"));
    if keyboards.len() > 1 {
        return Err(ErrorKind::Keyboards {
            count: keyboards.len(),
        }
        .into());
    }
    let keyboard = keyboards.into_iter().next();
    let mut midi = midis
        .iter()
        .map(|input| midi::input(lua, input))
        .collect::<Result<Vec<_>, _>>()?;
    let mut keymap = match &keyboard {
        Some(keyboard) => keymap(lua, keyboard)?,
        // the keyboard's control keys stay bound with no keyboard to play,
        // or a scene without one could not be stopped or quit
        None => {
            let keyboard: mlua::Table = require.call(module::KEYBOARD)?;
            // a callable table: __call receives the module itself first
            let call: mlua::Function = keyboard
                .metatable()
                .ok_or(ErrorKind::NotCallable {
                    what: module::KEYBOARD,
                })?
                .get(field::CALL)?;
            let mut keymap = keymap(lua, &call.call((keyboard, mlua::Value::Nil))?)?;
            keymap.notes.clear();
            keymap
        }
    };

    let filter: Option<filter::FilterSpec> = table.get(field::FILTER)?;

    // checked positive by schema::SCENE
    let bpm: f64 = table.get(field::BPM)?;
    let play: Vec<mlua::Table> = table.get::<Option<_>>(field::PLAY)?.unwrap_or_default();
    let mut played = Played::new(custom);
    for sequence in &play {
        played.sequence(lua, sequence, bpm, sample_rate)?;
    }
    let mut diagnostics = Vec::new();
    // bakes what `input` is connected to, once each, and warns when that
    // is nothing
    let mut connect = |input: &mlua::Table, unconnected: &str| -> Result<Vec<usize>, Error> {
        let targets = structure::connected(input)?;
        if targets.is_empty() {
            let mut warning = Diagnostic::new(DiagnosticKind::Build, unconnected);
            warning.at = structure::made_at(input)?;
            diagnostics.push(warning);
        }
        let mut instruments = Vec::new();
        for target in targets {
            let index = played.instrument(lua, target, sample_rate)?;
            if !instruments.contains(&index) {
                instruments.push(index);
            }
        }
        Ok(instruments)
    };
    if let Some(keyboard) = &keyboard {
        keymap.instruments = connect(
            keyboard,
            "keyboard is connected to nothing, so its keys play no notes; \
             route them with keys:connect(instrument)",
        )?;
    }
    for (input, table) in midi.iter_mut().zip(&midis) {
        input.instruments = connect(
            table,
            "midi is connected to nothing, so its notes play nothing; \
             route them with pads:connect(instrument)",
        )?;
    }
    let total_samples = played.total_samples(sample_rate);
    let reports = played.reports();
    diagnostics.extend(played.diagnostics(instruments_warn));

    let (filter, filter_report) = filter
        .map(|spec| spec.bake(sample_rate))
        .transpose()?
        .unzip();
    let mut scene = Scene {
        timeline: crate::spec::Timeline {
            instruments: played.instruments,
            events: played.events,
            total_samples,
        },
        freqs,
        keymap,
        midi,
        bpm: bpm as f32,
        sequences: played.sequences,
        reports,
        filter,
        filter_report,
        tuning_diagnostics,
        logged: log::logged(lua),
        diagnostics,
        structure,
    };
    if let Some(report) = &mut scene.filter_report {
        let at = scene
            .structure
            .iter()
            .find(|node| node.path == field::FILTER)
            .map(|node| node.at.clone());
        feed::locate(&mut report.diagnostics, at);
    }
    Ok(scene)
}

/// Hz for every MIDI note from the scene's tuning.
///
/// A frequency that is not positive and finite stops the load: it would
/// reach the oscillator as a NaN or a frozen phase. One above Nyquist is
/// only a warning, since it plays, folded back to a lower pitch.
fn tune(to_hz: &mlua::Function, sample_rate: u32) -> Result<(Freqs, Vec<Diagnostic>), Error> {
    let notes = (0..128u8).map(f64::from);
    // the check passes only values the f32 table holds, so none clamp
    let (sampled, _) = bake::sample(notes, 0.0..=f64::from(f32::MAX), |x| {
        // an integer, not 69.0, so `math.type` and `tostring` see a note
        let note = x as u8;
        let hz: f64 = to_hz.call(note).map_err(|source| ErrorKind::TuningCall {
            note,
            source: error::trimmed(source),
        })?;
        // checked after narrowing, so a value too large for f32 is caught
        let narrowed = hz as f32;
        if !(narrowed.is_finite() && narrowed > 0.0) {
            return Err(ErrorKind::TuningHz { note, hz }.into());
        }
        Ok(hz)
    })?;
    let mut freqs = [0.0; 128];
    for (slot, hz) in freqs.iter_mut().zip(sampled) {
        *slot = hz;
    }

    let nyquist = sample_rate as f32 / 2.0;
    let mut diagnostics = Vec::new();
    // tunings rise with the note, but nothing requires it, so every note is
    // checked rather than the first one over
    let over: Vec<u8> = (0..128u8)
        .filter(|&note| freqs[note as usize] > nyquist)
        .collect();
    if let (Some(first), Some(last)) = (over.first(), over.last()) {
        let notes = if first == last {
            format!("note {first} is")
        } else {
            format!("{} notes from {first} to {last} are", over.len())
        };
        diagnostics.push(Diagnostic::new(
            DiagnosticKind::Range,
            format!("tuning: {notes} above Nyquist ({nyquist} Hz at {sample_rate} Hz) and fold to lower pitches"),
        ));
    }
    Ok((Freqs::new(freqs)?, diagnostics))
}
