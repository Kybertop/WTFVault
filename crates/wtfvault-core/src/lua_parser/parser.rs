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
                    format!("\"{}...\"", s.chars().take(80).collect::<String>())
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

// Return byte offsets so edits never re-serialize unrelated Lua values or numeric keys.
fn edit_range(src:&str, path:&[String], root:bool, remove:bool) -> Result<(usize,usize,LuaValue)> {
    let bad=|| VaultError::LuaParse("Unsupported or ambiguous selection. Reload the file.".into());
    let key=path.first().ok_or_else(bad)?;
    let mut rest=src;
    if !root { rest=rest.strip_prefix('{').ok_or_else(bad)?; }
    let mut position=0;
    let mut found=None;
    loop {
        ws_and_comments(&mut rest).map_err(|_| bad())?;
        if rest.is_empty() || (!root && rest.starts_with('}')) { break; }
        let start=src.len()-rest.len();
        let checkpoint=rest;
        let mut positional=false;
        let field=if !root && rest.starts_with('[') {
            bracket_key(&mut rest).map_err(|_| bad())?
        } else if let Ok(ident)=identifier(&mut rest) {
            ws_and_comments(&mut rest).map_err(|_| bad())?;
            if rest.starts_with('=') {ident.to_string()} else { positional=true; rest=checkpoint; String::new() }
        } else { positional=true; String::new() };
        let field=if positional {
            if root {return Err(bad())}
            position+=1; format!("[{position}]")
        } else {
            ws_and_comments(&mut rest).map_err(|_| bad())?;
            rest=rest.strip_prefix('=').ok_or_else(bad)?;
            field
        };
        ws_and_comments(&mut rest).map_err(|_| bad())?;
        let begin=src.len()-rest.len();
        let value=lua_value(&mut rest).map_err(|_| bad())?;
        let end=src.len()-rest.len();
        ws_and_comments(&mut rest).map_err(|_| bad())?;
        if rest.starts_with([',',';']) {rest=&rest[1..];}
        if field!=*key {continue}
        if found.is_some() {return Err(bad())}
        found=Some(if path.len()>1 {
            let (a,b,v)=edit_range(&src[begin..end],&path[1..],false,remove)?;
            (begin+a,begin+b,v)
        } else if remove {
            if positional || root {return Err(VaultError::LuaParse("Only named entries can be removed.".into()))}
            (start,src.len()-rest.len(),value)
        } else {(begin,end,value)});
    }
    found.ok_or_else(bad)
}

pub fn edit_setting(src:&str,path:&[String],replacement:Option<&str>)->Result<String> {
    parse_saved_variables(src)?;
    let (a,b,old)=edit_range(src,path,true,replacement.is_none())?;
    let invalid=|| VaultError::LuaParse("Use a value of the original type.".into());
    let text=match (replacement,old) {
        (None,_)=>String::new(),
        (Some(s),LuaValue::Bool(_)) if matches!(s,"true"|"false")=>s.into(),
        (Some(s),LuaValue::Number(_)) if s.parse::<f64>().is_ok_and(f64::is_finite)=>s.into(),
        (Some(s),LuaValue::String(_)) if !s.contains('\0')=>escape_lua_string(s),
        _=>return Err(invalid()),
    };
    let mut out=src.to_owned();
    out.replace_range(a..b,&text);
    parse_saved_variables(&out)?;
    Ok(out)
}

