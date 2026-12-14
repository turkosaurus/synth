//! `config.lua`: settings for the machine, read once at startup.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{Error, ErrorKind, PathSegment};

use super::field;
use crate::spec::{
    Budget, Config, InputAudioConfig, InputConfig, LogConfig, StreamName, TuiConfig,
};

/// synth's folder under each base directory.
const DIR: &str = "synth";
/// `config.lua` under the config directory.
const FILE: [&str; 2] = ["synth", "config.lua"];
/// The custom folder under the data directory.
const CUSTOM: [&str; 2] = ["synth", "custom"];
/// The folder for the definition file under the data directory.
const META: [&str; 2] = ["synth", "meta"];
/// The definition file's name in [`META`].
const META_FILE: &str = "config.lua";
/// The custom folder's definition file's name in [`META`].
const META_CUSTOM: &str = "custom.lua";
/// The debug log under the state directory.
const LOG: [&str; 2] = ["synth", "log.jsonl"];
/// The live log under the runtime directory.
const SOCKET: [&str; 2] = ["synth", "log.sock"];

/// Where the config, data, and state directories are, from the environment. The XDG
/// variables win wherever they are set; otherwise Unix uses the XDG spec's
/// defaults under `HOME`, and Windows, which sets neither, uses `APPDATA`.
/// Values are taken as given so the rules can be tested on any platform.
struct Dirs {
    xdg_config: Option<OsString>,
    xdg_data: Option<OsString>,
    xdg_state: Option<OsString>,
    xdg_runtime: Option<OsString>,
    home: Option<OsString>,
    /// Windows' roaming application data, for config, the custom folder, and the log
    appdata: Option<OsString>,
    /// Windows' home, for `~/` when `HOME` is not set
    userprofile: Option<OsString>,
    windows: bool,
}

