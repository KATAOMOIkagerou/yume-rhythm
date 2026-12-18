//! 副作用分发：把 `yume_core::Effect` 交由文件系统、音频、角色、窗口子系统执行。

use crate::app::{App, dispatch, with_app};
use crate::beat::BeatControl;
use crate::char_import;
use crate::characters;
use crate::custom_expr;
use crate::io_tasks;
use std::path::PathBuf;
use std::time::Duration;
use yume_audio::Source;
use yume_core::command::{CharEditorCommand, CharacterCommand, SettingsCommand};
use yume_core::model::audio::{AudioSource, TempoShift};
use yume_core::{Command, Effect};

pub(crate) fn run(app: &mut App, effect: Effect) {
    match effect {
        Effect::PlayChime { path } => app.links.audio.play_chime(path.map(PathBuf::from)),
        Effect::StartAudio {
            request,
            source,
            device,
        } => {
            let source = match source {
                AudioSource::System => Source::Loopback { device },
                AudioSource::File { path } => Source::File { path: path.into() },
            };
            app.links.audio.start(request, source);
        }
        Effect::StopAudio => app.links.audio.stop(),
        Effect::ShiftTempo(shift) => {
            let shift = match shift {
                TempoShift::Double => yume_beat::TempoShift::Double,
                TempoShift::Half => yume_beat::TempoShift::Half,
            };
            let _ = app.links.beat.send(BeatControl::Shift(shift));
        }
        Effect::ListAudioDevices => app.links.audio.list_devices(),
        Effect::ScanCharacters => {
            let extra = app.state.settings().extra_character_dirs.clone();
            let list = characters::scan(&app.roots, &extra);
            dispatch(Command::Character(CharacterCommand::Scanned(list)));
        }
        Effect::LoadCharacter { id } => app.load_character(id),
        Effect::OpenSoundSettings => yume_win::open_sound_settings(),
        Effect::PickTodoMdImport => {
            let owner = app.console.native_handle();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(cmd) = io_tasks::pick_todo_md_import(owner) {
                    dispatch(cmd);
                }
            });
        }
        Effect::PickTodoMdExport => {
            let owner = app.console.native_handle();
            let list_name = app.state.todo().name().to_owned();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(cmd) = io_tasks::pick_todo_md_export(owner, &list_name) {
                    dispatch(cmd);
                }
            });
        }
        Effect::LoadTodoMd { path } => dispatch(io_tasks::load_todo_md(&path)),
        Effect::PickFontFile => {
            let owner = app.console.native_handle();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(cmd) = io_tasks::pick_font_file(owner) {
                    dispatch(cmd);
                }
            });
        }
        Effect::LoadCustomFont { path } => dispatch(io_tasks::load_custom_font(&path)),
        Effect::ListFonts => {
            let fonts = yume_console::fonts::list_system_fonts();
            dispatch(Command::Settings(SettingsCommand::FontsListed(fonts)));
        }
        Effect::PickBackgroundImage => {
            let owner = app.console.native_handle();
            let user_dir = app.user_dir.clone();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(cmd) = io_tasks::pick_background_image(owner, user_dir.as_deref()) {
                    dispatch(cmd);
                }
            });
        }
        Effect::ApplyBackgroundImage { path } => {
            if let Err(msg) = app.console.set_background_image(path.as_deref()) {
                dispatch(Command::Settings(SettingsCommand::BackgroundImageFailed(
                    msg,
                )));
            }
        }
        Effect::PickExpressionAsset { slot } => {
            let owner = app
                .console
                .expr_native_handle()
                .or_else(|| app.console.native_handle());
            let canvas = app.current_canvas;
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(cmd) = custom_expr::pick_asset(owner, slot, canvas) {
                    dispatch(cmd);
                }
            });
        }
        Effect::SaveCustomExpression(spec) => {
            let custom = characters::custom_root(app.user_dir.as_deref());
            custom_expr::save_and_dispatch(custom.as_deref(), &spec, app.current_canvas, dispatch);
        }
        Effect::DeleteCustomExpression { character, id } => {
            let custom = characters::custom_root(app.user_dir.as_deref());
            custom_expr::delete_and_dispatch(custom.as_deref(), &character, &id, dispatch);
        }
        Effect::PickCustomChime => {
            let owner = app.console.native_handle();
            let user_dir = app.user_dir.clone();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(cmd) = io_tasks::pick_custom_chime(owner, user_dir.as_deref()) {
                    dispatch(cmd);
                }
            });
        }
        Effect::OpenCharacterFolder { id } => {
            let extra = app.state.settings().extra_character_dirs.clone();
            if let Some(dir) = characters::resolve_dir(&app.roots, &extra, &id) {
                yume_win::open_folder(&dir);
            }
        }
        Effect::PickExtraCharacterDir => {
            let owner = app
                .console
                .char_native_handle()
                .or_else(|| app.console.native_handle());
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(dir) = yume_win::pick_folder(owner, "添加角色扫描文件夹") {
                    dispatch(Command::Settings(SettingsCommand::ExtraCharacterDirAdded(
                        dir.to_string_lossy().into_owned(),
                    )));
                }
            });
        }
        Effect::PickCharacterImportFolder => {
            let owner = app
                .console
                .char_native_handle()
                .or_else(|| app.console.native_handle());
            let existing: Vec<String> = app
                .state
                .character()
                .available
                .iter()
                .map(|c| c.id.clone())
                .collect();
            slint::Timer::single_shot(Duration::ZERO, move || {
                let Some(folder) = yume_win::pick_folder(owner, "选择新角色素材文件夹")
                else {
                    return;
                };
                let refs: Vec<&str> = existing.iter().map(String::as_str).collect();
                match char_import::scan_import_folder(&folder, &refs) {
                    Ok((draft, pngs)) => {
                        with_app(|a| a.char_preview.cached_pngs = pngs);
                        dispatch(Command::CharEditor(CharEditorCommand::FolderScanned(draft)));
                    }
                    Err(msg) => {
                        dispatch(Command::CharEditor(CharEditorCommand::FolderScanFailed(
                            msg,
                        )));
                    }
                }
            });
        }
        Effect::PickCharacterPart { slot_id } => {
            let owner = app
                .console
                .char_native_handle()
                .or_else(|| app.console.native_handle());
            slint::Timer::single_shot(Duration::ZERO, move || {
                let (bytes, cmd) = char_import::pick_part(owner, &slot_id);
                if let Some(png) = bytes {
                    with_app(|a| {
                        a.char_preview.cached_pngs.insert(slot_id, png);
                    });
                }
                if !matches!(cmd, Command::Tick) {
                    dispatch(cmd);
                }
            });
        }
        Effect::RebuildCharacterPreview => app.rebuild_char_preview(),
        Effect::CommitCharacterImport {
            id,
            name,
            parts,
            accessory_targets,
        } => {
            let user_dir = app.user_dir.clone();
            let cached = app.char_preview.cached_pngs.clone();
            let target_map: std::collections::HashMap<_, _> =
                accessory_targets.into_iter().collect();
            match char_import::commit_import(
                user_dir.as_deref(),
                &id,
                &name,
                &parts,
                &target_map,
                &cached,
            ) {
                Ok(()) => dispatch(Command::CharEditor(CharEditorCommand::Imported {
                    id,
                    name,
                })),
                Err(msg) => dispatch(Command::CharEditor(CharEditorCommand::ImportFailed(msg))),
            }
        }
        Effect::FocusExpressionEditor => app.focus_expr = true,
        Effect::FocusCharacterEditor => app.focus_char = true,
        Effect::ScanUnimportedCharacters { from_editor } => {
            let extra = app.state.settings().extra_character_dirs.clone();
            let installed = characters::scan(&app.roots, &extra);
            let ignored = app.state.settings().imported_character_sources.clone();
            let candidates = characters::scan_unimported(&app.roots, &extra, &installed, &ignored);
            if !candidates.is_empty() {
                dispatch(Command::CharEditor(CharEditorCommand::UnimportedFound {
                    candidates,
                    from_editor,
                }));
            }
        }
        Effect::PromptAutoImport {
            candidates,
            from_editor,
        } => {
            if app.auto_import_prompting {
                return;
            }
            app.auto_import_prompting = true;
            let owner = if from_editor {
                app.console
                    .char_native_handle()
                    .or_else(|| app.console.native_handle())
            } else {
                app.console.native_handle()
            };
            let user_dir = app.user_dir.clone();
            let extra = app.state.settings().extra_character_dirs.clone();
            let mut existing: Vec<String> = characters::scan(&app.roots, &extra)
                .into_iter()
                .map(|c| c.id)
                .collect();
            for info in &app.state.character().available {
                if !existing.contains(&info.id) {
                    existing.push(info.id.clone());
                }
            }
            let delay_ms = if from_editor { 50 } else { 250 };
            slint::Timer::single_shot(Duration::from_millis(delay_ms), move || {
                let preview_list: String = candidates
                    .iter()
                    .take(5)
                    .map(|c| format!("• {}（{} 张 PNG）", c.name, c.png_count))
                    .collect::<Vec<_>>()
                    .join("\n");
                let more = if candidates.len() > 5 {
                    format!("\n等共 {} 个角色文件夹。", candidates.len())
                } else {
                    String::new()
                };
                let msg = format!(
                    "在 characters 文件夹中发现未导入的角色：\n\n{preview_list}{more}\n\n是否立即自动匹配并导入？"
                );
                let confirmed = yume_win::confirm_yes_no(owner, "发现未导入角色 - 韵梦桌伴", &msg);
                with_app(|a| a.auto_import_prompting = false);
                if confirmed {
                    let result = crate::auto_import::auto_import_candidates(
                        user_dir.as_deref(),
                        &candidates,
                        &existing,
                    );
                    dispatch(Command::CharEditor(
                        CharEditorCommand::AutoImportCompleted {
                            result,
                            from_editor,
                        },
                    ));
                }
            });
        }
        Effect::ShowImportError {
            message,
            from_editor,
        } => {
            let owner = if from_editor {
                app.console
                    .char_native_handle()
                    .or_else(|| app.console.native_handle())
            } else {
                app.console.native_handle()
            };
            slint::Timer::single_shot(Duration::ZERO, move || {
                yume_win::show_warning(owner, "角色导入失败 - 韵梦桌伴", &message);
            });
        }
        Effect::FocusConsole => app.focus_console = true,
        Effect::Quit => app.quitting = true,
    }
}
