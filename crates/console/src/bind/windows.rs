//! 独立弹出的表情编辑器窗口与角色编辑器窗口的创建、显隐与主题同步。

use super::{char_editor, editor, push, sync};
use crate::ui::{
    self, CharEditorStore, CharacterEditorWindow, ExpressionEditorWindow, Store, Theme,
};
use crate::view::View;
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use yume_core::Command;
use yume_core::command::{CharEditorCommand, EditorCommand};

pub(super) struct SubWindows {
    pub expr: Option<ExpressionEditorWindow>,
    pub expr_rows: Rc<VecModel<ui::EditorRow>>,
    pub char_ed: Option<CharacterEditorWindow>,
    pub char_rows: Rc<VecModel<ui::CharListRow>>,
    pub char_dirs: Rc<VecModel<ui::CharDirRow>>,
    pub char_parts: Rc<VecModel<ui::CharPartRow>>,
    pub char_exprs: Rc<VecModel<SharedString>>,
}

impl SubWindows {
    pub(super) fn new() -> Self {
        Self {
            expr: None,
            expr_rows: Rc::new(VecModel::default()),
            char_ed: None,
            char_rows: Rc::new(VecModel::default()),
            char_dirs: Rc::new(VecModel::default()),
            char_parts: Rc::new(VecModel::default()),
            char_exprs: Rc::new(VecModel::default()),
        }
    }

    pub(super) fn ensure_expr(
        &mut self,
        dispatch: &Rc<dyn Fn(Command)>,
        current: &View,
        font_family: &str,
        bg_image: &Option<slint::Image>,
    ) -> Option<&ExpressionEditorWindow> {
        if self.expr.is_none() {
            let win = match ExpressionEditorWindow::new() {
                Ok(w) => w,
                Err(e) => {
                    log::warn!("创建表情编辑器窗口失败：{e}");
                    return None;
                }
            };
            let store = win.global::<Store>();
            store.set_editor_rows(ModelRc::from(self.expr_rows.clone()));
            editor::wire(&store, dispatch);
            let close = dispatch.clone();
            win.window().on_close_requested(move || {
                close(Command::Editor(EditorCommand::Close));
                CloseRequestResponse::HideWindow
            });
            self.sync_expr_all(&win, current, font_family, bg_image);
            self.expr = Some(win);
        }
        self.expr.as_ref()
    }

    pub(super) fn ensure_char(
        &mut self,
        dispatch: &Rc<dyn Fn(Command)>,
        shown: &Rc<RefCell<Option<View>>>,
        current: &View,
        font_family: &str,
        bg_image: &Option<slint::Image>,
    ) -> Option<&CharacterEditorWindow> {
        if self.char_ed.is_none() {
            let win = match CharacterEditorWindow::new() {
                Ok(w) => w,
                Err(e) => {
                    log::warn!("创建角色编辑器窗口失败：{e}");
                    return None;
                }
            };
            let store = win.global::<CharEditorStore>();
            store.set_characters(ModelRc::from(self.char_rows.clone()));
            store.set_dirs(ModelRc::from(self.char_dirs.clone()));
            store.set_parts(ModelRc::from(self.char_parts.clone()));
            store.set_accessory_targets(ModelRc::from(Rc::new(VecModel::from(
                char_editor::accessory_target_labels(),
            ))));
            store.set_preview_expressions(ModelRc::from(self.char_exprs.clone()));
            char_editor::wire(&store, dispatch, shown);
            let close = dispatch.clone();
            win.window().on_close_requested(move || {
                close(Command::CharEditor(CharEditorCommand::Close));
                CloseRequestResponse::HideWindow
            });
            self.sync_char_all(&win, current, font_family, bg_image);
            self.char_ed = Some(win);
        }
        self.char_ed.as_ref()
    }

