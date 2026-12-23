use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::fs;
use std::time::Duration;
use std::process::{Child, Command};

use seqdiff::ratio;

pub mod editor;
mod structs;
pub use structs::*;

use crate::{config, i18n, APP_DIR};

#[cfg(feature = "lua")]
use crate::lua::{self, SandboxLevel, CommandContext};

pub fn parse_commands() -> Result<Vec<JCommandsList>, String> {
    let mut commands: Vec<JCommandsList> = Vec::new();

    load_commands(&APP_DIR.join(config::COMMANDS_PATH))
}

// Each sub-folder with a command.toml is a command pack.
// Folders starting with "_" are ignored (templates, disabled commands).
fn load_commands(commands_path: &Path) -> Result<Vec<JCommandsList>, String> {
    let mut commands: Vec<JCommandsList> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    let mut cmd_dirs: Vec<PathBuf> = fs::read_dir(commands_path)
        .map_err(|e| format!("Error reading commands directory {:?}: {}", commands_path, e))?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    // stable order: on duplicate ids the same pack always wins
    cmd_dirs.sort();

    for cmd_path in cmd_dirs {
        let dir_name = cmd_path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let toml_file = cmd_path.join("command.toml");

        if dir_name.starts_with('_') || !toml_file.exists() {
            continue;
        }

        let content = match fs::read_to_string(&toml_file) {
            Ok(c) => c,
            Err(e) => {
                warn!("Failed to read {}: {}", toml_file.display(), e);
                continue;
            }
        };

        // Notepad on Windows may add a BOM
        let file: JCommandsList = match toml::from_str(content.trim_start_matches('\u{feff}')) {
            Ok(f) => f,
            Err(e) => {
                warn!("Failed to parse {}: {}", toml_file.display(), e);
                continue;
            }
        };

        let single = file.commands.len() == 1;
        let mut valid = Vec::new();

        for (i, mut cmd) in file.commands.into_iter().enumerate() {
            if cmd.id.is_empty() {
                cmd.id = if single { dir_name.clone() } else { format!("{}_{}", dir_name, i + 1) };
            }
            if cmd.cmd_type.is_empty() {
                cmd.cmd_type = infer_type(&cmd, &cmd_path).to_string();
            }

            if let Err(e) = validate(&cmd) {
                warn!("Skipping command '{}' in {}: {}", cmd.id, toml_file.display(), e);
            } else if !seen_ids.insert(cmd.id.clone()) {
                warn!("Skipping duplicate command id '{}' in {}", cmd.id, toml_file.display());
            } else {
                valid.push(cmd);
            }
        }

        if !valid.is_empty() {
            commands.push(JCommandsList { path: cmd_path, commands: valid });
        }
    }

    if commands.is_empty() {
        Err("No commands found".into())
    } else {
        info!("Loaded {} command pack(s)", commands.len());
        Ok(commands)
    }
}

fn infer_type(cmd: &JCommand, cmd_path: &Path) -> &'static str {
    if !cmd.url.is_empty() {
        "url"
    } else if !cmd.open.is_empty() {
        "open"
    } else if !cmd.cli_cmd.is_empty() {
        "cli"
    } else if !cmd.exe_path.is_empty() {
        "ahk"
    } else if !cmd.script.is_empty() || cmd_path.join("script.lua").exists() {
        "lua"
    } else {
        ""
    }
}

fn validate(cmd: &JCommand) -> Result<(), String> {
    let required = match cmd.cmd_type.as_str() {
        "url" => Some(("url", &cmd.url)),
        "open" => Some(("open", &cmd.open)),
        "cli" => Some(("cli_cmd", &cmd.cli_cmd)),
        "ahk" => Some(("exe_path", &cmd.exe_path)),
        "lua" | "voice" | "terminate" | "stop_chaining" => None,
        "" => return Err("add one of: url, open, cli_cmd, exe_path, script".into()),
        other => return Err(format!("unknown type '{}'", other)),
    };

    if let Some((field, value)) = required {
        if value.is_empty() {
            return Err(format!("field '{}' is required", field));
        }
    }

    if cmd.phrases.values().all(|list| list.is_empty()) {
        return Err("no phrases".into());
    }

    Ok(())
}


pub fn commands_hash(commands: &[JCommandsList]) -> String {
    use sha2::{Sha256, Digest};
    
    let mut hasher = Sha256::new();
    
    let lang = i18n::get_language();
    hasher.update(lang.as_bytes());
    hasher.update(b"|");

    // collect all command ids and phrases for current language, sorted
    let mut all_data: Vec<(&str, _)> = commands.iter()
        .flat_map(|ac| ac.commands.iter().map(|c| (c.id.as_str(), c.get_phrases(&lang))))
        .collect();
    all_data.sort_by_key(|(id, _)| *id);
    
    for (id, phrases) in all_data {
        hasher.update(id.as_bytes());
        for phrase in phrases.iter() {
            hasher.update(phrase.as_bytes());
        }
    }
    
    format!("{:x}", hasher.finalize())
}


