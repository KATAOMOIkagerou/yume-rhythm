//! 独立角色编辑器与新角色导入状态迁移（功能清单第 12 节）。

use crate::command::CharEditorCommand;
use crate::effect::Effect;
use crate::model::char_editor::validate_char_import;
use crate::state::AppState;

pub(super) fn handle(state: &mut AppState, cmd: CharEditorCommand, fx: &mut Vec<Effect>) {
    match cmd {
        CharEditorCommand::Open => {
            state.char_editor.open = true;
            state.char_editor.status = None;
            state.char_editor.status_failed = false;
            fx.push(Effect::FocusCharacterEditor);
        }
        CharEditorCommand::Close => {
            state.char_editor.open = false;
            state.char_editor.draft = None;
        }
        CharEditorCommand::PickImportFolder => {
            state.char_editor.status = None;
            state.char_editor.status_failed = false;
            fx.push(Effect::PickCharacterImportFolder);
        }
        CharEditorCommand::FolderScanned(mut draft) => {
            state.char_editor.open = true;
            state.char_editor.status = None;
            state.char_editor.status_failed = false;
            draft.saving = false;
            state.char_editor.draft = Some(draft);
            fx.extend([
                Effect::FocusCharacterEditor,
                Effect::RebuildCharacterPreview,
            ]);
        }
        CharEditorCommand::FolderScanFailed(msg) => {
            state.char_editor.status = Some(msg);
            state.char_editor.status_failed = true;
        }
        CharEditorCommand::CancelDraft => {
            state.char_editor.draft = None;
        }
        CharEditorCommand::SetName(name) => {
            if let Some(d) = &mut state.char_editor.draft {
                d.name = name;
                d.error = None;
            }
        }
        CharEditorCommand::SetId(id) => {
            if let Some(d) = &mut state.char_editor.draft {
                d.id = id.trim().to_ascii_lowercase();
                d.error = None;
            }
        }
        CharEditorCommand::PickPart(slot_id) => {
            if let Some(d) = &mut state.char_editor.draft {
                d.error = None;
                fx.push(Effect::PickCharacterPart { slot_id });
            }
        }
        CharEditorCommand::PartPicked {
            slot_id,
            path,
            filename,
            original_size,
            auto_resized,
        } => {
            if let Some(d) = &mut state.char_editor.draft
                && let Some(row) = d.parts.iter_mut().find(|r| r.slot_id == slot_id)
            {
                row.source_path = Some(path);
                row.filename = filename;
                row.original_size = Some(original_size);
                row.auto_resized = auto_resized;
                d.error = None;
                fx.push(Effect::RebuildCharacterPreview);
            }
        }
        CharEditorCommand::PartRejected(msg) => {
            if let Some(d) = &mut state.char_editor.draft {
                d.error = Some(msg);
            }
        }
        CharEditorCommand::ClearPart(slot_id) => {
            if let Some(d) = &mut state.char_editor.draft
                && let Some(row) = d.parts.iter_mut().find(|r| r.slot_id == slot_id)
            {
                row.source_path = None;
                row.filename.clear();
                row.original_size = None;
                row.auto_resized = false;
                d.error = None;
                fx.push(Effect::RebuildCharacterPreview);
            }
        }
        CharEditorCommand::SetPreviewMode(mode) => {
            if let Some(d) = &mut state.char_editor.draft {
                d.preview_mode = mode;
            }
        }
        CharEditorCommand::SetPreviewExpression(expr) => {
            if let Some(d) = &mut state.char_editor.draft {
                d.preview_expression = expr;
            }
        }
        CharEditorCommand::SetPreviewTimer(on) => {
            if let Some(d) = &mut state.char_editor.draft {
                d.preview_timer = on;
            }
        }
        CharEditorCommand::ConfirmImport => confirm_import(state, fx),
        CharEditorCommand::Imported { id, name } => {
            state.char_editor.draft = None;
            state.char_editor.status = Some(format!("已导入角色「{name}」"));
            state.char_editor.status_failed = false;
            state.settings.character = id.clone();
            state.character.status = crate::model::pet::CharacterStatus::Loading;
            fx.extend([Effect::ScanCharacters, Effect::LoadCharacter { id }]);
        }
        CharEditorCommand::ImportFailed(msg) => {
            if let Some(d) = &mut state.char_editor.draft {
                d.saving = false;
                d.error = Some(msg);
            }
        }
    }
}

fn confirm_import(state: &mut AppState, fx: &mut Vec<Effect>) {
    let existing: Vec<String> = state
        .character
        .available
        .iter()
        .map(|c| c.id.clone())
        .collect();
    let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
    let Some(draft) = &mut state.char_editor.draft else {
        return;
    };
    if draft.saving {
        return;
    }
    if let Err(err) = validate_char_import(draft, &existing_refs) {
        draft.error = Some(err);
        return;
    }
    let parts: Vec<(String, String)> = draft
        .parts
        .iter()
        .filter_map(|r| {
            r.source_path
                .as_ref()
                .map(|path| (r.slot_id.clone(), path.clone()))
        })
        .collect();
    let id = draft.id.trim().to_owned();
    let name = draft.name.trim().to_owned();
    draft.saving = true;
    fx.push(Effect::CommitCharacterImport { id, name, parts });
}
