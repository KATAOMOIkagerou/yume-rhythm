//! 独立角色编辑器视图投影（不依赖 Slint）。

use super::file_name;
use yume_core::AppState;
use yume_core::model::char_editor::CharPreviewMode;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharEditorView {
    pub open: bool,
    pub current_name: String,
    pub current_dir: String,
    pub status: String,
    pub status_failed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharListRow {
    pub id: String,
    pub name: String,
    pub dir: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharDirRow {
    pub path: String,
    pub removable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharPartRow {
    pub slot_id: String,
    pub label: String,
    pub category: String,
    pub filename: String,
    pub size_text: String,
    pub matched: bool,
    pub auto_resized: bool,
    pub is_accessory: bool,
    pub target_index: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharImportView {
    pub active: bool,
    pub source_dir: String,
    pub id: String,
    pub name: String,
    pub matched_count: i32,
    pub total_count: i32,
    pub resized_count: i32,
    pub unmatched_hint: String,
    pub preview_mode: i32,
    pub preview_expr_index: i32,
    pub preview_timer: bool,
    pub error: String,
    pub saving: bool,
}

pub(super) fn project_editor(state: &AppState) -> CharEditorView {
    let ce = state.char_editor();
    let cur_id = &state.settings().character;
    let current_name = state
        .character()
        .available
        .iter()
        .find(|c| &c.id == cur_id)
        .map(|c| c.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| state.character().name.clone());
    CharEditorView {
        open: ce.open,
        current_name,
        current_dir: state.character().dir.clone().unwrap_or_default(),
        status: ce.status.clone().unwrap_or_default(),
        status_failed: ce.status_failed,
    }
}

pub(super) fn project_characters(state: &AppState) -> Vec<CharListRow> {
    let active_id = &state.settings().character;
    state
        .character()
        .available
        .iter()
        .map(|c| CharListRow {
            id: c.id.clone(),
            name: c.name.clone(),
            dir: c.dir.clone(),
            active: &c.id == active_id,
        })
        .collect()
}

pub(super) fn project_dirs(state: &AppState) -> Vec<CharDirRow> {
    state
        .settings()
        .extra_character_dirs
        .iter()
        .map(|path| CharDirRow {
            path: path.clone(),
            removable: true,
        })
        .collect()
}

pub(super) fn project_import(
    state: &AppState,
) -> (CharImportView, Vec<CharPartRow>, Vec<String>, Vec<String>) {
    let Some(draft) = state.char_editor().draft.as_ref() else {
        return (
            CharImportView::default(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
    };

    let mut matched_count = 0i32;
    let mut resized_count = 0i32;
    let parts: Vec<CharPartRow> = draft
        .parts
        .iter()
        .map(|p| {
            let matched = p.source_path.is_some();
            if matched {
                matched_count += 1;
            }
            if p.auto_resized {
                resized_count += 1;
            }
            let size_text = match p.original_size {
                Some((w, h)) => format!("{w}×{h}"),
                None => String::new(),
            };
            CharPartRow {
                slot_id: p.slot_id.clone(),
                label: p.label.clone(),
                category: p.category.clone(),
                filename: if p.filename.is_empty() {
                    p.source_path
                        .as_deref()
                        .map(file_name)
                        .unwrap_or_default()
                        .to_owned()
                } else {
                    p.filename.clone()
                },
                size_text,
                matched,
                auto_resized: p.auto_resized,
                is_accessory: p.accessory_slot.is_some(),
                target_index: p
                    .accessory_target
                    .map_or(0, |t| i32::try_from(t.index()).unwrap_or(0)),
            }
        })
        .collect();

    let total_count = i32::try_from(parts.len()).unwrap_or(0);
    let unmatched_hint = if draft.unmatched_files.is_empty() {
        String::new()
    } else {
        let preview: Vec<&str> = draft
            .unmatched_files
            .iter()
            .take(4)
            .map(String::as_str)
            .collect();
        let tail = if draft.unmatched_files.len() > 4 {
            format!(" 等 {} 个文件", draft.unmatched_files.len())
        } else {
            String::new()
        };
        format!(
            "以下未自动识别的 PNG 可在右侧手动对应：{}{}",
            preview.join("、"),
            tail
        )
    };

    let expr_ids: Vec<String> = draft
        .available_expressions
        .iter()
        .map(|(id, _)| id.clone())
        .collect();
    let expr_labels: Vec<String> = draft
        .available_expressions
        .iter()
        .map(|(_, label)| label.clone())
        .collect();
    let preview_expr_index = expr_ids
        .iter()
        .position(|id| id == &draft.preview_expression)
        .and_then(|i| i32::try_from(i).ok())
        .unwrap_or(0);

    let view = CharImportView {
        active: true,
        source_dir: draft.source_dir.clone(),
        id: draft.id.clone(),
        name: draft.name.clone(),
        matched_count,
        total_count,
        resized_count,
        unmatched_hint,
        preview_mode: match draft.preview_mode {
            CharPreviewMode::Chill => 0,
            CharPreviewMode::Study => 1,
            CharPreviewMode::Music => 2,
        },
        preview_expr_index,
        preview_timer: draft.preview_timer,
        error: draft.error.clone().unwrap_or_default(),
        saving: draft.saving,
    };
    (view, parts, expr_labels, expr_ids)
}