    pub(super) fn sync_expr_all(
        &self,
        win: &ExpressionEditorWindow,
        v: &View,
        font_family: &str,
        bg_image: &Option<slint::Image>,
    ) {
        let theme = win.global::<Theme>();
        apply_theme_snapshot(&theme, v, font_family, bg_image);
        let store = win.global::<Store>();
        store.set_settings(push::settings(v));
        store.set_editor(editor::push_editor(&v.editor));
        store.set_editor_draft(editor::push_draft(&v.editor_draft));
        sync(&self.expr_rows, v.editor_rows.iter().map(editor::push_row));
    }

    pub(super) fn sync_char_all(
        &self,
        win: &CharacterEditorWindow,
        v: &View,
        font_family: &str,
        bg_image: &Option<slint::Image>,
    ) {
        let theme = win.global::<Theme>();
        apply_theme_snapshot(&theme, v, font_family, bg_image);
        win.global::<Store>().set_settings(push::settings(v));
        let store = win.global::<CharEditorStore>();
        store.set_editor(char_editor::push_editor(&v.char_editor));
        store.set_draft(char_editor::push_import(&v.char_import));
        sync(
            &self.char_rows,
            v.char_rows.iter().map(char_editor::push_char_row),
        );
        sync(
            &self.char_dirs,
            v.char_dirs.iter().map(char_editor::push_dir_row),
        );
        sync(
            &self.char_parts,
            v.char_parts.iter().map(char_editor::push_part_row),
        );
        sync(
            &self.char_exprs,
            v.char_preview_exprs.iter().map(SharedString::from),
        );
    }

    pub(super) fn sync_diffs(&self, prev: &View, next: &View) {
        if let Some(win) = &self.expr {
            let store = win.global::<Store>();
            if prev.settings != next.settings {
                store.set_settings(push::settings(next));
            }
            if prev.editor != next.editor {
                store.set_editor(editor::push_editor(&next.editor));
            }
            if prev.editor_rows != next.editor_rows {
                sync(
                    &self.expr_rows,
                    next.editor_rows.iter().map(editor::push_row),
                );
            }
            if prev.editor_draft != next.editor_draft {
                store.set_editor_draft(editor::push_draft(&next.editor_draft));
            }
        }
        if let Some(win) = &self.char_ed {
            let main_store = win.global::<Store>();
            if prev.settings != next.settings {
                main_store.set_settings(push::settings(next));
            }
            let store = win.global::<CharEditorStore>();
            if prev.char_editor != next.char_editor {
                store.set_editor(char_editor::push_editor(&next.char_editor));
            }
            if prev.char_import != next.char_import {
                store.set_draft(char_editor::push_import(&next.char_import));
            }
            if prev.char_rows != next.char_rows {
                sync(
                    &self.char_rows,
                    next.char_rows.iter().map(char_editor::push_char_row),
                );
            }
            if prev.char_dirs != next.char_dirs {
                sync(
                    &self.char_dirs,
                    next.char_dirs.iter().map(char_editor::push_dir_row),
                );
            }
            if prev.char_parts != next.char_parts {
                sync(
                    &self.char_parts,
                    next.char_parts.iter().map(char_editor::push_part_row),
                );
            }
            if prev.char_preview_exprs != next.char_preview_exprs {
                sync(
                    &self.char_exprs,
                    next.char_preview_exprs.iter().map(SharedString::from),
                );
            }
        }
    }
}

pub(super) fn apply_theme_snapshot(
    theme: &Theme<'_>,
    v: &View,
    font_family: &str,
    bg_image: &Option<slint::Image>,
) {
    if let Some(palette) = v.palette {
        push::apply_palette(theme, palette);
    }
    if let Some(radii) = v.radii {
        push::apply_radii(theme, radii);
    }
    if v.font_size > 0 {
        push::apply_font_size(theme, v.font_size);
    }
    if !font_family.is_empty() {
        theme.set_font_family(font_family.into());
    }
    match bg_image {
        Some(img) => {
            theme.set_bg_image(img.clone());
            theme.set_has_bg_image(true);
        }
        None => {
            theme.set_bg_image(slint::Image::default());
            theme.set_has_bg_image(false);
        }
    }
}