/// `value` as a path, if it is an absolute one. The XDG spec ignores a
/// relative value, and so does everything else here.
fn absolute(value: &Option<OsString>) -> Option<PathBuf> {
    value
        .as_ref()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

impl Dirs {
    fn current() -> Self {
        Self {
            xdg_config: env::var_os("XDG_CONFIG_HOME"),
            xdg_data: env::var_os("XDG_DATA_HOME"),
            xdg_state: env::var_os("XDG_STATE_HOME"),
            xdg_runtime: env::var_os("XDG_RUNTIME_DIR"),
            home: env::var_os("HOME"),
            appdata: env::var_os("APPDATA"),
            userprofile: env::var_os("USERPROFILE"),
            windows: cfg!(windows),
        }
    }

    /// What `~/` stands for: `HOME`, else on Windows `USERPROFILE`.
    fn home(&self) -> Option<PathBuf> {
        absolute(&self.home).or_else(|| self.windows.then(|| absolute(&self.userprofile)).flatten())
    }

    /// `$XDG_CONFIG_HOME`, else `~/.config`, or `%APPDATA%` on Windows.
    fn config(&self) -> Option<PathBuf> {
        absolute(&self.xdg_config).or_else(|| match self.windows {
            true => absolute(&self.appdata),
            false => Some(absolute(&self.home)?.join(".config")),
        })
    }

    /// `$XDG_DATA_HOME`, else `~/.local/share`, or `%APPDATA%` on Windows.
    fn data(&self) -> Option<PathBuf> {
        absolute(&self.xdg_data).or_else(|| match self.windows {
            true => absolute(&self.appdata),
            false => Some(absolute(&self.home)?.join(".local").join("share")),
        })
    }

    /// `$XDG_STATE_HOME`, else `~/.local/state`, or `%APPDATA%` on Windows.
    fn state(&self) -> Option<PathBuf> {
        absolute(&self.xdg_state).or_else(|| match self.windows {
            true => absolute(&self.appdata),
            false => Some(absolute(&self.home)?.join(".local").join("state")),
        })
    }

    /// `$XDG_RUNTIME_DIR`, else `$XDG_STATE_HOME`, else `~/.local/state`,
    /// since no session manager sets a runtime directory on macOS. `None` on
    /// Windows, which has no Unix socket for it.
    fn runtime(&self) -> Option<PathBuf> {
        match self.windows {
            true => None,
            false => absolute(&self.xdg_runtime).or_else(|| self.state()),
        }
    }
}

fn under(dir: PathBuf, parts: &[&str]) -> PathBuf {
    parts.iter().fold(dir, |dir, part| dir.join(part))
}

/// Stands in for the default custom folder in the template's comment.
const DEFAULT_CUSTOM_DIR: &str = "{default}";

/// What `synth config` writes when there is no file yet: every option
/// commented out at its default, with the default custom folder filled
/// in, so the file shows a real path in the form to copy.
pub fn template() -> Result<String, Error> {
    template_for(&Dirs::current())
}

fn template_for(dirs: &Dirs) -> Result<String, Error> {
    let written = write::write(&lua()?, BTreeMap::new(), write::OPTIONS_NAME)?;
    Ok(fill(&written, dirs))
}

/// `source`, a user's file, rebuilt from the template: each value it sets
/// in place of the default, carried through every rename since its
/// `version`, and the template's `version`. Fails rather than return a
/// file that would load differently from the renamed values.
pub fn rebuild(source: &str, name: &str) -> Result<String, Error> {
    rebuild_for(source, name, &Dirs::current())
}

fn rebuild_for(source: &str, name: &str, dirs: &Dirs) -> Result<String, Error> {
    let lua = lua()?;
    let user = run(&lua, source, name)?;
    let since = since(&user, name)?;
    migrated(&lua, &user, since.as_ref())?;
    let mut set = write::values(&lua, &user, name)?;
    set.remove(field::VERSION);
    let rebuilt = fill(&write::write(&lua, set, name)?, dirs);
    let loaded = resolve(Some((&rebuilt, name)))?;
    if outdated_in(&rebuilt, name)? || loaded != overlaid(&lua, &user)? {
        return Err(ErrorKind::ConfigRebuild {
            name: name.to_string(),
        }
        .into());
    }
    Ok(rebuilt)
}

/// `source` with the default custom folder filled in. The line naming it
/// is dropped when there is no data directory, or when the path holds `]]`
/// and would end the long string early.
fn fill(source: &str, dirs: &Dirs) -> String {
    let dir = custom_dir("", dirs).ok().flatten();
    match dir.map(|dir| dir.display().to_string()) {
        Some(dir) if !dir.contains("]]") => source.replace(DEFAULT_CUSTOM_DIR, &dir),
        _ => source
            .lines()
            .filter(|line| !line.contains(DEFAULT_CUSTOM_DIR))
            .map(|line| format!("{line}\n"))
            .collect(),
    }
}

/// Reads `config.lua` from the user's config directory over the defaults.
/// A missing file, or no directory to look in, is the defaults alone.
/// A file older than the built-in `version` is carried through the
/// changes since in memory first, so it loads until `synth config`
/// rebuilds it.
pub fn config() -> Result<Config, Error> {
    config_in(&Dirs::current())
}

fn config_in(dirs: &Dirs) -> Result<Config, Error> {
    let user = match dirs.config().map(|dir| under(dir, &FILE)) {
        Some(path) => read(&path)?.map(|source| (source, path.display().to_string())),
        None => None,
    };
    resolve(
        user.as_ref()
            .map(|(source, name)| (source.as_str(), name.as_str())),
    )
}

/// Whether the user's `config.lua` names an older `version` than the
/// built-in one, or none. A missing file is not out of date.
pub fn outdated() -> Result<bool, Error> {
    let Some(path) = config_path() else {
        return Ok(false);
    };
    match read(&path)? {
        Some(source) => outdated_in(&source, &path.display().to_string()),
        None => Ok(false),
    }
}

fn outdated_in(source: &str, name: &str) -> Result<bool, Error> {
    let lua = lua()?;
    let since = since(&run(&lua, source, name)?, name)?;
    older(&lua, since.as_ref())
}

/// Whether a file naming `since` is older than the built-in `version`.
fn older(lua: &mlua::Lua, since: Option<&semver::Version>) -> Result<bool, Error> {
    let built_in = version(&built_in(lua)?, write::OPTIONS_NAME)?.ok_or_else(|| {
        Error::from(ErrorKind::MissingField)
            .under(PathSegment::Field(field::VERSION.to_string()))
            .made_at(Some(write::OPTIONS_NAME))
    })?;
    Ok(since.is_none_or(|since| *since < built_in))
}

/// Where `config` looks, whether or not a file is there:
/// `$XDG_CONFIG_HOME/synth/config.lua`, else `~/.config/synth/config.lua`,
/// or `%APPDATA%\synth\config.lua` on Windows. `None` when the
/// environment names none.
pub fn config_path() -> Option<PathBuf> {
    Dirs::current().config().map(|dir| under(dir, &FILE))
}

/// Where the log goes: `$XDG_STATE_HOME/synth/log.jsonl`, else
/// `~/.local/state/synth/log.jsonl`, or `%APPDATA%\synth\log.jsonl` on
/// Windows. `None` when the environment names none.
pub fn log_path() -> Option<PathBuf> {
    Dirs::current().state().map(|dir| under(dir, &LOG))
}

/// Where the live log listens: `$XDG_RUNTIME_DIR/synth/log.sock`, private
/// to the user and cleared at logout, so no stale socket outlives the
/// session. Without it, `$XDG_STATE_HOME/synth/log.sock`, else
/// `~/.local/state/synth/log.sock`.
/// `None` when the environment names none, and always on Windows.
pub fn socket_path() -> Option<PathBuf> {
    Dirs::current().runtime().map(|dir| under(dir, &SOCKET))
}

/// Every folder synth writes, each named once: `synth` under the config,
/// data, state, and runtime directories, as the paths above resolve them.
/// On Windows all of them are `%APPDATA%\synth`.
pub fn folders() -> Vec<PathBuf> {
    folders_in(&Dirs::current())
}

fn folders_in(dirs: &Dirs) -> Vec<PathBuf> {
    let bases = [dirs.config(), dirs.data(), dirs.state(), dirs.runtime()];
    let mut folders: Vec<PathBuf> = Vec::new();
    for folder in bases.into_iter().flatten().map(|dir| under(dir, &[DIR])) {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

/// Writes the definition file to `$XDG_DATA_HOME/synth/meta/`, else
/// `~/.local/share/synth/meta/`, or `%APPDATA%\synth\meta\` on Windows,
/// and returns that folder. `None` when the environment names none.
pub fn install_definitions() -> Result<Option<PathBuf>, Error> {
    install_definitions_in(&Dirs::current())
}

fn install_definitions_in(dirs: &Dirs) -> Result<Option<PathBuf>, Error> {
    let Some(folder) = dirs.data().map(|dir| under(dir, &META)) else {
        return Ok(None);
    };
    std::fs::create_dir_all(&folder).map_err(|error| Error::io("creating", &folder, error))?;
    let path = folder.join(META_FILE);
    let definitions = write::meta(&lua()?)?;
    std::fs::write(&path, definitions).map_err(|error| Error::io("writing", &path, error))?;
    Ok(Some(folder))
}

/// Writes the definition file for the custom folder at `custom` beside
/// [`install_definitions`]' and returns that folder. `None` when the
/// environment names none.
pub fn install_custom_definitions(custom: &Path) -> Result<Option<PathBuf>, Error> {
    install_custom_definitions_in(&Dirs::current(), custom)
}

fn install_custom_definitions_in(dirs: &Dirs, custom: &Path) -> Result<Option<PathBuf>, Error> {
    let Some(folder) = dirs.data().map(|dir| under(dir, &META)) else {
        return Ok(None);
    };
    std::fs::create_dir_all(&folder).map_err(|error| Error::io("creating", &folder, error))?;
    let path = folder.join(META_CUSTOM);
    let definitions = super::custom::definitions(custom)?;
    std::fs::write(&path, definitions).map_err(|error| Error::io("writing", &path, error))?;
    Ok(Some(folder))
}

/// The file's source, or `None` when there is no file.
fn read(path: &Path) -> Result<Option<String>, Error> {
    match std::fs::read_to_string(path) {
        Ok(source) => Ok(Some(source)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::io("reading", path, error)),
    }
}

/// The defaults, with `user` (source and name) laid over them. Both run in
/// one Lua state.
/// The built-in file's settings alone, for tests elsewhere in the crate.
#[cfg(test)]
pub(crate) fn defaults() -> Config {
    resolve(None).expect("the built-in config.lua loads")
}

/// A Lua state to run config files in.
fn lua() -> Result<mlua::Lua, Error> {
    let lua = mlua::Lua::new();
    // config.lua sees `synth` as every file does, from the built-ins alone:
    // the custom folder is one of the settings it is read for
    super::lua_register(&lua, None, None)?;
    Ok(lua)
}

fn resolve(user: Option<(&str, &str)>) -> Result<Config, Error> {
    let lua = lua()?;
    let Some((source, name)) = user else {
        return settings(&lua, &built_in(&lua)?);
    };
    let over = run(&lua, source, name)?;
    let since = since(&over, name)?;
    let loaded = migrated(&lua, &over, since.as_ref()).and_then(|()| overlaid(&lua, &over));
    match loaded {
        Err(error) if older(&lua, since.as_ref())? => Err(ErrorKind::ConfigOutdated {
            name: name.to_string(),
            source: Box::new(error),
        }
        .into()),
        loaded => loaded,
    }
}

/// Carries a user's run file through the changes since `since`, then
/// checks it, so an older file loads as its rebuild would.
fn migrated(
    lua: &mlua::Lua,
    table: &mlua::Table,
    since: Option<&semver::Version>,
) -> Result<(), Error> {
    migrate::apply(lua, &migrate::list(lua)?, table, since)?;
    check(table)
}

/// The defaults with `over`, a checked user table, laid over them.
fn overlaid(lua: &mlua::Lua, over: &mlua::Table) -> Result<Config, Error> {
    let base = built_in(lua)?;
    overlay(&base, over)?;
    settings(lua, &base)
}

/// Every option at its default, checked as a user's file is.
fn built_in(lua: &mlua::Lua) -> Result<mlua::Table, Error> {
    let base = write::defaults(lua, &write::options(lua)?)?;
    check(&base)?;
    Ok(base)
}

/// The `version` a checked table names, if any:
/// MAJOR.MINOR.PATCH, or MAJOR.MINOR.PATCH-beta.N, the forms Cargo.toml's
/// version takes; semver sorts a release after its betas.
fn version(table: &mlua::Table, name: &str) -> Result<Option<semver::Version>, Error> {
    let Some(text) = table.get::<Option<String>>(field::VERSION)? else {
        return Ok(None);
    };
    let beta = |pre: &semver::Prerelease| {
        pre.is_empty()
            || pre
                .strip_prefix("beta.")
                .is_some_and(|n| n.parse::<u64>().is_ok())
    };
    match semver::Version::parse(&text) {
        Ok(version) if version.build.is_empty() && beta(&version.pre) => Ok(Some(version)),
        _ => Err(ErrorKind::ConfigVersion {
            name: name.to_string(),
            version: text,
        }
        .into()),
    }
}

/// The `version` a user's run file names. A version that will not read
/// fails as the schema names it, when the schema does. A file from a newer
/// synth fails before any field is checked: its fields may mean what this
/// release cannot know.
fn since(table: &mlua::Table, name: &str) -> Result<Option<semver::Version>, Error> {
    let since = version(table, name).or_else(|error| {
        check(table)?;
        Err(error)
    })?;
    let running = semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo's version");
    match since {
        Some(file) if file > running => Err(ErrorKind::ConfigNewer {
            file: file.to_string(),
            running: running.to_string(),
        }
        .into()),
        since => Ok(since),
    }
}

/// Runs a config file for the table it returns, unchecked: an older file
/// is checked once migrated. Every field is optional, so a user's file is
/// checked on its own terms and names its own mistakes.
fn run(lua: &mlua::Lua, source: &str, name: &str) -> Result<mlua::Table, Error> {
    let returned: mlua::Value = super::sandbox::chunk(lua, source, name)
        .and_then(mlua::chunk::Chunk::eval)
        .map_err(|source| ErrorKind::Run {
            name: name.to_string(),
            source: super::error::trimmed(source),
        })?;
    let mlua::Value::Table(table) = returned else {
        return Err(Error::from(ErrorKind::ReturnNotATable {
            got: returned.type_name(),
        })
        .within(PathSegment::Field(name.to_string())));
    };
    Ok(table)
}

fn check(table: &mlua::Table) -> Result<(), Error> {
    super::schema::CONFIG.check(table, None)?;
    if let Some(input) = table.get::<Option<mlua::Table>>(field::INPUT)? {
        super::schema::CONFIG_INPUT.check(&input, None)?;
        if let Some(audio) = input.get::<Option<mlua::Table>>(field::AUDIO)? {
            super::schema::CONFIG_INPUT_AUDIO.check(&audio, None)?;
        }
    }
    if let Some(log) = table.get::<Option<mlua::Table>>(field::LOG)? {
        super::schema::CONFIG_LOG.check(&log, None)?;
    }
    if let Some(tui) = table.get::<Option<mlua::Table>>(field::TUI)? {
        super::schema::CONFIG_TUI.check(&tui, None)?;
        if let Some(latency) = tui.get::<Option<mlua::Table>>(field::METER_LATENCY)? {
            super::schema::CONFIG_LATENCY.check(&latency, Some(LATENCY))?;
            for stage in STAGES {
                if let Some(budget) = latency.get::<Option<mlua::Table>>(stage)? {
                    super::schema::CONFIG_BUDGET.check(&budget, Some(&stage_name(stage)))?;
                }
            }
        }
        if let Some(fps) = tui.get::<Option<mlua::Table>>(field::METER_FPS)? {
            super::schema::CONFIG_BUDGET.check(&fps, Some(FPS))?;
        }
        if let Some(source) = tui.get::<Option<mlua::Table>>(field::SOURCE)? {
            super::schema::CONFIG_SOURCE.check(&source, None)?;
        }
        if let Some(scope) = tui.get::<Option<mlua::Table>>(field::SCOPE)? {
            super::schema::CONFIG_SCOPE.check(&scope, None)?;
        }
        if let Some(spectrum) = tui.get::<Option<mlua::Table>>(field::SPECTRUM)? {
            super::schema::CONFIG_SPECTRUM.check(&spectrum, None)?;
        }
    }
    Ok(())
}

/// Copies each of `over`'s fields onto `base`, merging a nested table
/// field by field rather than replacing it.
fn overlay(base: &mlua::Table, over: &mlua::Table) -> mlua::Result<()> {
    for pair in over.pairs::<mlua::Value, mlua::Value>() {
        let (key, value) = pair?;
        match (base.get::<mlua::Value>(key.clone())?, value) {
            (mlua::Value::Table(inner), mlua::Value::Table(value)) if write::nested(&inner) => {
                overlay(&inner, &value)?;
            }
            (_, value) => base.set(key, value)?,
        }
    }
    Ok(())
}

/// The settings from a checked, complete table.
/// The custom folder `setting` names. `""` is `synth/custom` under the
/// data directory; any other value is an absolute path or one starting
/// `~/`. `None` when the default is asked for and there is no data directory.
fn custom_dir(setting: &str, dirs: &Dirs) -> Result<Option<PathBuf>, Error> {
    if setting.is_empty() {
        return Ok(dirs.data().map(|dir| under(dir, &CUSTOM)));
    }
    if let Some(rest) = setting.strip_prefix("~/") {
        let home = dirs.home().ok_or(ErrorKind::CustomDirNoHome)?;
        return Ok(Some(home.join(rest)));
    }
    let path = PathBuf::from(setting);
    if !path.is_absolute() {
        return Err(ErrorKind::CustomDirRelative {
            setting: setting.to_string(),
        }
        .into());
    }
    Ok(Some(path))
}

/// `low` and `high` from `table`, once `low` is known to be below `high`.
/// `what` names the table in the error.
fn ordered(
    table: &mlua::Table,
    what: &str,
    low: &'static str,
    high: &'static str,
) -> Result<(f64, f64), Error> {
    let (low_value, high_value): (f64, f64) = (table.get(low)?, table.get(high)?);
    if low_value >= high_value {
        let order = ErrorKind::ConfigOrder {
            low,
            low_value,
            high,
            high_value,
        };
        return Err(Error::named(order, what, None));
    }
    Ok((low_value, high_value))
}

/// The tables under `tui` and their names, for checks and errors.
const LATENCY: &str = "config.lua tui meter_latency";
const FPS: &str = "config.lua tui meter_fps";
const SCOPE: &str = "config.lua tui scope";
const STAGES: [&str; 5] = [
    field::INPUT,
    field::MIDI,
    field::RENDER,
    field::OUTPUT,
    field::TOTAL,
];

fn stage_name(stage: &str) -> String {
    format!("{LATENCY} {stage}")
}

/// A stage's budget, whose warn comes below its danger.
fn budget(latency: &mlua::Table, stage: &str) -> Result<Budget, Error> {
    let table: mlua::Table = latency.get(stage)?;
    let (warn, danger) = ordered(&table, &stage_name(stage), field::WARN, field::DANGER)?;
    Ok(Budget {
        warn: warn as f32,
        danger: danger as f32,
    })
}

/// The stream whose constant on `synth` is `value`, the very table.
fn stream(lua: &mlua::Lua, value: &mlua::Value) -> Result<StreamName, Error> {
    let constant = |stream: StreamName| format!("synth.{}", stream.name());
    for stream in StreamName::ALL {
        let named: mlua::Value =
            super::sandbox::chunk(lua, format!("return {}", constant(stream)), "constant")
                .and_then(mlua::chunk::Chunk::eval)?;
        if named == *value {
            return Ok(stream);
        }
    }
    Err(ErrorKind::UnknownStream {
        stream: match value {
            mlua::Value::String(text) => format!("{:?}", text.to_string_lossy()),
            other => super::schema::shown(other),
        },
        expected: StreamName::ALL.map(constant).join(", "),
    }
    .into())
}

/// The severity whose `synth.log.level` constant is `value`.
fn level(lua: &mlua::Lua, value: &mlua::Value) -> Result<crate::spec::Severity, Error> {
    if let Some(severity) = super::log::level(lua, value)? {
        return Ok(severity);
    }
    use crate::spec::Severity;
    let expected = [
        Severity::Debug,
        Severity::Info,
        Severity::Warn,
        Severity::Error,
    ]
    .map(super::log::constant)
    .join(", ");
    Err(ErrorKind::UnknownLevel {
        level: match value {
            mlua::Value::String(text) => format!("{:?}", text.to_string_lossy()),
            other => super::schema::shown(other),
        },
        expected,
    }
    .into())
}

fn settings(lua: &mlua::Lua, table: &mlua::Table) -> Result<Config, Error> {
    let tui: mlua::Table = table.get(field::TUI)?;
    let ms = |key: &str| -> mlua::Result<Duration> {
        Ok(Duration::from_secs_f64(tui.get::<f64>(key)? / 1000.0))
    };
    let latency: mlua::Table = tui.get(field::METER_LATENCY)?;
    let (floor, ceil) = ordered(&latency, LATENCY, field::FLOOR, field::CEIL)?;
    // a frame rate is better higher, so its danger comes below its warn
    let fps: mlua::Table = tui.get(field::METER_FPS)?;
    let log: mlua::Table = table.get(field::LOG)?;
    let input_audio: mlua::Table = table.get::<mlua::Table>(field::INPUT)?.get(field::AUDIO)?;
    let source: mlua::Table = tui.get(field::SOURCE)?;
    let scope: mlua::Table = tui.get(field::SCOPE)?;
    let (pitch_floor, pitch_ceil) = ordered(&scope, SCOPE, field::FLOOR, field::CEIL)?;
    let spectrum: mlua::Table = tui.get(field::SPECTRUM)?;
    let size: usize = spectrum.get(field::SIZE)?;
    if !size.is_power_of_two() {
        return Err(ErrorKind::SpectrumSize { size }.into());
    }
    let within = |table: &mlua::Table, key: &str| -> mlua::Result<Duration> {
        Ok(Duration::from_secs_f64(table.get::<f64>(key)? / 1000.0))
    };
    let (fps_danger, fps_warn) = ordered(&fps, FPS, field::DANGER, field::WARN)?;
    Ok(Config {
        // 0 asks for nothing, the same as leaving it out
        buffer_frames: table
            .get::<Option<u32>>(field::BUFFER_FRAMES)?
            .filter(|&frames| frames > 0),
        queue: table.get(field::QUEUE)?,
        instruments_warn: table.get(field::INSTRUMENTS_WARN)?,
        // absent is the default; "" says the same thing explicitly
        custom_dir: custom_dir(
            &table
                .get::<Option<String>>(field::CUSTOM_DIR)?
                .unwrap_or_default(),
            &Dirs::current(),
        )?,
        input: InputConfig {
            audio: InputAudioConfig {
                channel: input_audio.get(field::CHANNEL)?,
            },
        },
        tui: TuiConfig {
            poll: ms(field::POLL)?,
            meter_hold: ms(field::METER_HOLD)?,
            meter_fall: ms(field::METER_FALL)?,
            meter_floor_db: tui.get(field::METER_FLOOR)?,
            latency_window: Duration::from_secs_f64(latency.get::<f64>(field::WINDOW)? / 1000.0),
            latency_records: latency.get(field::RECORDS)?,
            latency_floor_ms: floor as f32,
            latency_ceil_ms: ceil as f32,
            input_budget: budget(&latency, field::INPUT)?,
            midi_budget: budget(&latency, field::MIDI)?,
            render_budget: budget(&latency, field::RENDER)?,
            output_budget: budget(&latency, field::OUTPUT)?,
            total_budget: budget(&latency, field::TOTAL)?,
            fps: Budget {
                warn: fps_warn as f32,
                danger: fps_danger as f32,
            },
            faults: tui.get(field::FAULTS)?,
            source_stream: stream(lua, &source.get(field::STREAM)?)?,
            source_channel: source.get(field::CHANNEL)?,
            source_tee: within(&source, field::TEE)?,
            scope_history: within(&scope, field::HISTORY)?,
            scope_cycles: scope.get(field::CYCLES)?,
            scope_window: within(&scope, field::WINDOW)?,
            scope_clarity: scope.get(field::CLARITY)?,
            scope_floor_hz: pitch_floor as f32,
            scope_ceil_hz: pitch_ceil as f32,
            spectrum_size: size,
            spectrum_floor_db: spectrum.get(field::FLOOR)?,
            spectrum_height: spectrum.get(field::HEIGHT)?,
        },
        log: LogConfig {
            level: level(lua, &log.get(field::LEVEL)?)?,
            age_hours: log.get(field::AGE)?,
            size_kb: log.get(field::SIZE)?,
            strict: log.get(field::STRICT)?,
        },
    })
}

mod luarc;
mod migrate;
#[cfg(test)]
mod tests;
mod write;

pub use luarc::{library_line, luarc, Luarc};
