//! `config.lua` written from the ordered list of options in
//! `lua/config/options.lua`: each setting the user set live, every other
//! one commented out with its default and comment. The LuaLS definition
//! file comes from the same list.

use std::collections::BTreeMap;

use super::{field, Error, DEFAULT_CUSTOM_DIR};

/// Every option, in the order the file presents them.
const OPTIONS: &str = include_str!("../../../lua/config/options.lua");
pub(super) const OPTIONS_NAME: &str = "config/options.lua (built in)";

/// The class `config.lua` returns, as the definition file names it.
const CLASS: &str = "synth.Config";

/// The definition file's first lines. It is installed over on every run.
#[cfg(test)]
const META_HEADER: [&str; 2] = [
    "---@meta",
    "-- The fields of config.lua, for the language server. synth rewrites this file.",
];

const HEADER: [&str; 2] = [
    "-- Optional settings for this machine, evaluated when program starts.",
    "-- Uncomment a line to change it; a commented line shows the default.",
];

/// A string or number as Lua source: `%q` for a string, and for a number
/// the fewest digits that read back to it. The schema has already
/// rejected anything else, and any number that is not finite.
const LITERAL: &str = r#"
local value = ...
if type(value) == "string" then
	return string.format("%q", value)
end
if type(value) == "number" then
	for digits = 15, 17 do
		local text = string.format("%." .. digits .. "g", value)
		if tonumber(text) == value then
			return text
		end
	end
end
"#;

/// What a user's file sets: literals, and tables of them.
#[derive(Debug, PartialEq)]
pub(super) enum Set {
    Literal(String),
    Table(BTreeMap<String, Set>),
}

/// The options list, run in `lua`.
pub(super) fn options(lua: &mlua::Lua) -> Result<mlua::Table, Error> {
    super::super::sandbox::chunk(lua, OPTIONS, OPTIONS_NAME)
        .and_then(mlua::chunk::Chunk::eval)
        .map_err(|source| Error::Run {
            name: OPTIONS_NAME.to_string(),
            source: super::super::error::trimmed(source),
        })
}

/// Each option set to its default, nested as `config.lua` nests them.
pub(super) fn defaults(lua: &mlua::Lua, options: &mlua::Table) -> mlua::Result<mlua::Table> {
    let table = lua.create_table()?;
    for option in options.sequence_values::<mlua::Table>() {
        let option = option?;
        let key: String = option.get(1)?;
        match option.get::<mlua::Value>(2)? {
            mlua::Value::Table(inner) => table.set(key, defaults(lua, &inner)?)?,
            default => table.set(key, default)?,
        }
    }
    Ok(table)
}

/// Everything `table` sets, as literals written by `lua`. `name` names the
/// file in errors.
pub(super) fn values(
    lua: &mlua::Lua,
    table: &mlua::Table,
    name: &str,
) -> Result<BTreeMap<String, Set>, Error> {
    collect(&literal(lua)?, table, name)
}

fn literal(lua: &mlua::Lua) -> mlua::Result<mlua::Function> {
    lua.load(LITERAL).set_name("literal").into_function()
}

fn refused(name: &str) -> Error {
    Error::ConfigRebuild {
        name: name.to_string(),
    }
}

fn collect(
    literal: &mlua::Function,
    table: &mlua::Table,
    name: &str,
) -> Result<BTreeMap<String, Set>, Error> {
    let mut set = BTreeMap::new();
    for pair in table.pairs::<mlua::Value, mlua::Value>() {
        let (key, value) = pair?;
        // the schema ignores array entries, and so does loading
        let Some(key) = key.as_string().and_then(|s| s.to_str().ok()) else {
            continue;
        };
        let value = match value {
            mlua::Value::Table(inner) => Set::Table(collect(literal, &inner, name)?),
            other => Set::Literal(written(literal, other, name)?),
        };
        set.insert(key.to_string(), value);
    }
    Ok(set)
}

fn written(literal: &mlua::Function, value: mlua::Value, name: &str) -> Result<String, Error> {
    let text: Option<mlua::LuaString> = literal.call(value)?;
    Ok(text.ok_or_else(|| refused(name))?.to_str()?.to_string())
}

