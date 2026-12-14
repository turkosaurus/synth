use super::*;
use crate::script::tests::TempDir;

/// `path`, a Unix-style absolute path, made absolute on the test host:
/// Windows needs a drive, so `/h` becomes `C:/h` there.
fn abs(path: &str) -> PathBuf {
    match cfg!(windows) {
        true => PathBuf::from(format!("C:{path}")),
        false => PathBuf::from(path),
    }
}

/// An environment value: absolute ones go through [`abs`], relative
/// ones are passed as written.
fn var(value: &str) -> OsString {
    match value.starts_with('/') {
        true => abs(value).into_os_string(),
        false => OsString::from(value),
    }
}

/// A Unix environment with these XDG and HOME values.
fn unix(xdg: Option<&str>, home: Option<&str>) -> Dirs {
    Dirs {
        xdg_config: xdg.map(var),
        xdg_data: xdg.map(var),
        xdg_state: xdg.map(var),
        xdg_runtime: xdg.map(var),
        home: home.map(var),
        appdata: None,
        userprofile: None,
        windows: false,
    }
}

/// A Windows environment with these APPDATA and USERPROFILE values.
fn windows(appdata: Option<&str>, userprofile: Option<&str>) -> Dirs {
    Dirs {
        xdg_config: None,
        xdg_data: None,
        xdg_state: None,
        xdg_runtime: None,
        home: None,
        appdata: appdata.map(var),
        userprofile: userprofile.map(var),
        windows: true,
    }
}

fn at(xdg: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    unix(xdg, home).config().map(|dir| under(dir, &FILE))
}

#[test]
fn the_path_prefers_xdg() {
    assert_eq!(at(Some("/x"), Some("/h")), Some(abs("/x/synth/config.lua")));
    assert_eq!(
        at(None, Some("/h")),
        Some(abs("/h/.config/synth/config.lua"))
    );
}

#[test]
fn the_path_ignores_relative_dirs() {
    assert_eq!(
        at(Some("x"), Some("/h")),
        Some(abs("/h/.config/synth/config.lua"))
    );
    assert_eq!(at(None, Some("h")), None);
    assert_eq!(at(None, None), None);
}

#[test]
fn the_log_prefers_xdg_state() {
    let log = |xdg, home| unix(xdg, home).state().map(|dir| under(dir, &LOG));
    assert_eq!(log(Some("/x"), Some("/h")), Some(abs("/x/synth/log.jsonl")));
    assert_eq!(
        log(None, Some("/h")),
        Some(abs("/h/.local/state/synth/log.jsonl"))
    );
    assert_eq!(log(Some("x"), None), None);
}

#[test]
fn the_socket_prefers_xdg_runtime_then_state() {
    let socket = |dirs: Dirs| dirs.runtime().map(|dir| under(dir, &SOCKET));
    assert_eq!(
        socket(unix(Some("/x"), Some("/h"))),
        Some(abs("/x/synth/log.sock"))
    );
    assert_eq!(
        socket(unix(None, Some("/h"))),
        Some(abs("/h/.local/state/synth/log.sock"))
    );
    assert_eq!(socket(windows(Some("/appdata"), None)), None);
}

fn user(source: &str) -> Result<Config, Error> {
    resolve(Some((source, "test")))
}

#[test]
fn a_missing_file_reads_as_none() {
    assert_eq!(
        read(Path::new("/nonexistent/synth/config.lua")).unwrap(),
        None
    );
}

#[test]
fn a_config_runs_in_the_sandbox() {
    let config = resolve(Some((
        "return { queue = rawget(_G, 'os') and 32 or 64 }",
        "test",
    )))
    .unwrap();
    assert_eq!(config.queue, 64);
}

#[test]
fn the_defaults_are_the_built_in_file() {
    let config = resolve(None).unwrap();
    assert_eq!(config.buffer_frames, None);
    assert_eq!(config.queue, 256);
    assert_eq!(config.tui.poll, Duration::from_millis(16));
    assert_eq!(config.tui.meter_hold, Duration::from_millis(560));
    assert_eq!(config.tui.meter_fall, Duration::from_millis(280));
    assert_eq!(config.tui.meter_floor_db, -60.0);
    assert_eq!(config.tui.latency_window, Duration::from_secs(5));
    assert_eq!(config.tui.latency_records, 1024);
    assert_eq!(config.tui.faults, 64);
    assert_eq!(config.input.audio.channel, 0);
    assert_eq!(config.tui.source_stream, StreamName::OutputAudio);
    assert_eq!(config.tui.source_channel, 0);
    assert_eq!(config.tui.source_tee, Duration::from_millis(100));
    assert_eq!(config.tui.scope_history, Duration::from_millis(250));
    assert_eq!(config.tui.scope_cycles, 2.0);
    assert_eq!(config.tui.scope_window, Duration::from_millis(20));
    assert_eq!(config.tui.scope_clarity, 0.9);
    assert_eq!(config.tui.scope_floor_hz, 27.5);
    assert_eq!(config.tui.scope_ceil_hz, 4186.0);
    assert_eq!(config.tui.spectrum_size, 4096);
    assert_eq!(config.tui.spectrum_floor_db, -60.0);
    assert_eq!(config.tui.spectrum_height, 50.0);
    assert_eq!(config.log.level, crate::spec::Severity::Debug);
    assert_eq!(config.log.age_hours, 24);
    assert_eq!(config.log.size_kb, 1024);
    assert!(!config.log.strict);
    assert_eq!(config.tui.latency_floor_ms, 0.01);
    assert_eq!(config.tui.latency_ceil_ms, 100.0);
    let budget = |warn, danger| Budget { warn, danger };
    assert_eq!(config.tui.input_budget, budget(1.0, 5.0));
    assert_eq!(config.tui.midi_budget, budget(1.0, 5.0));
    assert_eq!(config.tui.render_budget, budget(5.0, 10.0));
    assert_eq!(config.tui.output_budget, budget(10.0, 20.0));
    assert_eq!(config.tui.total_budget, budget(10.0, 20.0));
    assert_eq!(config.tui.fps, budget(30.0, 24.0));
}

