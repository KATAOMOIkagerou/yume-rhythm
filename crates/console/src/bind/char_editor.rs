//! 独立角色编辑器窗口的 Slint 推送与回调绑定。

use crate::ui::{self, CharEditorStore};
use crate::view::{CharDirRow, CharEditorView, CharImportView, CharListRow, CharPartRow, View};
use slint::SharedString;
use std::cell::RefCell;
use std::rc::Rc;
use yume_core::Command;
use yume_core::command::{CharEditorCommand, CharacterCommand, SettingsCommand};
use yume_core::model::char_editor::{AccessoryPartTarget, CharPreviewMode};

pub(super) fn push_editor(v: &CharEditorView) -> ui::CharEditorView {
    ui::CharEditorView {
        open: v.open,
        current_name: v.current_name.as_str().into(),
        current_dir: v.current_dir.as_str().into(),
        status: v.status.as_str().into(),
        status_failed: v.status_failed,
    }
}

pub(super) fn push_import(v: &CharImportView) -> ui::CharImportView {
    ui::CharImportView {
        active: v.active,
        source_dir: v.source_dir.as_str().into(),
        id: v.id.as_str().into(),
        name: v.name.as_str().into(),
        matched_count: v.matched_count,
        total_count: v.total_count,
        resized_count: v.resized_count,
        unmatched_hint: v.unmatched_hint.as_str().into(),
        preview_mode: v.preview_mode,
        preview_expr_index: v.preview_expr_index,
        preview_timer: v.preview_timer,
        error: v.error.as_str().into(),
        saving: v.saving,
    }
}

pub(super) fn push_char_row(r: &CharListRow) -> ui::CharListRow {
    ui::CharListRow {
        id: r.id.as_str().into(),
        name: r.name.as_str().into(),
        dir: r.dir.as_str().into(),
        active: r.active,
    }
}

pub(super) fn push_dir_row(r: &CharDirRow) -> ui::CharDirRow {
    ui::CharDirRow {
        path: r.path.as_str().into(),
        removable: r.removable,
    }
}

pub(super) fn push_part_row(r: &CharPartRow) -> ui::CharPartRow {
    ui::CharPartRow {
        slot_id: r.slot_id.as_str().into(),
        label: r.label.as_str().into(),
        category: r.category.as_str().into(),
        filename: r.filename.as_str().into(),
        size_text: r.size_text.as_str().into(),
        matched: r.matched,
        auto_resized: r.auto_resized,
        is_accessory: r.is_accessory,
        target_index: r.target_index,
    }
}

pub(super) fn accessory_target_labels() -> Vec<SharedString> {
    AccessoryPartTarget::ALL
        .into_iter()
        .map(|t| SharedString::from(t.label()))
        .collect()
}

pub(super) fn wire(
    store: &CharEditorStore<'_>,
    dispatch: &Rc<dyn Fn(Command)>,
    shown: &Rc<RefCell<Option<View>>>,
) {
    let send = |f: fn() -> Command| {
        let d = dispatch.clone();
        move || d(f())
    };
    store.on_close(send(|| Command::CharEditor(CharEditorCommand::Close)));
    store.on_open_folder(send(|| Command::Character(CharacterCommand::OpenFolder)));
    store.on_reload_character(send(|| Command::Character(CharacterCommand::Reload)));
    store.on_pick_extra_dir(send(|| {
        Command::Settings(SettingsCommand::PickExtraCharacterDir)
    }));
    store.on_pick_import_folder(send(|| {
        Command::CharEditor(CharEditorCommand::PickImportFolder)
    }));
    store.on_cancel_draft(send(|| Command::CharEditor(CharEditorCommand::CancelDraft)));
    store.on_confirm_import(send(|| {
        Command::CharEditor(CharEditorCommand::ConfirmImport)
    }));

    let d = dispatch.clone();
    store.on_select_character(move |id| {
        d(Command::Character(CharacterCommand::Select(id.into())));
    });
    let d = dispatch.clone();
    store.on_remove_extra_dir(move |dir| {
        d(Command::Settings(SettingsCommand::RemoveExtraCharacterDir(
            dir.into(),
        )));
    });
    let d = dispatch.clone();
    store.on_set_name(move |name| {
        d(Command::CharEditor(CharEditorCommand::SetName(name.into())));
    });
    let d = dispatch.clone();
    store.on_set_id(move |id| {
        d(Command::CharEditor(CharEditorCommand::SetId(id.into())));
    });
    let d = dispatch.clone();
    store.on_pick_part(move |slot| {
        d(Command::CharEditor(CharEditorCommand::PickPart(
            slot.into(),
        )));
    });
    let d = dispatch.clone();
    store.on_clear_part(move |slot| {
        d(Command::CharEditor(CharEditorCommand::ClearPart(
            slot.into(),
        )));
    });
    let d = dispatch.clone();
    store.on_set_part_target(move |slot, idx| {
        if let Some(target) = usize::try_from(idx)
            .ok()
            .and_then(AccessoryPartTarget::from_index)
        {
            d(Command::CharEditor(CharEditorCommand::SetPartTarget {
                slot_id: slot.into(),
                target,
            }));
        }
    });
    let d = dispatch.clone();
    store.on_set_preview_mode(move |idx| {
        let mode = match idx {
            1 => CharPreviewMode::Study,
            2 => CharPreviewMode::Music,
            _ => CharPreviewMode::Chill,
        };
        d(Command::CharEditor(CharEditorCommand::SetPreviewMode(mode)));
    });
    let d = dispatch.clone();
    let s = shown.clone();
    store.on_set_preview_expr(move |idx| {
        let id = s
            .borrow()
            .as_ref()
            .and_then(|v| {
                usize::try_from(idx)
                    .ok()
                    .and_then(|i| v.char_preview_expr_ids.get(i))
            })
            .cloned();
        if let Some(expr_id) = id {
            d(Command::CharEditor(
                CharEditorCommand::SetPreviewExpression(expr_id),
            ));
        }
    });
    let d = dispatch.clone();
    store.on_set_preview_timer(move |on| {
        d(Command::CharEditor(CharEditorCommand::SetPreviewTimer(on)));
    });
}