pub fn fetch_command<'a>(
    phrase: &str,
    commands: &'a [JCommandsList],
) -> Option<(&'a PathBuf, &'a JCommand)> {
    let lang = i18n::get_language();

    let phrase = phrase.trim().to_lowercase();
    if phrase.is_empty() {
        return None;
    }

    let phrase_chars: Vec<char> = phrase.chars().collect();
    let phrase_words: Vec<&str> = phrase.split_whitespace().collect();

    let mut result: Option<(&PathBuf, &JCommand)> = None;
    let mut best_score = config::CMD_RATIO_THRESHOLD;

    for cmd_list in commands {
        for cmd in &cmd_list.commands {
            let cmd_phrases = cmd.get_phrases(&lang);
            
            for cmd_phrase in cmd_phrases.iter() {
                let cmd_phrase_lower = cmd_phrase.trim().to_lowercase();
                let cmd_phrase_chars: Vec<char> = cmd_phrase_lower.chars().collect();
                
                // character-level similarity
                let char_ratio = ratio(&phrase_chars, &cmd_phrase_chars);
                
                // word-level similarity
                let cmd_words: Vec<&str> = cmd_phrase_lower.split_whitespace().collect();
                let word_score = word_overlap_score(&phrase_words, &cmd_words);
                
                // combined score
                let score = (char_ratio * 0.6) + (word_score * 0.4);
                
                // early exit on perfect match
                if score >= 99.0 {
                    debug!("Perfect match: '{}' -> '{}'", phrase, cmd_phrase_lower);
                    return Some((&cmd_list.path, cmd));
                }
                
                if score > best_score {
                    best_score = score;
                    result = Some((&cmd_list.path, cmd));
                }
            }
        }
    }

    if let Some((_, cmd)) = result {
        info!("Fuzzy match: '{}' -> cmd '{}' (score: {:.1}%)", phrase, cmd.id, best_score);
    } else {
        debug!("No match for '{}' (best: {:.1}%)", phrase, best_score);
    }
    
    result
}


fn word_overlap_score(input_words: &[&str], cmd_words: &[&str]) -> f64 {
    if input_words.is_empty() || cmd_words.is_empty() {
        return 0.0;
    }

    let mut matched = 0.0;
    
    // pre-compute cmd word chars to avoid repeated allocations
    let cmd_word_chars: Vec<Vec<char>> = cmd_words
        .iter()
        .map(|w| w.chars().collect())
        .collect();
    
    for input_word in input_words {
        let input_chars: Vec<char> = input_word.chars().collect();
        
        let best_word_match = cmd_word_chars
            .iter()
            .map(|cw| ratio(&input_chars, cw))
            .fold(0.0_f64, f64::max);
        
        if best_word_match > 70.0 {
            matched += best_word_match / 100.0;
        }
    }

    let max_words = input_words.len().max(cmd_words.len()) as f64;
    (matched / max_words) * 100.0
}




pub fn execute_exe(exe: &str, args: &[String]) -> std::io::Result<Child> {
    Command::new(exe).args(args).spawn()
}

pub fn execute_cli(cmd: &str, args: &[String]) -> std::io::Result<Child> {
    debug!("Spawning: cmd /C {} {:?}", cmd, args);

    if cfg!(target_os = "windows") {
        Command::new("cmd").arg("/C").arg(cmd).args(args).spawn()
    } else {
        Command::new("sh").arg("-c").arg(cmd).args(args).spawn()
    }
}

// open a URL, program, file or folder with the system default handler
pub fn open_target(target: &str, args: &[String]) -> std::io::Result<Child> {
    if cfg!(target_os = "windows") {
        if target.contains("://") {
            // not via cmd: "&" in URLs would be treated as a command separator
            Command::new("rundll32").arg("url.dll,FileProtocolHandler").arg(target).spawn()
        } else {
            Command::new("cmd").args(["/C", "start", ""]).arg(target).args(args).spawn()
        }
    } else if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.arg(target);
        if !args.is_empty() {
            command.arg("--args").args(args);
        }
        command.spawn()
    } else if Path::new(target).is_file() && !args.is_empty() {
        Command::new(target).args(args).spawn()
    } else {
        Command::new("xdg-open").arg(target).spawn()
    }
}