#[test]
fn an_empty_file_is_the_defaults() {
    assert_eq!(user("return {}").unwrap(), resolve(None).unwrap());
}

/// The built-in `version`.
fn built_in() -> semver::Version {
    let lua = lua().unwrap();
    version(&super::built_in(&lua).unwrap(), "test")
        .unwrap()
        .expect("the options list names a version")
}

#[test]
fn versions_parse_and_order_as_semver() {
    let parsed = |text: &str| {
        let lua = lua().unwrap();
        let table = lua.create_table().unwrap();
        table.set(field::VERSION, text).unwrap();
        version(&table, "test").ok().flatten()
    };
    let v = |text| parsed(text).unwrap_or_else(|| panic!("{text}"));
    assert!(v("0.17.1") < v("0.18.0-beta.1"));
    assert!(v("0.18.0-beta.1") < v("0.18.0-beta.2"));
    assert!(v("0.18.0-beta.2") < v("0.18.0"));
    assert!(v("0.9.0") < v("0.10.0"));
    assert_eq!(v("1.2.3-beta.4").to_string(), "1.2.3-beta.4");
    for bad in [
        "",
        "1.2",
        "1.2.3.4",
        "01.2.3",
        "1.2.x",
        "1.2.3-rc.1",
        "1.2.3-beta",
        "1.2.3+beef3d0",
        "v1.2.3",
    ] {
        assert_eq!(parsed(bad), None, "{bad}");
    }
}

#[test]
fn a_file_without_a_version_is_out_of_date() {
    assert!(outdated_in("return {}", "test").unwrap());
}

#[test]
fn a_file_older_than_the_built_in_is_out_of_date() {
    assert!(outdated_in("return { version = '0.0.1' }", "test").unwrap());
}

#[test]
fn a_file_as_new_is_current_and_loads() {
    let current = format!("return {{ version = '{}' }}", built_in());
    assert!(!outdated_in(&current, "test").unwrap());
    let running = format!("return {{ version = '{}' }}", env!("CARGO_PKG_VERSION"));
    assert_eq!(user(&running).unwrap(), resolve(None).unwrap());
}

/// A file from a release after this one, with a field this one rejects.
const NEWER: &str = "return { version = '999.0.0', tui = { pol = 16 } }";

