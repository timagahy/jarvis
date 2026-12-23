use jarvis_core::commands::{self, editor::{self, EditableCommand}, JCommand};

#[tauri::command]
pub fn get_commands_count() -> usize {
    get_commands_list().len()
}

#[tauri::command]
pub fn get_commands_list() -> Vec<JCommand> {
    // read every time: the editor changes the files
    commands::parse_commands().unwrap_or_default()
        .into_iter()
        .flat_map(|list| list.commands)
        .collect()
}

#[tauri::command]
pub fn list_editable_commands() -> Vec<EditableCommand> {
    editor::list(&editor::root())
}

#[tauri::command]
pub fn save_command(data: EditableCommand) -> Result<(), String> {
    editor::save(&editor::root(), data)
}

#[tauri::command]
pub fn delete_command(pack: String, index: usize) -> Result<(), String> {
    editor::delete(&editor::root(), &pack, index)
}