#[test]
fn edits_are_surgical() {
    let src=r#"GSEStore = { [8] = { ["Burst"] = "code", ["Keep"] = "á" }, ["008"] = true }
MountoDB = { stats = { mounts = { [27]={distance=1093.61} } } }"#;
    let path=|s:&str|s.split('/').map(String::from).collect::<Vec<_>>();
    let edited=edit_setting(src,&path("GSEStore/8/Burst"),None).unwrap();
    assert_eq!(edited,src.replace(r#"["Burst"] = "code","#,""));
    let p=path("MountoDB/stats/mounts/27/distance");
    assert_eq!(edit_setting(src,&p,Some("42")).unwrap(),src.replace("1093.61","42"));
    assert!(edit_setting(src,&p,Some("true")).is_err());
    assert!(edit_setting(src,&path("GSEStore"),None).is_err());
    assert!(edit_setting("X={a=1,a=2}",&path("X/a"),Some("5")).is_err());
}

pub fn independent_profiles(raw:&str,sources:&[String],target:&str)->Option<String>{
    let mut out=raw.to_string();
    let dest=format!("WTFVault - {target}");
    for (root,value) in parse_saved_variables(raw).ok()? {
        let LuaValue::Table(db)=value else {continue};
        let Some(keys)=db.get_table("profileKeys") else {continue};
        let Some(source)=sources.iter().find_map(|s|keys.get_str(s)) else {continue};
        let Some(profiles)=db.get_table("profiles") else {continue};
        if profiles.get_table(source).is_none() || source==dest {continue}
        let mut branches=vec![vec![root.clone(),"profiles".into()]];
        if let Some(ns)=db.get_table("namespaces"){
            for (name,item) in &ns.map {
                if let LuaValue::Table(t)=item {
                    if t.get_table("profiles").and_then(|p|p.get_table(source)).is_some(){
                        branches.push(vec![root.clone(),"namespaces".into(),name.clone(),"profiles".into()]);
                    }
                }
            }
        }
        for mut path in branches {
            path.push(source.to_string());
            let (a,b,_)=edit_range(raw,&path,true,false).ok()?;
            path.pop();
            insert_field(&mut out,&path,&dest,&raw[a..b])?;
        }
        insert_field(&mut out,&[root,"profileKeys".into()],target,&escape_lua_string(&dest))?;
    }
    parse_saved_variables(&out).ok()?;
    (out!=raw).then_some(out)
}
fn insert_field(src:&mut String,path:&[String],key:&str,text:&str)->Option<()> {
    let (a,_,LuaValue::Table(table))=edit_range(src,path,true,false).ok()? else {return None};
    if table.map.contains_key(key) {
        let mut field=path.to_vec();
        field.push(key.into());
        let (start,end,_)=edit_range(src,&field,true,false).ok()?;
        src.replace_range(start..end,text);
    }else{
        src.insert_str(a+1,&format!("\n[{}] = {text},",escape_lua_string(key)));
    }
    Some(())
}

// Create only missing tables. Never replace an unrelated scalar with a table.
fn ensure_branch(out: &mut String, path: &[String]) -> Option<()> {
    if !parse_saved_variables(out).ok()?.contains_key(&path[0]) {
        out.push_str(&format!("\n{} = {{}}\n", path[0]));
    }
    for i in 1..path.len() {
        let (_, _, LuaValue::Table(parent)) = edit_range(out, &path[..i], true, false).ok()? else { return None };
        if !parent.map.contains_key(&path[i]) {
            insert_field(out, &path[..i], &path[i], "{}")?;
        }
    }
    Some(())
}

// Copy AceDB profile data verbatim, including numeric keys and module profiles.
pub fn transfer_profile(raw: &str, existing: &str, from: &str, to: &str) -> Option<String> {
    let mut out = existing.to_owned();
    let target = parse_saved_variables(existing).ok()?;
    let mut copied = false;
    for (root, value) in parse_saved_variables(raw).ok()? {
        let LuaValue::Table(db) = value else { continue };
        let Some(source) = db.get_table("profileKeys").and_then(|k| k.get_str(from)) else { continue };
        let mut branches = Vec::new();
        if db.get_table("profiles").and_then(|p| p.get_table(source)).is_some() {
            branches.push(vec![root.clone(), "profiles".into()]);
        }
        if let Some(ns) = db.get_table("namespaces") {
            for (name, value) in &ns.map {
                let LuaValue::Table(module) = value else { continue };
                if module.get_table("profiles").and_then(|p| p.get_table(source)).is_some() {
                    branches.push(vec![root.clone(), "namespaces".into(), name.clone(), "profiles".into()]);
                }
            }
        }
        if branches.is_empty() { return None }
        let mut used = std::collections::BTreeSet::new();
        if let Some(LuaValue::Table(dest)) = target.get(&root) {
            if let Some(keys) = dest.get_table("profileKeys") {
                for value in keys.map.values() {
                    if let LuaValue::String(s) = value { used.insert(s.as_str()); }
                }
            }
            if let Some(p) = dest.get_table("profiles") { used.extend(p.map.keys().map(String::as_str)); }
            if let Some(ns) = dest.get_table("namespaces") {
                for value in ns.map.values() {
                    if let LuaValue::Table(t) = value {
                        if let Some(p) = t.get_table("profiles") { used.extend(p.map.keys().map(String::as_str)); }
                    }
                }
            }
        }
        let label: String = to.chars().take(30).collect();
        let name = (1..=9999).map(|i| format!("WTFVault {label} #{i}")).find(|s| !used.contains(s.as_str()))?;
        for mut path in branches {
            path.push(source.to_owned());
            let (start, end, _) = edit_range(raw, &path, true, false).ok()?;
            path.pop();
            ensure_branch(&mut out, &path)?;
            insert_field(&mut out, &path, &name, &raw[start..end])?;
        }
        let keys = [root, "profileKeys".into()];
        ensure_branch(&mut out, &keys)?;
        insert_field(&mut out, &keys, to, &escape_lua_string(&name))?;
        copied = true;
    }
    parse_saved_variables(&out).ok()?;
    copied.then_some(out)
}
