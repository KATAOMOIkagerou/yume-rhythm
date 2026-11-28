//! 把 `View` 写进 Slint，把界面回调翻译成 `Command`。
//!
//! 只推送有变化的部分；列表原地更新（不整体替换），避免正在输入的待办失去焦点。

mod callbacks;
mod char_editor;
mod editor;
mod font_filter;
mod push;
mod windows;

use crate::fonts::apply_font_stack;
use crate::ui::{
    self, CharEditorStore, CharacterEditorWindow, ConsoleWindow, ExpressionEditorWindow, Store,
    Theme,
};
use crate::view::{self, View};
use slint::{CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use windows::SubWindows;
use yume_core::command::PetCommand;
use yume_core::{AppState, Command, WallMs};

/// 控制台窗口及独立编辑器窗口管理。只能在 Slint 事件循环所在的线程上使用。
pub struct Console {
    window: ConsoleWindow,
    dispatch: Rc<dyn Fn(Command)>,
    /// 最近一次推送的内容。回调用它把下标换成 id。
    shown: Rc<RefCell<Option<View>>>,
    font_filter: Rc<RefCell<font_filter::FontFilterState>>,
    models: Models,
    sub: RefCell<SubWindows>,
    active_font_family: RefCell<String>,
    active_bg_image: RefCell<Option<slint::Image>>,
}

struct Models {
    todo_items: Rc<VecModel<ui::TodoRow>>,
    base: Rc<VecModel<ui::ExpressionChip>>,
    accessory: Rc<VecModel<ui::ExpressionChip>>,
    editor_rows: Rc<VecModel<ui::EditorRow>>,
    devices: Rc<VecModel<SharedString>>,
    characters: Rc<VecModel<SharedString>>,
    accent_presets: Rc<VecModel<ui::AccentOption>>,
    shortcuts: Rc<VecModel<ui::ShortcutItem>>,
    zh_fonts: Rc<VecModel<ui::FontOption>>,
    en_fonts: Rc<VecModel<ui::FontOption>>,
}

impl Console {
    /// 创建窗口（不显示）。`dispatch` 收到用户操作产生的命令。
    ///
    /// # Errors
    /// 无法创建窗口（例如没有可用的图形后端）时返回错误。
    pub fn new(dispatch: Rc<dyn Fn(Command)>) -> Result<Self, slint::PlatformError> {
        let window = ConsoleWindow::new()?;
        let models = Models {
            todo_items: Rc::new(VecModel::default()),
            base: Rc::new(VecModel::default()),
            accessory: Rc::new(VecModel::default()),
            editor_rows: Rc::new(VecModel::default()),
            devices: Rc::new(VecModel::default()),
            characters: Rc::new(VecModel::default()),
            accent_presets: Rc::new(VecModel::default()),
            shortcuts: Rc::new(VecModel::default()),
            zh_fonts: Rc::new(VecModel::default()),
            en_fonts: Rc::new(VecModel::default()),
        };
        let store = window.global::<Store>();
        store.set_todo_items(ModelRc::from(models.todo_items.clone()));
        store.set_base_expressions(ModelRc::from(models.base.clone()));
        store.set_accessory_expressions(ModelRc::from(models.accessory.clone()));
        store.set_editor_rows(ModelRc::from(models.editor_rows.clone()));
        store.set_devices(ModelRc::from(models.devices.clone()));
        store.set_characters(ModelRc::from(models.characters.clone()));
        store.set_accent_presets(ModelRc::from(models.accent_presets.clone()));
        store.set_shortcuts(ModelRc::from(models.shortcuts.clone()));
        store.set_zh_fonts(ModelRc::from(models.zh_fonts.clone()));
        store.set_en_fonts(ModelRc::from(models.en_fonts.clone()));

        let shown = Rc::new(RefCell::new(None));
        let font_filter = Rc::new(RefCell::new(font_filter::FontFilterState::default()));
        callbacks::wire(&store, &dispatch, &shown);
        font_filter::wire(
            &store,
            &shown,
            &font_filter,
            &models.zh_fonts,
            &models.en_fonts,
        );
        let close = dispatch.clone();
        window.window().on_close_requested(move || {
            close(Command::Pet(PetCommand::HideConsole));
            CloseRequestResponse::HideWindow
        });
        Ok(Self {
            window,
            dispatch,
            shown,
            font_filter,
            models,
            sub: RefCell::new(SubWindows::new()),
            active_font_family: RefCell::new(String::new()),
            active_bg_image: RefCell::new(None),
        })
    }

    #[must_use]
    pub fn window(&self) -> &ConsoleWindow {
        &self.window
    }

    /// 显示或隐藏窗口。
    ///
    /// # Errors
    /// 窗口系统拒绝时返回错误。
    pub fn set_visible(&self, visible: bool) -> Result<(), slint::PlatformError> {
        if visible {
            self.window.show()
        } else {
            self.window.hide()
        }
    }

    /// 显示或隐藏独立表情编辑器窗口。
    ///
    /// # Errors
    /// 窗口系统拒绝时返回错误。
    pub fn set_expr_visible(&self, visible: bool) -> Result<(), slint::PlatformError> {
        if visible {
            let current = self.shown.borrow().clone().unwrap_or_default();
            let font = self.active_font_family.borrow().clone();
            let bg = self.active_bg_image.borrow().clone();
            let mut sub = self.sub.borrow_mut();
            if let Some(win) = sub.ensure_expr(&self.dispatch, &current, &font, &bg) {
                return win.show();
            }
            Ok(())
        } else if let Some(win) = self.sub.borrow().expr.as_ref() {
            win.hide()
        } else {
            Ok(())
        }
    }

    /// 显示或隐藏独立角色编辑器窗口。
    ///
    /// # Errors
    /// 窗口系统拒绝时返回错误。
    pub fn set_char_visible(&self, visible: bool) -> Result<(), slint::PlatformError> {
        if visible {
            let current = self.shown.borrow().clone().unwrap_or_default();
            let font = self.active_font_family.borrow().clone();
            let bg = self.active_bg_image.borrow().clone();
            let mut sub = self.sub.borrow_mut();
            if let Some(win) = sub.ensure_char(&self.dispatch, &self.shown, &current, &font, &bg) {
                return win.show();
            }
            Ok(())
        } else if let Some(win) = self.sub.borrow().char_ed.as_ref() {
            win.hide()
        } else {
            Ok(())
        }
    }

    /// 控制台的原生窗口句柄（Windows 上是 HWND）。窗口显示过之后才有。
    #[must_use]
    pub fn native_handle(&self) -> Option<isize> {
        raw_hwnd(self.window.window())
    }

    #[must_use]
    pub fn expr_native_handle(&self) -> Option<isize> {
        self.sub
            .borrow()
            .expr
            .as_ref()
            .and_then(|w| raw_hwnd(w.window()))
    }

    #[must_use]
    pub fn char_native_handle(&self) -> Option<isize> {
        self.sub
            .borrow()
            .char_ed
            .as_ref()
            .and_then(|w| raw_hwnd(w.window()))
    }

    /// 更新角色编辑器中的动态预览图像（输入为预乘 BGRA 字节）。
    pub fn set_char_preview_frame(&self, bgra: &[u8], width: u32, height: u32) {
        if width == 0 || height == 0 {
            self.clear_char_preview_frame();
            return;
        }
        let rgba: Vec<u8> = bgra
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[b, g, r, a]| [r, g, b, a])
            .collect();
        let Some(sub_buf) = Some(
            slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, width, height),
        ) else {
            return;
        };
        let img = slint::Image::from_rgba8_premultiplied(sub_buf);
        if let Some(win) = self.sub.borrow().char_ed.as_ref() {
            let store = win.global::<CharEditorStore>();
            store.set_preview_image(img);
            store.set_has_preview_image(true);
        }
    }

    pub fn clear_char_preview_frame(&self) {
        if let Some(win) = self.sub.borrow().char_ed.as_ref() {
            let store = win.global::<CharEditorStore>();
            store.set_has_preview_image(false);
            store.set_preview_image(slint::Image::default());
        }
    }

    /// 界面字体。默认是 Windows 的微软雅黑。
    pub fn set_font_family(&self, family: &str) {
        *self.active_font_family.borrow_mut() = family.to_owned();
        self.window.global::<Theme>().set_font_family(family.into());
        let sub = self.sub.borrow();
        if let Some(win) = &sub.expr {
            win.global::<Theme>().set_font_family(family.into());
        }
        if let Some(win) = &sub.char_ed {
            win.global::<Theme>().set_font_family(family.into());
        }
    }

    /// 设置或清除控制台窗口背景图片（同步应用至独立编辑器窗口）。
    ///
    /// # Errors
    /// 图片文件不存在或无法解码时返回中文错误。
    pub fn set_background_image(&self, path: Option<&str>) -> Result<(), String> {
        let apply = |theme: &Theme<'_>, img: Option<&slint::Image>| match img {
            Some(i) => {
                theme.set_bg_image(i.clone());
                theme.set_has_bg_image(true);
            }
            None => {
                theme.set_has_bg_image(false);
                theme.set_bg_image(slint::Image::default());
            }
        };
        let loaded = match path {
            None => None,
            Some(p) => Some(
                slint::Image::load_from_path(Path::new(p))
                    .map_err(|e| format!("无法加载背景图片：{e}"))?,
            ),
        };
        *self.active_bg_image.borrow_mut() = loaded.clone();
        apply(&self.window.global::<Theme>(), loaded.as_ref());
        let sub = self.sub.borrow();
        if let Some(win) = &sub.expr {
            apply(&win.global::<Theme>(), loaded.as_ref());
        }
        if let Some(win) = &sub.char_ed {
            apply(&win.global::<Theme>(), loaded.as_ref());
        }
        Ok(())
    }

    /// 供测试或外部检查访问已创建的独立表情编辑器窗口。
    pub fn with_expr_window(&self, f: impl FnOnce(&ExpressionEditorWindow)) {
        let current = self.shown.borrow().clone().unwrap_or_default();
        let font = self.active_font_family.borrow().clone();
        let bg = self.active_bg_image.borrow().clone();
        let mut sub = self.sub.borrow_mut();
        if let Some(win) = sub.ensure_expr(&self.dispatch, &current, &font, &bg) {
            f(win);
        }
    }

    /// 供测试或外部检查访问已创建的独立角色编辑器窗口。
    pub fn with_char_window(&self, f: impl FnOnce(&CharacterEditorWindow)) {
        let current = self.shown.borrow().clone().unwrap_or_default();
        let font = self.active_font_family.borrow().clone();
        let bg = self.active_bg_image.borrow().clone();
        let mut sub = self.sub.borrow_mut();
        if let Some(win) = sub.ensure_char(&self.dispatch, &self.shown, &current, &font, &bg) {
            f(win);
        }
    }

    /// 切换到第几个标签页（0 专注，1 表情，2 音乐，3 设置）。
    pub fn set_tab(&self, tab: i32) {
        self.window.set_tab(tab);
    }

    /// 按当前状态刷新界面。
    pub fn render(&self, state: &AppState, now: WallMs) {
        let next = view::project(state, now);
        let first_render = self.shown.borrow().is_none();
        let prev = self.shown.borrow_mut().take().unwrap_or_default();
        let store = self.window.global::<Store>();
        let theme = self.window.global::<Theme>();
        let m = &self.models;

        if prev.palette != next.palette
            && let Some(palette) = next.palette
        {
            push::apply_palette(&theme, palette);
            let sub = self.sub.borrow();
            if let Some(w) = &sub.expr {
                push::apply_palette(&w.global::<Theme>(), palette);
            }
            if let Some(w) = &sub.char_ed {
                push::apply_palette(&w.global::<Theme>(), palette);
            }
        }
        if prev.radii != next.radii
            && let Some(radii) = next.radii
        {
            push::apply_radii(&theme, radii);
            let sub = self.sub.borrow();
            if let Some(w) = &sub.expr {
                push::apply_radii(&w.global::<Theme>(), radii);
            }
            if let Some(w) = &sub.char_ed {
                push::apply_radii(&w.global::<Theme>(), radii);
            }
        }
        if (first_render || prev.font_size != next.font_size) && next.font_size > 0 {
            push::apply_font_size(&theme, next.font_size);
            let sub = self.sub.borrow();
            if let Some(w) = &sub.expr {
                push::apply_font_size(&w.global::<Theme>(), next.font_size);
            }
            if let Some(w) = &sub.char_ed {
                push::apply_font_size(&w.global::<Theme>(), next.font_size);
            }
        }
        if first_render || prev.font_pair != next.font_pair {
            let stack_id =
                apply_font_stack(next.font_pair.0.as_deref(), next.font_pair.1.as_deref());
            *self.active_font_family.borrow_mut() = stack_id.clone();
            theme.set_font_family(stack_id.as_str().into());
            let sub = self.sub.borrow();
            if let Some(w) = &sub.expr {
                w.global::<Theme>()
                    .set_font_family(stack_id.as_str().into());
            }
            if let Some(w) = &sub.char_ed {
                w.global::<Theme>()
                    .set_font_family(stack_id.as_str().into());
            }
        }
        if prev.header != next.header {
            store.set_header(push::header(&next));
        }
        if prev.focus != next.focus {
            store.set_focus(push::focus(&next));
        }
        if prev.todo != next.todo {
            store.set_todo(push::todo(&next));
        }
        if prev.todo_items != next.todo_items {
            sync(&m.todo_items, next.todo_items.iter().map(push::todo_row));
        }
        if prev.emotion != next.emotion {
            store.set_emotion(push::emotion(&next));
        }
        if prev.base_expressions != next.base_expressions {
            sync(&m.base, next.base_expressions.iter().map(push::chip));
        }
        if prev.accessory_expressions != next.accessory_expressions {
            sync(
                &m.accessory,
                next.accessory_expressions.iter().map(push::chip),
            );
        }
        if prev.editor != next.editor {
            store.set_editor(editor::push_editor(&next.editor));
        }
        if prev.editor_rows != next.editor_rows {
            sync(
                &m.editor_rows,
                next.editor_rows.iter().map(editor::push_row),
            );
        }
        if prev.editor_draft != next.editor_draft {
            store.set_editor_draft(editor::push_draft(&next.editor_draft));
        }
        if prev.devices != next.devices {
            sync(&m.devices, next.devices.iter().map(SharedString::from));
        }
        if prev.music != next.music {
            store.set_music(push::music(&next));
        }
        if prev.characters != next.characters {
            sync(
                &m.characters,
                next.characters.iter().map(SharedString::from),
            );
        }
        if prev.accent_presets != next.accent_presets {
            sync(
                &m.accent_presets,
                next.accent_presets.iter().map(push::accent_preset),
            );
        }
        if prev.shortcuts != next.shortcuts {
            sync(&m.shortcuts, next.shortcuts.iter().map(push::shortcut_item));
        }
        if first_render
            || prev.zh_fonts != next.zh_fonts
            || prev.settings.zh_font_index != next.settings.zh_font_index
        {
            let q = self.font_filter.borrow().zh_query.clone();
            let opts = font_filter::build_options(&next.zh_fonts, next.settings.zh_font_index, &q);
            sync(&m.zh_fonts, opts.into_iter());
        }
        if first_render
            || prev.en_fonts != next.en_fonts
            || prev.settings.en_font_index != next.settings.en_font_index
        {
            let q = self.font_filter.borrow().en_query.clone();
            let opts = font_filter::build_options(&next.en_fonts, next.settings.en_font_index, &q);
            sync(&m.en_fonts, opts.into_iter());
        }
        if prev.settings != next.settings {
            store.set_settings(push::settings(&next));
        }
        if prev.dialog != next.dialog {
            store.set_dialog(next.dialog);
        }
        self.sub.borrow().sync_diffs(&prev, &next);
        *self.shown.borrow_mut() = Some(next);
    }
}

fn raw_hwnd(win: &slint::Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = win.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// 原地更新列表：只改变化的行，多删少补。
fn sync<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: impl Iterator<Item = T>) {
    let mut len = 0;
    for (i, row) in rows.enumerate() {
        len = i + 1;
        if i < model.row_count() {
            if model.row_data(i).as_ref() != Some(&row) {
                model.set_row_data(i, row);
            }
        } else {
            model.push(row);
        }
    }
    while model.row_count() > len {
        model.remove(model.row_count() - 1);
    }
}
