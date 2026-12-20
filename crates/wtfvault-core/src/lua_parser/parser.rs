use crate::error::{Result, VaultError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use winnow::combinator::{alt, delimited, opt, preceded, repeat};
use winnow::prelude::*;
use winnow::token::{any, take_till, take_until, take_while};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum LuaValue {
    Nil,
    Bool(bool),
    Number(f64),
    String(String),
    Table(LuaTable),
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LuaTable {
    pub array: Vec<LuaValue>,
    pub map: BTreeMap<String, LuaValue>,
}

impl LuaTable {
    pub fn get(&self, key: &str) -> Option<&LuaValue> {
        self.map.get(key)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        match self.map.get(key) {
            Some(LuaValue::String(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.map.get(key) {
            Some(LuaValue::Bool(b)) => Some(*b),
            _ => None,
        }
    }

    pub fn get_number(&self, key: &str) -> Option<f64> {
        match self.map.get(key) {
            Some(LuaValue::Number(n)) => Some(*n),
            _ => None,
        }
    }

    pub fn get_table(&self, key: &str) -> Option<&LuaTable> {
        match self.map.get(key) {
            Some(LuaValue::Table(t)) => Some(t),
            _ => None,
        }
    }

    pub fn len(&self) -> usize {
        self.array.len() + self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.array.is_empty() && self.map.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LuaTreeNode {
    pub key: String,
    pub path: Vec<String>,
    pub kind: String,
    pub preview: String,
    pub child_count: usize,
    pub approx_bytes: usize,
    pub children: Vec<LuaTreeNode>,
}

impl LuaValue {
    pub fn approx_bytes(&self) -> usize {
        match self {
            LuaValue::Nil => 3,
            LuaValue::Bool(b) => if *b { 4 } else { 5 },
            LuaValue::Number(_) => 8,
            LuaValue::String(s) => s.len() + 2,
            LuaValue::Table(t) => {
                let arr: usize = t.array.iter().map(LuaValue::approx_bytes).sum();
                let map: usize = t
                    .map
                    .iter()
                    .map(|(k, v)| k.len() + 4 + v.approx_bytes())
                    .sum();
                arr + map + 4
            }
        }
    }

    pub fn to_tree_node(&self, key: String, path: Vec<String>, max_depth: usize) -> LuaTreeNode {
        match self {
            LuaValue::Nil => LuaTreeNode {
                key,
                path,
                kind: "nil".into(),
                preview: "nil".into(),
                child_count: 0,
                approx_bytes: 3,
                children: vec![],
            },
            LuaValue::Bool(b) => LuaTreeNode {
                key,
                path,
                kind: "boolean".into(),
                preview: b.to_string(),
                child_count: 0,
                approx_bytes: self.approx_bytes(),
                children: vec![],
            },
            LuaValue::Number(n) => {
                let preview = if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                };
                LuaTreeNode {
                    key,
                    path,
                    kind: "number".into(),
                    preview,
                    child_count: 0,
                    approx_bytes: 8,
                    children: vec![],
                }
            }
            LuaValue::String(s) => {
                let preview = if s.len() > 80 {
                    format!("\"{}...\"", &s[..80])
                } else {
                    format!("\"{s}\"")
                };
                LuaTreeNode {
                    key,
                    path,
                    kind: "string".into(),
                    preview,
                    child_count: 0,
                    approx_bytes: s.len() + 2,
                    children: vec![],
                }
            }
            LuaValue::Table(t) => {
                let total = t.len();
                let mut children = Vec::new();
                if max_depth > 0 {
                    for (idx, val) in t.array.iter().enumerate() {
                        let k = format!("[{}]", idx + 1);
                        let mut p = path.clone();
                        p.push(k.clone());
                        children.push(val.to_tree_node(k, p, max_depth - 1));
                    }
                    for (k, val) in &t.map {
                        let mut p = path.clone();
                        p.push(k.clone());
                        children.push(val.to_tree_node(k.clone(), p, max_depth - 1));
                    }
                }
                LuaTreeNode {
                    key,
                    path,
                    kind: "table".into(),
                    preview: format!("{{ {total} entries }}"),
                    child_count: total,
                    approx_bytes: self.approx_bytes(),
                    children,
                }
            }
        }
    }
}

fn ws_and_comments(input: &mut &str) -> ModalResult<()> {
    loop {
        let _: &str = take_while(0.., |c: char| c.is_ascii_whitespace() || c == '\u{feff}').parse_next(input)?;
        if input.starts_with("--[[") {
            let _ = "--[[".parse_next(input)?;
            let _: &str = take_until(0.., "]]").parse_next(input)?;
            let _ = "]]".parse_next(input)?;
        } else if input.starts_with("--") {
            let _ = "--".parse_next(input)?;
            let _: &str = take_till(0.., |c| c == '\n' || c == '\r').parse_next(input)?;
        } else {
            break;
        }
    }
    Ok(())
}

fn identifier<'a>(input: &mut &'a str) -> ModalResult<&'a str> {
    let start = *input;
    let first = take_while(1..=1, |c: char| c.is_ascii_alphabetic() || c == '_').parse_next(input)?;
    let rest = take_while(0.., |c: char| c.is_ascii_alphanumeric() || c == '_').parse_next(input)?;
    Ok(&start[..(first.len() + rest.len())])
}

fn lua_string(input: &mut &str) -> ModalResult<String> {
    let quote: char = alt(('"', '\'')).parse_next(input)?;
    let mut out = String::new();
    loop {
        let ch = any.parse_next(input)?;
        if ch == quote {
            break;
        }
        if ch == '\\' {
            let esc = any.parse_next(input)?;
            match esc {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                '\n' => out.push('\n'),
                d if d.is_ascii_digit() => {
                    let mut digits = String::from(d);
                    for _ in 0..2 {
                        if let Some(next_ch) = input.chars().next() {
                            if next_ch.is_ascii_digit() {
                                digits.push(any.parse_next(input)?);
                            } else {
                                break;
                            }
                        }
                    }
                    if let Ok(byte) = digits.parse::<u8>() {
                        out.push(byte as char);
                    }
                }
                other => out.push(other),
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

fn lua_number(input: &mut &str) -> ModalResult<f64> {
    let checkpoint = *input;
    let _sign = opt(alt(('-', '+'))).parse_next(input)?;
    let int_part = take_while(0.., |c: char| c.is_ascii_digit()).parse_next(input)?;
    let dot = opt('.').parse_next(input)?;
    let frac_part = if dot.is_some() {
        take_while(0.., |c: char| c.is_ascii_digit()).parse_next(input)?
    } else {
        ""
    };
    if int_part.is_empty() && frac_part.is_empty() {
        *input = checkpoint;
        return Err(winnow::error::ErrMode::Backtrack(
            winnow::error::ContextError::new(),
        ));
    }
    if let Some('e' | 'E') = input.chars().next() {
        let _ = any.parse_next(input)?;
        let _ = opt(alt(('-', '+'))).parse_next(input)?;
        let _exp = take_while(1.., |c: char| c.is_ascii_digit()).parse_next(input)?;
    }
    let consumed = checkpoint.len() - input.len();
    let slice = &checkpoint[..consumed];
    slice.parse::<f64>().map_err(|_| {
        *input = checkpoint;
        winnow::error::ErrMode::Backtrack(winnow::error::ContextError::new())
    })
}

fn lua_keyword_value(input: &mut &str) -> ModalResult<LuaValue> {
    let cp = *input;
    let ident = identifier.parse_next(input)?;
    match ident {
        "true" => Ok(LuaValue::Bool(true)),
        "false" => Ok(LuaValue::Bool(false)),
        "nil" => Ok(LuaValue::Nil),
        _ => {
            *input = cp;
            Err(winnow::error::ErrMode::Backtrack(
                winnow::error::ContextError::new(),
            ))
        }
    }
}

fn lua_value(input: &mut &str) -> ModalResult<LuaValue> {
    ws_and_comments(input)?;
    alt((
        lua_table.map(LuaValue::Table),
        lua_string.map(LuaValue::String),
        lua_keyword_value,
        lua_number.map(LuaValue::Number),
    ))
    .parse_next(input)
}

enum TableEntry {
    Indexed(String, LuaValue),
    Positional(LuaValue),
}

fn bracket_key(input: &mut &str) -> ModalResult<String> {
    let key_val = delimited(
        ('[', ws_and_comments),
        alt((
            lua_string,
            lua_number.map(|n| {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", n as i64)
                } else {
                    format!("{n}")
                }
            }),
            lua_keyword_value.map(|v| match v {
                LuaValue::Bool(b) => b.to_string(),
                _ => "nil".to_string(),
            }),
        )),
        (ws_and_comments, ']'),
    )
    .parse_next(input)?;
    Ok(key_val)
}

fn table_entry(input: &mut &str) -> ModalResult<TableEntry> {
    ws_and_comments(input)?;
    if input.starts_with('[') {
        let key = bracket_key.parse_next(input)?;
        ws_and_comments(input)?;
        let _ = '='.parse_next(input)?;
        let val = lua_value.parse_next(input)?;
        return Ok(TableEntry::Indexed(key, val));
    }

    let cp = *input;
    if let Ok(ident) = identifier.parse_next(input) {
        ws_and_comments(input)?;
        if input.starts_with('=') && !input.starts_with("==") {
            let _ = '='.parse_next(input)?;
            let val = lua_value.parse_next(input)?;
            return Ok(TableEntry::Indexed(ident.to_string(), val));
        }
    }
    *input = cp;
    let val = lua_value.parse_next(input)?;
    Ok(TableEntry::Positional(val))
}

fn lua_table(input: &mut &str) -> ModalResult<LuaTable> {
    let _ = '{'.parse_next(input)?;
    let mut table = LuaTable::default();
    loop {
        ws_and_comments(input)?;
        if input.starts_with('}') {
            let _ = '}'.parse_next(input)?;
            break;
        }
        let entry = table_entry.parse_next(input)?;
        match entry {
            TableEntry::Indexed(k, v) => {
                table.map.insert(k, v);
            }
            TableEntry::Positional(v) => {
                table.array.push(v);
            }
        }
        ws_and_comments(input)?;
        let _ = opt(alt((',', ';'))).parse_next(input)?;
    }
    Ok(table)
}

fn top_level_assignment(input: &mut &str) -> ModalResult<(String, LuaValue)> {
    ws_and_comments(input)?;
    let name = identifier.parse_next(input)?;
    ws_and_comments(input)?;
    let _ = '='.parse_next(input)?;
    let val = lua_value.parse_next(input)?;
    ws_and_comments(input)?;
    let _ = opt(';').parse_next(input)?;
    Ok((name.to_string(), val))
}

pub fn parse_saved_variables(src: &str) -> Result<BTreeMap<String, LuaValue>> {
    let mut input = src;
    let mut vars = BTreeMap::new();
    let pairs: Vec<(String, LuaValue)> =
        repeat(0.., preceded(ws_and_comments, top_level_assignment))
            .parse_next(&mut input)
            .map_err(|e| VaultError::LuaParse(format!("{e:?}")))?;
    let _ = ws_and_comments(&mut input);
    if !input.is_empty() {
        let snippet: String = input.chars().take(60).collect();
        return Err(VaultError::LuaParse(format!(
            "Unexpected trailing Lua tokens near: {snippet:?}"
        )));
    }
    for (k, v) in pairs {
        vars.insert(k, v);
    }
    Ok(vars)
}

fn escape_lua_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn format_lua_value(val: &LuaValue, indent: usize) -> String {
    match val {
        LuaValue::Nil => "nil".to_string(),
        LuaValue::Bool(b) => b.to_string(),
        LuaValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        LuaValue::String(s) => escape_lua_string(s),
        LuaValue::Table(t) => {
            if t.is_empty() {
                return "{}".to_string();
            }
            let pad = "\t".repeat(indent + 1);
            let close_pad = "\t".repeat(indent);
            let mut out = String::from("{\n");
            for v in &t.array {
                out.push_str(&pad);
                out.push_str(&format_lua_value(v, indent + 1));
                out.push_str(",\n");
            }
            for (k, v) in &t.map {
                out.push_str(&pad);
                if k.parse::<i64>().is_ok() {
                    out.push('[');
                    out.push_str(k);
                    out.push_str("] = ");
                } else {
                    out.push('[');
                    out.push_str(&escape_lua_string(k));
                    out.push_str("] = ");
                }
                out.push_str(&format_lua_value(v, indent + 1));
                out.push_str(",\n");
            }
            out.push_str(&close_pad);
            out.push('}');
            out
        }
    }
}

pub fn format_lua_file(vars: &BTreeMap<String, LuaValue>) -> String {
    let mut out = String::new();
    for (name, val) in vars {
        out.push('\n');
        out.push_str(name);
        out.push_str(" = ");
        out.push_str(&format_lua_value(val, 0));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_wow_saved_variables() {
        let sample = r#"
-- SavedVariables generated by WoW
ElvDB = {
	["profileKeys"] = {
		["Arthas - Silvermoon"] = "Default",
	},
	["profiles"] = {
		["Default"] = {
			["scale"] = 0.71,
			["enabled"] = true,
			["note"] = "Line1\nLine2 \"quoted\"",
			[1] = "first",
		},
	},
	["list"] = {
		"a",
		"b", -- inline comment
		3,
	},
}
"#;
        let parsed = parse_saved_variables(sample).expect("parse should succeed");
        let elv = match parsed.get("ElvDB") {
            Some(LuaValue::Table(t)) => t,
            _ => panic!("expected ElvDB table"),
        };
        let prof_keys = elv.get_table("profileKeys").unwrap();
        assert_eq!(prof_keys.get_str("Arthas - Silvermoon"), Some("Default"));
        let default_prof = elv.get_table("profiles").unwrap().get_table("Default").unwrap();
        assert_eq!(default_prof.get_number("scale"), Some(0.71));
        assert_eq!(default_prof.get_bool("enabled"), Some(true));
        assert_eq!(default_prof.get_str("note"), Some("Line1\nLine2 \"quoted\""));

        let formatted = format_lua_file(&parsed);
        let reparsed = parse_saved_variables(&formatted).expect("reparse should succeed");
        assert_eq!(parsed, reparsed);
    }
}
