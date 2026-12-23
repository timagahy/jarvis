use std::{collections::HashMap, path::PathBuf, sync::Arc};
use serde::{Serialize, Deserialize};
use parking_lot::RwLock;

#[derive(Serialize, Deserialize, Debug)]
pub struct JCommandsList {
    #[serde(skip)]
    pub path: PathBuf,

    pub commands: Vec<JCommand>,
}



#[derive(Serialize, Deserialize, Debug)]
pub struct JCommand {
    // defaults to the folder name
    #[serde(default)]
    pub id: String,

    // Available command types are: "lua", "ahk", "cli", "voice", "terminate", "stop_chaining", "url", "open"
    // may be omitted: then it is inferred from the filled fields
    #[serde(rename = "type", default)]
    pub cmd_type: String,
    
    #[serde(default)]
    pub description: String,
    
    // for "url" type
    #[serde(default)]
    pub url: String,
    // for "open" type: program, file or folder
    #[serde(default)]
    pub open: String,

    // for "ahk" type
    #[serde(default)]
    pub exe_path: String,
    #[serde(default)]
    pub exe_args: Vec<String>,
    
    // for "cli" type
    #[serde(default)]
    pub cli_cmd: String,
    #[serde(default)]
    pub cli_args: Vec<String>,
    
    // #[serde(default)]
    // pub sounds: Vec<String>,

    // for "lua" type
    #[serde(default)]
    pub script: String,

    // Lua sandbox level: "minimal", "standard", "full"
    // basically this is an access level
    #[serde(default)]
    pub sandbox: String,

    // Script timeout in milliseconds (default 10000 = 10s)
    #[serde(default)]
    pub timeout: u64,

    // Multi-language sounds (a plain list means "any language")
    #[serde(default, deserialize_with = "list_or_map")]
    pub sounds: HashMap<String, Vec<String>>,

    // Multi-language phrases (a plain list means "any language")
    #[serde(default, deserialize_with = "list_or_map")]
    pub phrases: HashMap<String, Vec<String>>,

    // Slot definitions: slot_name -> how to extract it
    #[serde(default)]
    pub slots: HashMap<String, SlotDefinition>,

    // CACHE
    #[serde(skip, default)]
    sounds_cache: RwLock<HashMap<String, Arc<Vec<String>>>>,
    
    #[serde(skip, default)]
    phrases_cache: RwLock<HashMap<String, Arc<Vec<String>>>>,
}

// custom Clone 
impl Clone for JCommand {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),

            cmd_type: self.cmd_type.clone(),
            description: self.description.clone(),

            url: self.url.clone(),
            open: self.open.clone(),

            exe_path: self.exe_path.clone(),
            exe_args: self.exe_args.clone(),

            cli_cmd: self.cli_cmd.clone(),
            cli_args: self.cli_args.clone(),

            script: self.script.clone(),
            sandbox: self.sandbox.clone(),
            timeout: self.timeout.clone(),

            sounds: self.sounds.clone(),
            phrases: self.phrases.clone(),

            slots: self.slots.clone(),

            // empty caches for cloned instance
            sounds_cache: RwLock::new(HashMap::new()),
            phrases_cache: RwLock::new(HashMap::new()),
        }
    }
}

impl JCommand {
    // get phrases for current language
    pub fn get_phrases(&self, lang: &str) -> Arc<Vec<String>> {
        if let Some(cached) = self.phrases_cache.read().get(lang) {
            return Arc::clone(cached);
        }
        
        let result = Arc::new(self.resolve_localized(&self.phrases, lang));
        self.phrases_cache.write().insert(lang.to_string(), Arc::clone(&result));
        
        result
    }

    // get all phrases (for backwards compat)
    pub fn get_all_phrases(&self) -> Vec<String> {
        self.phrases.values().flatten().cloned().collect()
    }

    // get sounds for current language
    pub fn get_sounds(&self, lang: &str) -> Arc<Vec<String>> {
        if let Some(cached) = self.sounds_cache.read().get(lang) {
            return Arc::clone(cached);
        }
        
        let result = Arc::new(self.resolve_localized(&self.sounds, lang));
        self.sounds_cache.write().insert(lang.to_string(), Arc::clone(&result));
        
        result
    }

    // get all sounds (for backwards compat)
    pub fn get_all_sounds(&self) -> Vec<String> {
        self.sounds.values().flatten().cloned().collect()
    }


    // shared fallback
    fn resolve_localized(&self, map: &HashMap<String, Vec<String>>, lang: &str) -> Vec<String> {
        // exact match
        if let Some(values) = map.get(lang) {
            return values.clone();
        }

        // fallback to "en"
        if lang != "en" {
            if let Some(values) = map.get("en") {
                return values.clone();
            }
        }

        // fallback to first available
        map.values().next().cloned().unwrap_or_default()
    }
}

// accepts both `phrases = [..]` and `phrases.ru = [..]`
fn list_or_map<'de, D>(deserializer: D) -> Result<HashMap<String, Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum ListOrMap {
        List(Vec<String>),
        Map(HashMap<String, Vec<String>>),
    }

    Ok(match ListOrMap::deserialize(deserializer)? {
        ListOrMap::List(list) => HashMap::from([("*".to_string(), list)]),
        ListOrMap::Map(map) => map,
    })
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SlotDefinition {
    // Entity label for GLiNER (e.g. "city name", "song title", "number")
    // This is a free-form description - GLiNER matches it semantically
    #[serde(default)]
    pub entity: String,

    // Optional: fallback context words for template-based extraction
    // e.g. ["in", "for", "at"] for a city slot
    #[serde(default)]
    pub context: Vec<String>,
}

// Extracted slot value passed to commands
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum SlotValue {
    Text(String),
    Number(f64),
}