pub fn execute_command(cmd_path: &PathBuf, cmd_config: &JCommand, phrase: Option<&str>, slots: Option<&HashMap<String, SlotValue>>) -> Result<bool, String> {
    // execute command by the type
    match cmd_config.cmd_type.as_str() {

        // BRUH
        "voice" => Ok(true),
        
        // LUA command
        #[cfg(feature = "lua")]
        "lua" => {
            execute_lua_command(cmd_path, cmd_config, phrase, slots)
        }

        "url" => open_target(&cmd_config.url, &[])
            .map(|_| true)
            .map_err(|e| format!("Open URL error: {}", e)),

        "open" => open_target(&cmd_config.open, &cmd_config.exe_args)
            .map(|_| true)
            .map_err(|e| format!("Open error: {}", e)),

        // AutoHotkey command
        // @TODO: Consider adding ahk source files execution?
        "ahk" => {
            let exe_path_absolute = Path::new(&cmd_config.exe_path);
            let exe_path_local = cmd_path.join(&cmd_config.exe_path);

            let exe_path = if exe_path_absolute.exists() {
                exe_path_absolute
            } else {
                exe_path_local.as_path()
            };

            execute_exe(exe_path.to_str().unwrap(), &cmd_config.exe_args)
                .map(|_| true)
                .map_err(|e| format!("AHK process spawn error: {}", e))
        }
        
        // CLI command type
        // @TODO: Consider security restrictions
        "cli" => {
            execute_cli(&cmd_config.cli_cmd, &cmd_config.cli_args)
                .map(|_| true)
                .map_err(|e| format!("CLI command error: {}", e))
        }
        
        // TERMINATOR command (T1000)
        "terminate" => {
            std::thread::sleep(Duration::from_secs(2));
            std::process::exit(0);
        }
        
        // STOP CHANING
        "stop_chaining" => Ok(false),

        // other
        _ => {
            error!("Command type unknown: {}", cmd_config.cmd_type);
            Err(format!("Command type unknown: {}", cmd_config.cmd_type).into())
        }
    }
}

// look up a command by its ID
pub fn get_command_by_id<'a>(
    commands: &'a [JCommandsList],
    id: &str,
) -> Option<(&'a PathBuf, &'a JCommand)> {
    for cmd_list in commands {
        for cmd in &cmd_list.commands {
            if cmd.id == id {
                return Some((&cmd_list.path, cmd));
            }
        }
    }
    None
}

pub fn list_paths(commands: &[JCommandsList]) -> Vec<&Path> {
    commands.iter().map(|x| x.path.as_path()).collect()
}

#[cfg(feature = "lua")]
fn execute_lua_command(
    cmd_path: &PathBuf,
    cmd_config: &JCommand,
    phrase: Option<&str>,
    slots: Option<&HashMap<String, SlotValue>>
) -> Result<bool, String> {
    // get script path

    let script_name = if cmd_config.script.is_empty() {
        "script.lua"
    } else {
        &cmd_config.script
    };
    
    let script_path = cmd_path.join(script_name);
    
    if !script_path.exists() {
        return Err(format!("Lua script not found: {}", script_path.display()));
    }
    
    // parse sandbox level
    let sandbox = SandboxLevel::from_str(&cmd_config.sandbox);

    // create context
    let context = CommandContext {
        phrase: phrase.unwrap_or("").to_string(),
        command_id: cmd_config.id.clone(),
        command_path: cmd_path.clone(),
        language: i18n::get_language(),
        slots: slots.map(|s| s.clone()),
    };
    
    // get timeout
    let timeout = Duration::from_millis(cmd_config.timeout);
    
    info!("Executing Lua command: {} (sandbox: {:?}, timeout: {:?})", 
          cmd_config.id, sandbox, timeout);
    
    // execute
    match lua::execute(&script_path, context, sandbox, timeout) {
        Ok(result) => {
            info!("Lua command {} completed (chain: {})", cmd_config.id, result.chain);
            Ok(result.chain)
        }
        Err(e) => {
            error!("Lua command {} failed: {}", cmd_config.id, e);
            Err(e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(root: &Path, name: &str, toml: &str) {
        fs::create_dir_all(root.join(name)).unwrap();
        fs::write(root.join(name).join("command.toml"), toml).unwrap();
    }

    #[test]
    fn loads_short_format_and_skips_broken_commands() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        pack(root, "youtube", "\u{feff}[[commands]]\nurl = \"https://youtube.com\"\nphrases = [\"открой ютуб\"]\n");
        pack(root, "zz_copy", "[[commands]]\nid = \"youtube\"\nurl = \"https://a.b\"\nphrases = [\"x\"]\n");
        pack(root, "broken", "[[commands]]\nphrases = [\"x\"]\n");
        pack(root, "_off", "[[commands]]\nurl = \"https://a.b\"\nphrases = [\"x\"]\n");

        let loaded = load_commands(root).unwrap();
        assert_eq!(loaded.len(), 1);
        let cmd = &loaded[0].commands[0];
        assert_eq!((cmd.id.as_str(), cmd.cmd_type.as_str()), ("youtube", "url"));
        assert_eq!(cmd.get_phrases("ru").as_slice(), ["открой ютуб"]);
    }

    #[test]
    fn bundled_packs_still_load() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/commands");
        let expected: usize = fs::read_dir(&root).unwrap().flatten()
            .filter_map(|e| fs::read_to_string(e.path().join("command.toml")).ok())
            .map(|t| t.lines().filter(|l| l.trim() == "[[commands]]").count())
            .sum();
        let loaded: usize = load_commands(&root).unwrap().iter().map(|p| p.commands.len()).sum();
        assert_eq!(loaded, expected);
    }
}