#[test]
fn a_file_from_a_newer_synth_fails_before_its_fields_are_checked() {
    let expected = format!(
        "config.lua is from synth 999.0.0; this is {}: run synth update",
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(chain(user(NEWER).unwrap_err()), expected);
    assert_eq!(
        outdated_in(NEWER, "test").unwrap_err().to_string(),
        expected
    );
}

#[test]
fn a_file_from_a_newer_synth_is_not_rebuilt() {
    assert!(matches!(
        rebuild_for(NEWER, "test", &unix(None, None))
            .as_ref()
            .map_err(Error::kind),
        Err(ErrorKind::ConfigNewer { .. })
    ));
}

#[test]
fn an_older_file_still_migrates() {
    let old = "return { version = '0.20.0', tui = { source = { stream = 'output' } } }";
    assert_eq!(
        user(old).unwrap().tui.source_stream,
        StreamName::OutputAudio
    );
}

#[test]
fn trim_size_kb_moves_to_log_size() {
    let old = "return { version = '0.25.0', log = { trim_size_kb = 512 } }";
    assert_eq!(user(old).unwrap().log.size_kb, 512);
}

#[test]
fn a_log_level_is_a_constant_known_by_identity() {
    let config = user(&current("log = { level = synth.log.level.error }")).unwrap();
    assert_eq!(config.log.level, crate::spec::Severity::Error);
    let error = user(&current("log = { level = 'debug' }")).unwrap_err();
    assert_eq!(
        error.to_string(),
        "config.lua: log.level is \"debug\"; must be one of synth.log.level.debug, \
         synth.log.level.info, synth.log.level.warn, synth.log.level.error"
    );
}

#[test]
fn a_bad_version_is_named() {
    let error = user("return { version = '1.2' }").unwrap_err();
    assert!(
        matches!(error.kind(), ErrorKind::ConfigVersion { name, version } if name == "test" && version == "1.2"),
        "{error}"
    );
    let error = user("return { version = 1 }").unwrap_err();
    assert!(
        format!("{error:#}").contains("version must be a string"),
        "{error:#}"
    );
}

fn rebuilt(source: &str) -> String {
    rebuild_for(source, "test", &unix(Some("/d"), None))
        .unwrap_or_else(|e| panic!("{source}: {e:#}"))
}

#[test]
fn an_empty_file_rebuilds_as_the_template() {
    assert_eq!(
        rebuilt("return {}"),
        template_for(&unix(Some("/d"), None)).unwrap()
    );
}

#[test]
fn a_rebuilt_file_loads_as_the_user_file_did() {
    let dir = abs("/c/custom").display().to_string();
    let custom_dir = format!("return {{ custom_dir = {dir:?} }}");
    for source in [
        "return { queue = 512 }",
        "return { version = '0.0.1', buffer_frames = 128 }",
        "return { tui = { meter_floor = -90, poll = 8.5 } }",
        "return { tui = { meter_latency = { render = { warn = 6 }, ceil = 50 } } }",
        "return { tui = { meter_fps = { danger = 12 } } }",
        "return { tui = { source = { channel = 2 }, spectrum = { size = 8192 } } }",
        "return { log = { level = synth.log.level.warn, size = 0, strict = true } }",
        // needs all 17 digits to read back the same
        "return { tui = { scope = { cycles = 1 / 3 } } }",
        "return { custom_dir = '~/a\\nb\\t\\\\c' }",
        "return { custom_dir = '' }",
        custom_dir.as_str(),
        "local floor = -48 return { tui = { meter_floor = floor, spectrum = { floor = floor * 2 } } }",
    ] {
        let rebuilt = rebuilt(source);
        assert!(!outdated_in(&rebuilt, "test").unwrap(), "{rebuilt}");
        assert_eq!(
            user(&rebuilt).unwrap(),
            user(source).unwrap(),
            "{source}\n{rebuilt}"
        );
    }
}

#[test]
fn a_rebuilt_file_writes_values_in_place() {
    let rebuilt = rebuilt(
        "-- mine\nreturn { queue = 512, tui = { meter_latency = { render = { warn = 6 } } } }",
    );
    assert!(!rebuilt.contains("-- mine"), "{rebuilt}");
    assert!(
        rebuilt.contains("\tqueue = 512, -- events queued"),
        "{rebuilt}"
    );
    assert!(
        rebuilt.contains(
            "\t\t\trender = { -- ms, pushed until the callback applied it\n\
             \t\t\t\twarn = 6, -- where a reading turns yellow\n\
             \t\t\t\t-- danger = 10, -- where it turns red\n\
             \t\t\t},"
        ),
        "{rebuilt}"
    );
    assert!(
        rebuilt.contains("\t-- buffer_frames = 0, -- audio callback frames"),
        "{rebuilt}"
    );
    assert!(
        rebuilt.contains(&format!("\tversion = \"{}\",", built_in())),
        "{rebuilt}"
    );
}

#[test]
fn a_rebuilt_custom_dir_is_uncommented() {
    let rebuilt = rebuilt("return { custom_dir = '~/my \"custom\"' }");
    assert!(
        rebuilt.contains("\tcustom_dir = \"~/my \\\"custom\\\"\", -- custom folder"),
        "{rebuilt}"
    );
    assert!(!rebuilt.contains("-- custom_dir ="), "{rebuilt}");
}

#[test]
fn the_template_loads_as_the_defaults() {
    let template = template_for(&unix(Some("/d"), None)).unwrap();
    assert_eq!(user(&template).unwrap(), resolve(None).unwrap());
    assert!(!outdated_in(&template, "test").unwrap());
}

#[test]
fn a_value_with_no_option_is_not_written() {
    let lua = lua().unwrap();
    let set = write::values(&lua, &lua.create_table().unwrap(), "test").unwrap();
    assert!(set.is_empty());
    let unknown = lua.load("return { tui = { pol = 16 } }").eval().unwrap();
    let set = write::values(&lua, &unknown, "test").unwrap();
    assert!(write::write(&lua, set, "test").is_err());
}

#[test]
fn a_file_that_does_not_load_is_not_rebuilt() {
    assert!(rebuild_for("return { queue = 8 }", "test", &unix(Some("/d"), None)).is_err());
}

#[test]
fn a_file_changes_only_what_it_sets() {
    let config = user("return { queue = 512, tui = { meter_floor = -90 } }").unwrap();
    let defaults = resolve(None).unwrap();

    assert_eq!(config.queue, 512);
    assert_eq!(config.tui.meter_floor_db, -90.0);
    // the rest of `tui` is merged, not replaced
    assert_eq!(config.tui.poll, defaults.tui.poll);
    assert_eq!(config.tui.meter_hold, defaults.tui.meter_hold);
    assert_eq!(config.buffer_frames, defaults.buffer_frames);
}

#[test]
fn a_nested_budget_changes_only_what_it_sets() {
    let config = user("return { tui = { meter_latency = { render = { warn = 6 } } } }").unwrap();
    let defaults = resolve(None).unwrap();
    assert_eq!(config.tui.render_budget.warn, 6.0);
    assert_eq!(
        config.tui.render_budget.danger,
        defaults.tui.render_budget.danger
    );
    assert_eq!(config.tui.latency_window, defaults.tui.latency_window);
}

#[test]
fn zero_leaves_the_buffer_to_the_platform() {
    assert_eq!(
        user("return { buffer_frames = 0 }").unwrap().buffer_frames,
        None
    );
}

#[test]
fn buffer_frames_is_read() {
    assert_eq!(
        user("return { buffer_frames = 128 }")
            .unwrap()
            .buffer_frames,
        Some(128)
    );
}

fn custom(setting: &str, xdg: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    // an absolute setting is made absolute on the host, as `var` does
    let setting = match setting.starts_with('/') {
        true => abs(setting).display().to_string(),
        false => setting.to_string(),
    };
    custom_dir(&setting, &unix(xdg, home)).unwrap()
}

#[test]
fn the_custom_folder_defaults_to_the_data_dir() {
    assert_eq!(
        custom("", Some("/d"), Some("/h")),
        Some(abs("/d/synth/custom"))
    );
    assert_eq!(
        custom("", None, Some("/h")),
        Some(abs("/h/.local/share/synth/custom"))
    );
    assert_eq!(custom("", Some("d"), None), None);
}

#[test]
fn the_template_names_the_default_custom_folder() {
    // joined as the code joins it, so Windows gets its own separators
    let dir = abs("/d").join("synth").join("custom");
    let dir = dir.display().to_string();
    let written = template_for(&unix(Some("/d"), None)).unwrap();
    assert!(written.contains(&format!("-- custom_dir = [[{dir}]]")));
    assert!(!written.contains(DEFAULT_CUSTOM_DIR));

    let written = template_for(&unix(None, None)).unwrap();
    assert!(!written.contains("-- custom_dir ="));
}

#[test]
fn the_custom_folder_takes_absolute_and_home_paths() {
    assert_eq!(
        custom("/music/synth", None, Some("/h")),
        Some(abs("/music/synth"))
    );
    assert_eq!(custom("~/music", None, Some("/h")), Some(abs("/h/music")));
}

#[test]
fn windows_uses_appdata_for_config_and_custom() {
    let dirs = windows(Some("/appdata"), Some("/users/me"));
    assert_eq!(
        dirs.config().map(|dir| under(dir, &FILE)),
        Some(abs("/appdata/synth/config.lua"))
    );
    assert_eq!(
        custom_dir("", &dirs).unwrap(),
        Some(abs("/appdata/synth/custom"))
    );
    // with no HOME, ~/ is the user profile
    assert_eq!(
        custom_dir("~/music", &dirs).unwrap(),
        Some(abs("/users/me/music"))
    );
}

#[test]
fn xdg_wins_on_windows_too() {
    let dirs = Dirs {
        xdg_config: Some(var("/x/config")),
        xdg_data: Some(var("/x/data")),
        ..windows(Some("/appdata"), None)
    };
    assert_eq!(dirs.config(), Some(abs("/x/config")));
    assert_eq!(dirs.data(), Some(abs("/x/data")));
}

#[test]
fn userprofile_stands_in_for_home_only_on_windows() {
    let unix = Dirs {
        userprofile: Some(var("/users/me")),
        ..unix(None, None)
    };
    assert_eq!(unix.home(), None);
}

#[test]
fn a_relative_custom_folder_is_named() {
    let error = custom_dir("music", &unix(None, Some("/h"))).unwrap_err();
    assert!(
        matches!(error.kind(), ErrorKind::CustomDirRelative { setting } if setting == "music"),
        "{error}"
    );
    let error = custom_dir("~/music", &unix(None, None)).unwrap_err();
    assert!(
        matches!(error.kind(), ErrorKind::CustomDirNoHome),
        "{error}"
    );
}

#[test]
fn a_bad_value_is_named() {
    for (source, expected) in [
        ("return { buffer_frames = -1 }", "buffer_frames is -1"),
        (
            "return { buffer_frames = 2.5 }",
            "buffer_frames must be a whole number",
        ),
        (
            "return { buffer_frames = '256' }",
            "buffer_frames must be a whole number",
        ),
        (
            "return { bufer_frames = 256 }",
            "unknown field `bufer_frames`",
        ),
        ("return { queue = 8 }", "queue is 8; must be at least 16"),
        ("return { custom_dir = 5 }", "custom_dir must be a string"),
        ("return { tui = 16 }", "tui must be a table"),
        (
            "return { tui = { poll = 0 } }",
            "config.lua: tui.poll is 0; must be 1 to 1000",
        ),
        (
            "return { tui = { meter_fall = 0 } }",
            "meter_fall is 0; must be above 0",
        ),
        (
            "return { tui = { meter_floor = 0 } }",
            "meter_floor is 0; must be below 0",
        ),
        (
            "return { tui = { meter_latency = { window = 0 } } }",
            "config.lua: tui.meter_latency.window is 0; must be above 0",
        ),
        (
            "return { tui = { meter_latency = { records = 0 } } }",
            "config.lua: tui.meter_latency.records is 0; must be 1 to 65536",
        ),
        (
            "return { log = { size = -1 } }",
            "config.lua: log.size is -1; must be 0 to 1048576",
        ),
        (
            "return { log = { strict = 1 } }",
            "config.lua: log.strict must be true or false, got 1",
        ),
        (
            "return { tui = { faults = 0 } }",
            "config.lua: tui.faults is 0; must be 1 to 65536",
        ),
        (
            "return { tui = { source = { stream = 'mic' } } }",
            "config.lua: tui.source.stream is \"mic\"; must be one of synth.input.audio, synth.output.audio",
        ),
        (
            "return { input = { audio = { channel = 65 } } }",
            "config.lua: input.audio.channel is 65; must be 0 to 64",
        ),
        (
            "return { input = { audio = 1 } }",
            "audio must be a table",
        ),
        (
            "return { tui = { source = { channel = -1 } } }",
            "config.lua: tui.source.channel is -1; must be 0 to 64",
        ),
        (
            "return { tui = { source = { tee = 0 } } }",
            "config.lua: tui.source.tee is 0; must be 1 to 10000",
        ),
        (
            "return { tui = { scope = { cycles = 0 } } }",
            "config.lua: tui.scope.cycles is 0; must be 0.25 to 64",
        ),
        (
            "return { tui = { scope = { history = 0 } } }",
            "config.lua: tui.scope.history is 0; must be 1 to 10000",
        ),
        (
            "return { tui = { scope = { window = 0 } } }",
            "config.lua: tui.scope.window is 0; must be 1 to 10000",
        ),
        (
            "return { tui = { scope = { clarity = 2 } } }",
            "config.lua: tui.scope.clarity is 2; must be 0 to 1",
        ),
        (
            "return { tui = { scope = { floor = 0 } } }",
            "config.lua: tui.scope.floor is 0; must be 1 to 20000",
        ),
        (
            "return { tui = { scope = { floor = 500, ceil = 400 } } }",
            "config.lua: tui.scope: `floor` is 500, `ceil` is 400; `floor` must be below `ceil`",
        ),
        (
            "return { tui = { spectrum = { size = 128 } } }",
            "config.lua: tui.spectrum.size is 128; must be 256 to 32768",
        ),
        (
            "return { tui = { spectrum = { size = 3000 } } }",
            "config.lua: tui.spectrum.size is 3000; must be a power of two",
        ),
        (
            "return { tui = { spectrum = { floor = 0 } } }",
            "config.lua: tui.spectrum.floor is 0; must be below 0",
        ),
        (
            "return { tui = { spectrum = { height = 100 } } }",
            "config.lua: tui.spectrum.height is 100; must be 1 to 99",
        ),
        (
            "return { tui = { meter_latency = { records = 1.5 } } }",
            "records must be a whole number",
        ),
        (
            "return { tui = { meter_latency = { floor = 0 } } }",
            "floor is 0; must be above 0",
        ),
        (
            "return { tui = { meter_latency = { floor = 100 } } }",
            "config.lua: tui.meter_latency: `floor` is 100, `ceil` is 100; `floor` must be below `ceil`",
        ),
        (
            "return { tui = { meter_latency = { render = { warn = 10 } } } }",
            "config.lua: tui.meter_latency.render: `warn` is 10, `danger` is 10; `warn` must be below `danger`",
        ),
        (
            "return { tui = { meter_latency = { input = { wran = 1 } } } }",
            "config.lua: tui.meter_latency.input: unknown field `wran`",
        ),
        (
            "return { tui = { meter_fps = { danger = 30 } } }",
            "config.lua: tui.meter_fps: `danger` is 30, `warn` is 30; `danger` must be below `warn`",
        ),
        (
            "return { tui = { meter_latency = { windw = 1 } } }",
            "unknown field `windw`",
        ),
        ("return { tui = { pol = 16 } }", "unknown field `pol`"),
        ("return 256", "must return a table, got integer"),
    ] {
        let error = chain(user(source).expect_err(source));
        assert!(error.contains(expected), "{source}: {error}");
    }
}

#[test]
fn a_config_that_does_not_run_is_matched_by_variant() {
    let error = user("return {").unwrap_err();
    assert!(
        matches!(error.kind(), ErrorKind::Run { name, .. } if name == "test"),
        "{error}"
    );
    let error = user("return 256").unwrap_err();
    assert!(
        matches!(error.kind(), ErrorKind::ReturnNotATable { got: "integer" })
            && error.path() == [PathSegment::Field("test".to_string())],
        "{error}"
    );
}

#[test]
fn input_audio_is_a_source_and_its_meter_takes_a_channel() {
    let config =
        user(
        "return { input = { audio = { channel = 2 } }, tui = { source = { stream = synth.input.audio } } }",
    )
            .unwrap();
    assert_eq!(config.input.audio.channel, 2);
    assert_eq!(config.tui.source_stream, StreamName::InputAudio);
}

fn definitions() -> String {
    write::meta(&lua().unwrap()).unwrap()
}

#[test]
fn the_definitions_name_each_class_for_its_path_after_its_fields() {
    let meta = definitions();
    assert!(meta.starts_with("---@meta\n"), "{meta}");
    assert!(!meta.contains("class = "), "{meta}");
    let at = |line: &str| meta.find(line).unwrap_or_else(|| panic!("{line}\n{meta}"));
    assert!(at("---@class synth.ConfigTui\n") < at("---@class synth.Config\n"));
    assert!(at("---@class synth.ConfigTuiSource\n") < at("---@class synth.ConfigTui\n"));
    at("---@class synth.ConfigInputAudio\n");
    at("---@field render? synth.ConfigTuiMeterLatencyRender ms, pushed until the callback applied it\n");
    at("---@field queue? integer events queued from input.* for the audio thread\n");
    at("---@field stream? synth.input.audio|synth.output.audio scope stream at start\n");
    at("---@field meter_fps? synth.ConfigTuiMeterFps frames per second; the view warns below these\n");
    at("---@field tui? synth.ConfigTui\n");
    let template = template_for(&unix(Some("/d"), None)).unwrap();
    assert!(template.contains("\n---@type synth.Config\nreturn {\n"));
}

/// An empty folder for one test.
fn scratch(test: &str) -> TempDir {
    let dir = TempDir::new(&format!("config-{test}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_definitions_install_to_the_data_dir() {
    let dir = scratch("install");
    let dirs = unix(Some(dir.to_str().unwrap()), None);
    let folder = install_definitions_in(&dirs).unwrap().unwrap();
    assert_eq!(folder, dir.join("synth").join("meta"));
    let installed = std::fs::read_to_string(folder.join("config.lua")).unwrap();
    assert_eq!(installed, definitions());
    assert_eq!(install_definitions_in(&unix(None, None)).unwrap(), None);
    assert_eq!(
        windows(Some("/a"), None)
            .data()
            .map(|dir| under(dir, &META)),
        Some(abs("/a/synth/meta"))
    );
    assert_eq!(
        unix(None, Some("/h")).data().map(|dir| under(dir, &META)),
        Some(abs("/h/.local/share/synth/meta"))
    );
}

/// `.luarc.json` holding `source`, or none, against the folder `/d/meta`.
fn luarc_of(test: &str, source: Option<&str>) -> Luarc {
    let dir = scratch(test);
    let path = dir.join(".luarc.json");
    if let Some(source) = source {
        std::fs::write(&path, source).unwrap();
    }
    luarc(&path, &abs("/d/meta")).unwrap()
}

fn settings(source: &str) -> serde_json::Value {
    serde_json::from_str(source).unwrap()
}

#[test]
fn a_missing_luarc_gets_the_runtime_and_the_folder() {
    let Luarc::Missing(source) = luarc_of("luarc-missing", None) else {
        panic!("not missing");
    };
    let json = settings(&source);
    assert_eq!(json["runtime.version"], "LuaJIT");
    assert_eq!(json["runtime.path"], settings(r#"["?.lua", "?/init.lua"]"#));
    let folder = abs("/d/meta").display().to_string();
    assert_eq!(json["workspace.library"], serde_json::json!([folder]));
}

#[test]
fn a_luarc_without_the_folder_gains_only_that_entry() {
    let folder = abs("/d/meta").display().to_string();
    for (source, library) in [
        (
            r#"{"runtime.version": "Lua 5.4", "workspace.library": ["/x"]}"#,
            "/workspace.library",
        ),
        (r#"{"runtime.version": "Lua 5.4"}"#, "/workspace.library"),
        (
            r#"{"runtime.version": "Lua 5.4", "workspace": {"library": ["/x"], "a": 1}}"#,
            "/workspace/library",
        ),
    ] {
        let Luarc::Lacks(added) = luarc_of("luarc-lacks", Some(source)) else {
            panic!("{source}: not lacking");
        };
        let (mut before, after) = (settings(source), settings(&added));
        match before.pointer_mut(library) {
            Some(serde_json::Value::Array(entries)) => entries.push(folder.clone().into()),
            _ => before[&library[1..]] = serde_json::json!([folder]),
        }
        assert_eq!(after, before, "{source}");
    }
}

#[test]
fn a_luarc_naming_the_folder_is_left() {
    let folder = serde_json::Value::String(abs("/d/meta/").display().to_string());
    for source in [
        format!(r#"{{"workspace.library": [{folder}]}}"#),
        format!(r#"{{"workspace": {{"library": ["/x", {folder}]}}}}"#),
    ] {
        assert_eq!(
            luarc_of("luarc-loads", Some(&source)),
            Luarc::Loads,
            "{source}"
        );
    }
}

#[test]
fn a_luarc_that_is_not_settings_is_an_error() {
    let dir = scratch("luarc-bad");
    let path = dir.join(".luarc.json");
    for source in ["{", "[]", r#"{"workspace.library": "/x"}"#] {
        std::fs::write(&path, source).unwrap();
        let error = luarc(&path, &abs("/d/meta")).unwrap_err();
        assert!(
            matches!(
                error.kind(),
                ErrorKind::Json { .. } | ErrorKind::Luarc { .. }
            ),
            "{source}: {error}"
        );
    }
}

#[test]
fn the_library_line_is_json() {
    let line = library_line(&abs("/d/meta"));
    let json = settings(&format!("{{{line}}}"));
    let folder = abs("/d/meta").display().to_string();
    assert_eq!(json["workspace.library"], serde_json::json!([folder]));
}

#[test]
fn a_config_sees_synth_as_a_global() {
    let source = "return { queue = synth.scene and 32 or 64 }";
    assert_eq!(resolve(Some((source, "test"))).unwrap().queue, 32);
}

/// `source`, of this release, in a file.
fn current(source: &str) -> String {
    format!(
        "return {{ version = '{}', {source} }}",
        env!("CARGO_PKG_VERSION")
    )
}

/// `error` with every cause, as the command line prints it.
fn chain(error: Error) -> String {
    format!("{:#}", anyhow::Error::new(error))
}

#[test]
fn an_unknown_stream_names_the_streams() {
    let error = user(&current("tui = { source = { stream = 'output' } }")).unwrap_err();
    assert_eq!(
        error.to_string(),
        "config.lua: tui.source.stream is \"output\"; must be one of synth.input.audio, synth.output.audio"
    );
}

#[test]
fn an_old_output_stream_loads_as_output_audio() {
    let dir = scratch("old-stream");
    std::fs::create_dir_all(dir.join("synth")).unwrap();
    let old = "return { tui = { source = { stream = 'output', channel = 1 } } }";
    std::fs::write(dir.join("synth").join("config.lua"), old).unwrap();
    let config = config_in(&unix(Some(dir.to_str().unwrap()), None)).unwrap();
    assert_eq!(config.tui.source_stream, StreamName::OutputAudio);
    assert_eq!(config.tui.source_channel, 1);
}

#[test]
fn an_old_file_that_still_fails_says_it_is_out_of_date() {
    let error = user("return { tui = { source = { stream = 'nope' } } }").unwrap_err();
    assert_eq!(
        chain(error),
        "test is out of date; `synth config` rebuilds it: config.lua: \
         tui.source.stream is \"nope\"; must be one of synth.input.audio, synth.output.audio"
    );
    let error = user(&current("tui = { source = { stream = 'nope' } }")).unwrap_err();
    assert!(!chain(error).contains("out of date"));
}

#[test]
fn an_old_output_stream_rebuilds_as_output_audio_and_loads() {
    let old = "return { tui = { source = { stream = 'output', channel = 1 } } }";
    let rebuilt = rebuilt(old);
    assert!(
        rebuilt.contains("\tstream = synth.output.audio, -- "),
        "{rebuilt}"
    );
    let config = resolve(Some((&rebuilt, "test"))).unwrap();
    assert_eq!(config.tui.source_stream, StreamName::OutputAudio);
    assert_eq!(config.tui.source_channel, 1);
}

/// `source`'s table after `list`'s changes since `since`, as Lua sees it,
/// read back through `get`, a chunk given the table as `...`.
fn migrated(list: &str, source: &str, since: Option<&str>, get: &str) -> String {
    let lua = lua().unwrap();
    let list: mlua::Table = lua.load(list).eval().unwrap();
    let table: mlua::Table = lua.load(source).eval().unwrap();
    let since = since.map(|since| semver::Version::parse(since).unwrap());
    migrate::apply(&lua, &list, &table, since.as_ref()).unwrap();
    lua.load(get).call::<String>(table).unwrap()
}

/// The stream as text: a constant by its path.
const STREAM: &str = r#"local t = ...
local s = t.tui.source.stream
local meta = type(s) == "table" and getmetatable(s)
return meta and meta.constant or tostring(s)"#;

/// `source`'s stream after the built-in changes since `since`.
fn built_in_migrated(source: &str, since: Option<&semver::Version>) -> String {
    let lua = lua().unwrap();
    let list = migrate::list(&lua).unwrap();
    let table: mlua::Table = lua.load(source).eval().unwrap();
    migrate::apply(&lua, &list, &table, since).unwrap();
    lua.load(STREAM).call::<String>(table).unwrap()
}

#[test]
fn the_old_stream_strings_become_constants() {
    for (old, constant) in [
        ("output", "synth.output.audio"),
        ("capture", "synth.input.audio"),
    ] {
        let source = format!("return {{ tui = {{ source = {{ stream = '{old}' }} }} }}");
        assert_eq!(built_in_migrated(&source, None), constant);
    }
}

#[test]
fn a_constant_is_known_by_identity_not_by_shape() {
    let error = user(&current("tui = { source = { stream = {} } }")).unwrap_err();
    assert_eq!(
        error.to_string(),
        "config.lua: tui.source.stream is a table; must be one of synth.input.audio, synth.output.audio"
    );
    let config = user(&current(
        "tui = { source = { stream = synth.input.audio } }",
    ))
    .unwrap();
    assert_eq!(config.tui.source_stream, StreamName::InputAudio);
}

#[test]
fn a_current_file_is_untouched() {
    let source = "return { tui = { source = { stream = 'output' } } }";
    assert_eq!(built_in_migrated(source, Some(&built_in())), "output");
}

const STACKED: &str = r#"return {
    { "0.21.0", { { rename = "tui.source.stream", from = "output", to = "output.audio" } } },
    { "0.22.0", {
        { rename = "tui.source.stream", from = "output.audio", to = "out" },
        { move = "tui.source.stream", to = "tui.scope.stream" },
    } },
}"#;

const MOVED: &str = "local t = ... return tostring(t.tui.source.stream) .. ' ' .. tostring(t.tui.scope and t.tui.scope.stream)";

#[test]
fn later_entries_stack_on_earlier_ones() {
    let old = "return { tui = { source = { stream = 'output' } } }";
    assert_eq!(migrated(STACKED, old, None, MOVED), "nil out");
    let mid = "return { tui = { source = { stream = 'output.audio' } } }";
    assert_eq!(migrated(STACKED, mid, Some("0.21.0"), MOVED), "nil out");
    assert_eq!(
        migrated(STACKED, mid, Some("0.22.0"), MOVED),
        "output.audio nil"
    );
}

#[test]
fn a_rename_leaves_other_values_and_missing_options_alone() {
    let other = "return { tui = { source = { stream = 'mic' } } }";
    assert_eq!(built_in_migrated(other, None), "mic");
    let get = "local t = ... return tostring(t.tui)";
    assert_eq!(migrated(STACKED, "return {}", None, get), "nil");
}

#[test]
fn the_built_in_changes_are_in_order_and_released_by_the_options() {
    let lua = lua().unwrap();
    let list = migrate::list(&lua).unwrap();
    let mut last: Option<semver::Version> = None;
    for release in list.sequence_values::<mlua::Table>() {
        let text: String = release.unwrap().get(1).unwrap();
        let version = semver::Version::parse(&text).unwrap();
        assert!(last.as_ref().is_none_or(|last| *last < version), "{text}");
        assert!(version <= built_in(), "{text}");
        last = Some(version);
    }
    assert!(last.is_some());
}

#[test]
fn folders_are_synth_under_each_directory() {
    let dirs = Dirs {
        xdg_config: Some(var("/c")),
        xdg_data: Some(var("/d")),
        xdg_state: Some(var("/s")),
        xdg_runtime: Some(var("/r")),
        ..unix(None, Some("/h"))
    };
    assert_eq!(
        folders_in(&dirs),
        ["/c/synth", "/d/synth", "/s/synth", "/r/synth"].map(abs)
    );
    assert_eq!(
        folders_in(&unix(None, Some("/h"))),
        [
            "/h/.config/synth",
            "/h/.local/share/synth",
            "/h/.local/state/synth"
        ]
        .map(abs),
        "the runtime folder falls back to the state one, named once"
    );
    assert_eq!(
        folders_in(&windows(Some("/appdata"), None)),
        [abs("/appdata/synth")]
    );
    assert!(folders_in(&unix(None, None)).is_empty());
}

#[test]
fn the_custom_definitions_install_beside_configs() {
    let dir = scratch("install-custom");
    let custom = dir.join("custom");
    super::super::starters::write(&custom).unwrap();
    let devices = custom.join("devices");
    std::fs::create_dir_all(devices.join("kit")).unwrap();
    std::fs::write(devices.join("arturia-keystep-32.lua"), "return {}").unwrap();
    std::fs::write(devices.join("kit").join("init.lua"), "return {}").unwrap();
    // not a name a scene can reach
    std::fs::write(devices.join("a.b.lua"), "return {}").unwrap();
    let instruments = custom.join("instruments");
    std::fs::write(instruments.join("broken.lua"), "error('no')").unwrap();
    std::fs::write(instruments.join("plain.lua"), "return {}").unwrap();
    std::fs::write(
        instruments.join("pluck.lua"),
        "return function() return synth.instrument({}) end",
    )
    .unwrap();
    let dirs = unix(Some(dir.to_str().unwrap()), None);
    let folder = install_custom_definitions_in(&dirs, &custom)
        .unwrap()
        .unwrap();
    assert_eq!(folder, dir.join("synth").join("meta"));
    let installed = std::fs::read_to_string(folder.join(META_CUSTOM)).unwrap();
    assert!(installed.starts_with("---@meta\n"), "{installed}");
    let expected = [
        "---@class synth.custom.devices\n\
         local devices = {}\n\
         ---@type synth.Device\n\
         devices[\"arturia-keystep-32\"] = require(\"devices.arturia-keystep-32\")\n\
         ---@type synth.Device\n\
         devices.kit = require(\"devices.kit\")\n\n",
        // a file that fails to load, or returns no constructed value, is
        // any; a factory is typed by its own signature
        "---@class synth.custom.instruments\n\
         local instruments = {}\n\
         ---@type any\n\
         instruments.broken = require(\"instruments.broken\")\n\
         ---@type synth.Instrument\n\
         instruments.lead = require(\"instruments.lead\")\n\
         ---@type any\n\
         instruments.plain = require(\"instruments.plain\")\n\
         instruments.pluck = require(\"instruments.pluck\")\n\n",
        "---@type synth.Keyboard\nkeyboards.qwerty",
        "---@type synth.Tuning\ntunings.a440_12tet",
        "local patterns = {}\npatterns.lick",
        "---@type synth.Filter\neffects.lowpass",
    ];
    for part in expected {
        assert!(installed.contains(part), "{part}\nin\n{installed}");
    }
    assert_eq!(
        install_custom_definitions_in(&unix(None, None), &custom).unwrap(),
        None
    );
}
