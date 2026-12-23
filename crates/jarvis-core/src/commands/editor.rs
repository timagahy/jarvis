// Reading and writing command.toml files for the GUI editor.
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::{config, APP_DIR};

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct EditableCommand {
    pub pack: String,
    pub index: Option<usize>, // None = new command
    pub id: String,
    pub kind: String, // url, open, cli, lua; anything else is kept as is
    pub value: String,
    pub phrases: BTreeMap<String, Vec<String>>,
    pub script: String, // Lua source
}

pub fn root() -> PathBuf {
    APP_DIR.join(config::COMMANDS_PATH)
}

fn field(kind: &str) -> Option<&'static str> {
    match kind { "url" => Some("url"), "open" => Some("open"), "cli" => Some("cli_cmd"), _ => None }
}

fn plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':'])
}

fn read_doc(dir: &Path) -> Result<Table, String> {
    let text = fs::read_to_string(dir.join("command.toml")).map_err(|e| e.to_string())?;
    text.trim_start_matches('\u{feff}').parse::<Table>().map_err(|e| e.to_string())
}

fn write_doc(dir: &Path, doc: &Table) -> Result<(), String> {
    let file = dir.join("command.toml");
    let text = toml::to_string_pretty(doc).map_err(|e| e.to_string())?;
    if file.exists() {
        fs::copy(&file, dir.join("command.toml.bak")).map_err(|e| e.to_string())?;
    }
    fs::write(file, text).map_err(|e| e.to_string())
}

fn str_of<'a>(t: &'a Table, key: &str) -> &'a str {
    t.get(key).and_then(Value::as_str).unwrap_or("")
}

fn script_name(t: &Table) -> &str {
    let name = str_of(t, "script");
    if plain_name(name) { name } else { "script.lua" }
}

pub fn list(root: &Path) -> Vec<EditableCommand> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).collect();
    dirs.sort();
    let mut out = Vec::new();

    for dir in dirs {
        let pack = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if pack.starts_with('_') { continue; }
        let Ok(doc) = read_doc(&dir) else { continue };
        let Some(items) = doc.get("commands").and_then(Value::as_array) else { continue };

        for (index, t) in items.iter().enumerate().filter_map(|(i, v)| v.as_table().map(|t| (i, t))) {
            let mut kind = str_of(t, "type").to_string();
            if kind.is_empty() {
                kind = ["url", "open", "cli"].iter()
                    .find(|k| !str_of(t, field(k).unwrap()).is_empty())
                    .map_or_else(
                        || if str_of(t, "exe_path").is_empty() { "lua" } else { "ahk" }.to_string(),
                        |k| k.to_string(),
                    );
            }

            let strings = |v: &Value| -> Vec<String> {
                v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect()
            };
            let phrases = match t.get("phrases") {
                Some(Value::Table(m)) => m.iter().map(|(k, v)| (k.clone(), strings(v))).collect(),
                Some(v) => BTreeMap::from([("*".to_string(), strings(v))]),
                None => BTreeMap::new(),
            };

            let id = match str_of(t, "id") {
                "" if items.len() == 1 => pack.clone(),
                "" => format!("{}_{}", pack, index + 1),
                id => id.to_string(),
            };
            let value = field(&kind).map(|f| str_of(t, f).to_string()).unwrap_or_default();
            let script = if kind == "lua" {
                fs::read_to_string(dir.join(script_name(t))).unwrap_or_default()
            } else {
                String::new()
            };

            out.push(EditableCommand { pack: pack.clone(), index: Some(index), id, kind, value, phrases, script });
        }
    }
    out
}

pub fn save(root: &Path, mut cmd: EditableCommand) -> Result<(), String> {
    cmd.id = cmd.id.trim().to_string();
    if cmd.id.is_empty() || cmd.id.starts_with('_')
        || !cmd.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("Имя: латинские буквы, цифры и _ (не в начале)".into());
    }
    for list in cmd.phrases.values_mut() {
        *list = list.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    }
    cmd.phrases.retain(|_, list| !list.is_empty());
    if cmd.phrases.is_empty() {
        return Err("Добавьте хотя бы одну фразу".into());
    }
    if field(&cmd.kind).is_some() && cmd.value.trim().is_empty() {
        return Err("Укажите, что должна делать команда".into());
    }
    if list(root).iter().any(|c| c.id == cmd.id && !(c.pack == cmd.pack && c.index == cmd.index)) {
        return Err(format!("Команда «{}» уже есть", cmd.id));
    }

    let pack = if cmd.index.is_some() { cmd.pack.clone() } else { cmd.id.clone() };
    if !plain_name(&pack) {
        return Err("Недопустимое имя папки".into());
    }
    let dir = root.join(&pack);

    let (mut doc, index) = match cmd.index {
        Some(i) => (read_doc(&dir)?, i),
        None => {
            if dir.join("command.toml").exists() {
                return Err(format!("Папка «{}» уже занята", pack));
            }
            let mut table = Table::new();
            table.insert("sounds".into(), Value::Array(["ok1", "ok2", "ok3"].map(Value::from).to_vec()));
            let doc = Table::from_iter([("commands".to_string(), Value::Array(vec![Value::Table(table)]))]);
            (doc, 0)
        }
    };

    let t = doc.get_mut("commands").and_then(Value::as_array_mut)
        .and_then(|a| a.get_mut(index)).and_then(Value::as_table_mut)
        .ok_or("Команда не найдена, обновите список")?;

    t.insert("id".into(), Value::String(cmd.id.clone()));
    let phrases = cmd.phrases.iter()
        .map(|(k, v)| (k.clone(), Value::Array(v.iter().cloned().map(Value::from).collect())));
    let phrases = match cmd.phrases.get("*") {
        Some(any) if cmd.phrases.len() == 1 => Value::Array(any.iter().cloned().map(Value::from).collect()),
        _ => Value::Table(phrases.collect()),
    };
    t.insert("phrases".into(), phrases);

    let script_file = script_name(t).to_string();
    if field(&cmd.kind).is_some() || cmd.kind == "lua" {
        for key in ["url", "open", "cli_cmd", "script"] { t.remove(key); }
        t.insert("type".into(), Value::String(cmd.kind.clone()));
        if let Some(f) = field(&cmd.kind) {
            t.insert(f.into(), Value::String(cmd.value.trim().to_string()));
        }
    }

    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if cmd.kind == "lua" {
        t.insert("script".into(), Value::String(script_file.clone()));
        fs::write(dir.join(script_file), &cmd.script).map_err(|e| e.to_string())?;
    }
    write_doc(&dir, &doc)
}

// the previous file always stays as command.toml.bak
pub fn delete(root: &Path, pack: &str, index: usize) -> Result<(), String> {
    if !plain_name(pack) {
        return Err("Недопустимое имя папки".into());
    }
    let dir = root.join(pack);
    let mut doc = read_doc(&dir)?;
    let items = doc.get_mut("commands").and_then(Value::as_array_mut).ok_or("Нет команд")?;
    if index >= items.len() {
        return Err("Команда не найдена, обновите список".into());
    }
    items.remove(index);
    let empty = items.is_empty();
    write_doc(&dir, &doc)?;
    if empty {
        fs::remove_file(dir.join("command.toml")).map_err(|e| e.to_string())?;
    }
    Ok(())
}
