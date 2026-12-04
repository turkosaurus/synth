//! A user's `config.lua` written back over the template: each value the
//! user set as a Lua literal in place of the default, the template's
//! comments and order kept, the user's own lost.

use std::collections::BTreeMap;

use super::Error;

/// What a user's file sets: literals, and tables of them.
#[derive(Debug, PartialEq)]
pub(super) enum Set {
    Literal(String),
    Table(BTreeMap<String, Set>),
}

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

/// Everything `table` sets, as literals written by `lua`. `name` names the
/// file in errors.
pub(super) fn values(
    lua: &mlua::Lua,
    table: &mlua::Table,
    name: &str,
) -> Result<BTreeMap<String, Set>, Error> {
    let literal = lua.load(LITERAL).set_name("literal").into_function()?;
    collect(&literal, table, name)
}

fn collect(
    literal: &mlua::Function,
    table: &mlua::Table,
    name: &str,
) -> Result<BTreeMap<String, Set>, Error> {
    let refused = || Error::ConfigRebuild {
        name: name.to_string(),
    };
    let mut set = BTreeMap::new();
    for pair in table.pairs::<mlua::Value, mlua::Value>() {
        let (key, value) = pair?;
        // the schema ignores array entries, and so does loading
        let Some(key) = key.as_string().and_then(|s| s.to_str().ok()) else {
            continue;
        };
        // the schema rejects any other key, so `name` never has to quote one
        if self::name(&key) != *key {
            return Err(refused());
        }
        let value = match value {
            mlua::Value::Table(inner) => Set::Table(collect(literal, &inner, name)?),
            other => {
                let text: Option<mlua::LuaString> = literal.call(other)?;
                Set::Literal(text.ok_or_else(refused)?.to_str()?.to_string())
            }
        };
        set.insert(key.to_string(), value);
    }
    Ok(set)
}

/// `set` as a one-line table, in key order.
fn inline(set: BTreeMap<String, Set>) -> String {
    let fields: Vec<String> = set
        .into_iter()
        .map(|(key, value)| format!("{} = {}", name(&key), written(value)))
        .collect();
    format!("{{ {} }}", fields.join(", "))
}

fn written(value: Set) -> String {
    match value {
        Set::Literal(literal) => literal,
        Set::Table(set) => inline(set),
    }
}

/// `key` as a table field's name: bare when it is an identifier. `values`
/// lets only identifiers through, so the bracketed form only tells `field`
/// that a template line is not a field.
fn name(key: &str) -> String {
    let mut chars = key.chars();
    let bare = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if bare {
        key.to_string()
    } else {
        format!("[{key:?}]")
    }
}

/// `default`, a one-line table from the template such as
/// `{ warn = 1, danger = 5 }`, with `set` laid over it. Fields keep the
/// template's order; any it lacks follow.
fn over_inline(default: &str, mut set: BTreeMap<String, Set>) -> String {
    let inner = default
        .trim()
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .unwrap_or("");
    let mut fields = Vec::new();
    for field in inner.split(',').map(str::trim).filter(|f| !f.is_empty()) {
        let Some((key, value)) = field.split_once(" = ") else {
            continue;
        };
        let value = set.remove(key).map_or(value.to_string(), written);
        fields.push(format!("{key} = {value}"));
    }
    fields.extend(
        set.into_iter()
            .map(|(key, value)| format!("{} = {}", name(&key), written(value))),
    );
    format!("{{ {} }}", fields.join(", "))
}

/// A template line that names a field: its indent, whether it is
/// commented out, its key, and what follows ` = `.
struct Field<'a> {
    indent: &'a str,
    commented: bool,
    key: &'a str,
    rest: &'a str,
}

fn field(line: &str) -> Option<Field<'_>> {
    let body = line.trim_start();
    let indent = &line[..line.len() - body.len()];
    let (commented, body) = match body.strip_prefix("-- ") {
        Some(body) => (true, body),
        None => (false, body),
    };
    let (key, rest) = body.split_once(" = ")?;
    (name(key) == key).then_some(Field {
        indent,
        commented,
        key,
        rest,
    })
}

/// `template` with `set` written in place of its defaults. A commented-out
/// field the user set is written uncommented; a field the template lacks
/// is written at the end of its table.
pub(super) fn merge(template: &str, set: BTreeMap<String, Set>) -> String {
    let eol = super::newline(template);
    let mut out = String::new();
    // each open table's contents indent and what of it is not yet written
    let mut open: Vec<(String, BTreeMap<String, Set>)> = Vec::new();
    let mut root = Some(set);
    for line in template.lines() {
        let trimmed = line.trim();
        let Some((_, here)) = open.last_mut() else {
            // `local config = {`
            if trimmed.ends_with("= {") && !trimmed.starts_with("--") {
                if let Some(set) = root.take() {
                    let indent = &line[..line.len() - line.trim_start().len()];
                    open.push((format!("{indent}\t"), set));
                }
            }
            out.push_str(line);
            out.push_str(eol);
            continue;
        };
        if trimmed == "}" || trimmed == "}," {
            if let Some((indent, rest)) = open.pop() {
                for (key, value) in rest {
                    out.push_str(&format!(
                        "{indent}{} = {},{eol}",
                        name(&key),
                        written(value)
                    ));
                }
            }
            out.push_str(line);
            out.push_str(eol);
            continue;
        }
        let Some(field) = field(line) else {
            out.push_str(line);
            out.push_str(eol);
            continue;
        };
        if field.rest == "{" && !field.commented {
            let inner = match here.remove(field.key) {
                Some(Set::Table(inner)) => inner,
                Some(literal) => {
                    // not a table here; written at the table's end instead
                    here.insert(field.key.to_string(), literal);
                    BTreeMap::new()
                }
                None => BTreeMap::new(),
            };
            open.push((format!("{}\t", field.indent), inner));
            out.push_str(line);
            out.push_str(eol);
            continue;
        }
        let Some(value) = here.remove(field.key) else {
            out.push_str(line);
            out.push_str(eol);
            continue;
        };
        let comment = field.rest.find(" --").map_or("", |at| &field.rest[at..]);
        let default = field.rest[..field.rest.len() - comment.len()].trim_end_matches(',');
        let value = match value {
            Set::Literal(literal) => literal,
            Set::Table(set) if default.starts_with('{') => over_inline(default, set),
            Set::Table(set) => inline(set),
        };
        out.push_str(&format!(
            "{}{} = {value},{comment}{eol}",
            field.indent, field.key
        ));
    }
    out
}
