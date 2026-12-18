//! 独立角色编辑器与新角色导入状态迁移（功能清单第 12 节）。

use crate::command::CharEditorCommand;
use crate::effect::Effect;
use crate::model::char_editor::{normalize_dir_key, validate_char_import};
use crate::state::AppState;

pub(super) fn handle(state: &mut AppState, cmd: CharEditorCommand, fx: &mut Vec<Effect>) {
    match cmd {
        CharEditorCommand::Open => {
            state.char_editor.open = true;
            state.char_editor.status = None;
            state.char_editor.status_failed = false;
            fx.extend([
                Effect::ScanCharacters,
                Effect::ScanUnimportedCharacters { from_editor: true },
                Effect::FocusCharacterEditor,
            ]);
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
        CharEditorCommand::SetPartTarget { slot_id, target } => {
            if let Some(d) = &mut state.char_editor.draft
                && let Some(row) = d.parts.iter_mut().find(|r| r.slot_id == slot_id)
                && row.accessory_slot.is_some()
            {
                row.accessory_target = Some(target);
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
            if let Some(source) = state
                .char_editor
                .draft
                .as_ref()
                .map(|d| d.source_dir.clone())
                .filter(|s| !s.trim().is_empty())
            {
                record_imported_source(state, &source);
            }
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
        CharEditorCommand::UnimportedFound {
            candidates,
            from_editor,
        } => {
            let remaining: Vec<_> = candidates
                .into_iter()
                .filter(|c| !has_imported_source(state, &c.dir))
                .collect();
            if !remaining.is_empty() {
                fx.push(Effect::PromptAutoImport {
                    candidates: remaining,
                    from_editor,
                });
            }
        }
        CharEditorCommand::AutoImportCompleted {
            result,
            from_editor,
        } => {
            for (_, _, source) in &result.imported {
                record_imported_source(state, source);
            }
            if !result.imported.is_empty() {
                fx.push(Effect::ScanCharacters);
            }
            if !result.failed.is_empty() {
                let mut lines = Vec::new();
                if !result.imported.is_empty() {
                    lines.push(format!(
                        "已成功导入 {} 个角色，以下角色导入失败：",
                        result.imported.len()
                    ));
                }
                for (name, reason) in &result.failed {
                    lines.push(format!("• {name}：{reason}"));
                }
                let msg = lines.join("\n");
                state.char_editor.status = Some(msg.clone());
                state.char_editor.status_failed = true;
                fx.push(Effect::ShowImportError {
                    message: msg,
                    from_editor,
                });
            } else if !result.imported.is_empty() {
                let names: Vec<&str> = result.imported.iter().map(|(_, n, _)| n.as_str()).collect();
                state.char_editor.status = Some(format!("已自动导入角色：{}", names.join("、")));
                state.char_editor.status_failed = false;
            }
        }
    }
}

fn has_imported_source(state: &AppState, path: &str) -> bool {
    let key = normalize_dir_key(path);
    !key.is_empty()
        && state
            .settings
            .imported_character_sources
            .iter()
            .any(|s| normalize_dir_key(s) == key)
}

fn record_imported_source(state: &mut AppState, path: &str) {
    let key = normalize_dir_key(path);
    if key.is_empty() || has_imported_source(state, path) {
        return;
    }
    state
        .settings
        .imported_character_sources
        .push(path.trim().to_owned());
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
    let accessory_targets = draft
        .parts
        .iter()
        .filter_map(|r| r.accessory_target.map(|target| (r.slot_id.clone(), target)))
        .collect();
    let id = draft.id.trim().to_owned();
    let name = draft.name.trim().to_owned();
    draft.saving = true;
    fx.push(Effect::CommitCharacterImport {
        id,
        name,
        parts,
        accessory_targets,
    });
}