/// `config.lua` with `set` live and every other option commented out at
/// its default, lines ending in `eol`. `version` is always live, at the
/// built-in release. A value with no option to hold it fails, naming
/// `name`.
pub(super) fn write(
    lua: &mlua::Lua,
    set: BTreeMap<String, Set>,
    eol: &str,
    name: &str,
) -> Result<String, Error> {
    let mut out = String::new();
    for line in HEADER {
        out.push_str(line);
        out.push_str(eol);
    }
    out.push_str(&format!("---@type {CLASS}{eol}"));
    out.push_str("return {");
    out.push_str(eol);
    let literal = literal(lua)?;
    block(&mut out, &literal, &options(lua)?, set, 1, eol, name)?;
    out.push('}');
    out.push_str(eol);
    Ok(out)
}

/// The LuaLS definition file: a `---@class` per table of options, each
/// option a `---@field` with its comment, lines ending in `eol`. Only
/// `mise run config:generate` writes it; synth installs the checked-in copy.
#[cfg(test)]
pub(super) fn meta(lua: &mlua::Lua, eol: &str) -> Result<String, Error> {
    let mut classes = Vec::new();
    class(&options(lua)?, CLASS, &mut classes)?;
    let mut out = String::new();
    for line in META_HEADER {
        out.push_str(line);
        out.push_str(eol);
    }
    for (name, fields) in classes {
        out.push_str(&format!("{eol}---@class {name}{eol}"));
        for field in fields {
            out.push_str(&field);
            out.push_str(eol);
        }
    }
    Ok(out)
}

/// Appends `name`'s class to `classes` after the classes its fields name.
/// A class several tables share is written once.
#[cfg(test)]
fn class(
    options: &mlua::Table,
    name: &str,
    classes: &mut Vec<(String, Vec<String>)>,
) -> mlua::Result<()> {
    if classes.iter().any(|(written, _)| written == name) {
        return Ok(());
    }
    let mut fields = Vec::new();
    for option in options.sequence_values::<mlua::Table>() {
        let option = option?;
        let key: String = option.get(1)?;
        let (kind, comment) = match option.get::<mlua::Value>(2)? {
            mlua::Value::Table(inner) => {
                let kind: String = option.get("class")?;
                class(&inner, &kind, classes)?;
                (kind, option.get::<Option<String>>("comment")?)
            }
            _ => (option.get(3)?, Some(option.get(4)?)),
        };
        let comment = comment.map(|c| format!(" {c}")).unwrap_or_default();
        fields.push(format!("---@field {key}? {kind}{comment}"));
    }
    classes.push((name.to_string(), fields));
    Ok(())
}

fn block(
    out: &mut String,
    literal: &mlua::Function,
    options: &mlua::Table,
    mut set: BTreeMap<String, Set>,
    depth: usize,
    eol: &str,
    name: &str,
) -> Result<(), Error> {
    let indent = "\t".repeat(depth);
    for option in options.sequence_values::<mlua::Table>() {
        let option = option?;
        let key: String = option.get(1)?;
        let line = match (option.get::<mlua::Value>(2)?, set.remove(&key)) {
            (mlua::Value::Table(inner), set) => {
                let set = match set {
                    Some(Set::Table(set)) => set,
                    None => BTreeMap::new(),
                    Some(Set::Literal(_)) => return Err(refused(name)),
                };
                let comment = option
                    .get::<Option<String>>("comment")?
                    .map(|comment| format!(" -- {comment}"))
                    .unwrap_or_default();
                out.push_str(&format!("{indent}{key} = {{{comment}{eol}"));
                block(out, literal, &inner, set, depth + 1, eol, name)?;
                out.push_str(&format!("{indent}}},{eol}"));
                continue;
            }
            (_, Some(Set::Table(_))) => return Err(refused(name)),
            (_, Some(Set::Literal(value))) => format!("{key} = {value},"),
            (default, None) if depth == 1 && key == field::VERSION => {
                format!("{key} = {},", written(literal, default, name)?)
            }
            // the default folder is "", so the file shows the path it means
            (_, None) if depth == 1 && key == field::CUSTOM_DIR => {
                format!("-- {key} = [[{DEFAULT_CUSTOM_DIR}]],")
            }
            (default, None) => format!("-- {key} = {},", written(literal, default, name)?),
        };
        let comment: String = option.get(4)?;
        out.push_str(&format!("{indent}{line} -- {comment}{eol}"));
    }
    if set.is_empty() {
        Ok(())
    } else {
        Err(refused(name))
    }
}
