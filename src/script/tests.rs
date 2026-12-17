use crate::spec::{DiagnosticKind, Instrument, Key};

use super::bake::{inspect, rising_zero};
use super::*;
use std::path::Path;

mod envelope;
mod errors;
mod filters;
mod fixtures;
mod keyboard;
mod live;
mod loader;
mod logging;
mod modules;
mod osc;
mod sandboxed;
mod sequence;
mod shapes;
mod tuning;

/// A scratch folder, removed on drop so a panicking test cleans up too.
pub(crate) struct TempDir(tempfile::TempDir);

impl TempDir {
    pub(crate) fn new(name: &str) -> Self {
        Self(scratch(name))
    }
}

/// Named `synth-{name}-*` so leftovers from a killed run stay recognisable.
pub(crate) fn scratch(name: &str) -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix(&format!("synth-{name}-"))
        .tempdir()
        .unwrap()
}

impl std::ops::Deref for TempDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        self.0.path()
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        self.0.path()
    }
}

/// Loads a scene whose keyboard is `keyboard`, a Lua expression.
pub(crate) fn with_keyboard(keyboard: &str) -> Result<Scene, Error> {
    let source = format!(
        r#"
        return synth.scene({{
            input = {{ {keyboard} }},
        }})
        "#
    );
    load_source(&source, "test", 48000)
}

/// The built-in many-instruments threshold.
fn warn() -> usize {
    config_defaults().instruments_warn
}

/// A scene in `tests/lua/loader/{case}/`, the folder its modules sit in.
fn fixture(case: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/lua/loader")
        .join(case)
        .join("song.lua")
}

/// The `.lua` files in `tests/lua/{folder}/`, sorted.
fn lua_files(folder: &str) -> Vec<std::path::PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/lua")
        .join(folder);
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "lua"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no cases in {}", dir.display());
    files
}

/// The Lua in `tests/lua/cases/{name}.lua`.
pub(crate) fn case(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/lua/cases")
        .join(format!("{name}.lua"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// A Debug form, `Name { a: 1, b: "x" }` or `Name(inner)`, as its name,
/// whether it is a tuple, and its top-level entries.
pub(crate) fn debug_parts(debug: &str) -> (&str, bool, Vec<&str>) {
    let end = debug
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(debug.len());
    let (name, rest) = debug.split_at(end);
    let rest = rest.trim();
    let (tuple, body) = match (rest.strip_prefix('{'), rest.strip_prefix('(')) {
        (Some(body), _) => (false, body.strip_suffix('}')),
        (_, Some(body)) => (true, body.strip_suffix(')')),
        _ => (false, None),
    };
    let Some(body) = body else {
        return (name, false, Vec::new());
    };
    let mut parts = Vec::new();
    let (mut depth, mut quote, mut escaped, mut start) = (0, None, false, 0);
    for (i, c) in body.char_indices() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == open {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '{' | '[' | '(' => depth += 1,
            '}' | ']' | ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(body[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(body[start..].trim());
    parts.retain(|part| !part.is_empty());
    (name, tuple, parts)
}

/// Whether the Debug form `debug` matches `pattern`, a Debug form in
/// which `..` stands for the entries it leaves out, at any depth.
pub(crate) fn matches_debug(debug: &str, pattern: &str) -> bool {
    if debug == pattern {
        return true;
    }
    let (name, tuple, got) = debug_parts(debug);
    let (want_name, want_tuple, mut wanted) = debug_parts(pattern);
    if name != want_name || tuple != want_tuple || got.is_empty() {
        return false;
    }
    let open = wanted.contains(&"..");
    wanted.retain(|entry| *entry != "..");
    let value = |entry: &str| -> (String, String) {
        match entry.split_once(": ") {
            Some((key, value)) if !tuple => (key.to_string(), value.to_string()),
            _ => (String::new(), entry.to_string()),
        }
    };
    let found = |want: &&str| {
        let (key, want) = value(want);
        got.iter()
            .map(|entry| value(entry))
            .any(|(k, v)| k == key && matches_debug(&v, &want))
    };
    wanted.iter().all(found) && (open || wanted.len() == got.len())
}

fn one_instrument(attack_ms: u32, rate: u32) -> Scene {
    let source = format!(
        r#"
        local a = synth.instrument({{
            oscillator = synth.osc({{ waveforms = {{ synth.wave.triangle }} }}),
            envelope = synth.envelope({{
                attack = {attack_ms}, decay = 120,
                sustain = 0.7, release = 250,
            }}),
        }})
        return synth.scene({{
            play = {{ synth.sequence({{ steps = {{ a:note(60) }} }}) }},
        }})
        "#
    );
    load_source(&source, "test", rate).unwrap()
}

// `body` may play the instruments `a` and `b`.
fn arranged(body: &str) -> Scene {
    let source = format!(
        r#"
        local a, b = synth.instrument({{}}), synth.instrument({{}})
        return synth.scene({{
            bpm = 60,
            play = {{ synth.sequence({{
                {body}
            }}) }},
        }})
        "#
    );
    load_source(&source, "test", 48000).unwrap()
}
