//! The `.luarc.json` beside `config.lua`: its `workspace.library` names
//! the folder holding synth's definition file.

use std::path::Path;

use serde_json::Value;

use super::Error;

/// The LuaJIT runtime settings a new file starts from.
const RUNTIME: &str = include_str!("../../../lua/custom/.luarc.json");
const LIBRARY: &str = "workspace.library";

/// What `.luarc.json` holds, and what to write to it.
#[derive(Debug, PartialEq)]
pub enum Luarc {
    /// no file: the one to write
    Missing(String),
    /// names the folder already
    Loads,
    /// does not name the folder: the file with it added
    Lacks(String),
}

/// The file at `path`, against `folder`.
pub fn luarc(path: &Path, folder: &Path) -> Result<Luarc, Error> {
    let name = path.display().to_string();
    match std::fs::read_to_string(path) {
        Ok(source) => Ok(add(&source, folder, &name)?.map_or(Luarc::Loads, Luarc::Lacks)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let source = add(RUNTIME, folder, &name)?.ok_or(Error::Luarc { name })?;
            Ok(Luarc::Missing(source))
        }
        Err(error) => Err(Error::io("reading", path, error)),
    }
}

/// The setting that loads `folder`, as a line of JSON to add by hand.
pub fn library_line(folder: &Path) -> String {
    let folder = Value::String(folder.display().to_string());
    format!("\"{LIBRARY}\": [{folder}]")
}

/// `source` with `folder` added to its library, every other setting kept;
/// `None` when it names `folder` already. The nested form,
/// `"workspace": { "library": [...] }`, is added to where it is used.
fn add(source: &str, folder: &Path, name: &str) -> Result<Option<String>, Error> {
    let json = |source| Error::Json {
        name: name.to_string(),
        source: std::sync::Arc::new(source),
    };
    let mut root: Value = serde_json::from_str(source).map_err(json)?;
    let Value::Object(settings) = &mut root else {
        return Err(Error::Luarc {
            name: name.to_string(),
        });
    };
    let nested = settings
        .get("workspace")
        .and_then(|workspace| workspace.get("library"))
        .is_some();
    let library = match nested {
        true => &mut settings["workspace"]["library"],
        false => settings
            .entry(LIBRARY)
            .or_insert_with(|| Value::Array(Vec::new())),
    };
    let Value::Array(entries) = library else {
        return Err(Error::Luarc {
            name: name.to_string(),
        });
    };
    if entries.iter().any(|entry| {
        entry
            .as_str()
            .is_some_and(|entry| Path::new(entry) == folder)
    }) {
        return Ok(None);
    }
    entries.push(Value::String(folder.display().to_string()));
    let mut out = serde_json::to_string_pretty(&root).map_err(json)?;
    out.push('\n');
    Ok(Some(out))
}
