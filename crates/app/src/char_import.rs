//! 新角色文件夹扫描、800×800 PNG 规范化、动态预览驱动与落盘安装。

use crate::clock::Mono;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;
use yume_beat::MotionFrame;
use yume_character::pack::builder::{
    STANDARD_CANVAS, build_manifest_and_expressions, build_memory_pack, match_part_slot, part_slots,
};
use yume_character::pack::{EXPRESSIONS_FILE, MANIFEST_FILE, PackInfo};
use yume_character::sprite::{decode_png, encode_png, resize_decoded};
use yume_character::{CharacterRenderer, Frame, LayeredCharacter};
use yume_console::Console;
use yume_core::Command;
use yume_core::command::CharEditorCommand;
use yume_core::derive::PetScene;
use yume_core::model::char_editor::{
    AccessoryPartTarget, CharImportDraft, CharPreviewMode, PartMappingRow, slugify_character_id,
};
use yume_core::model::events::ActivityMode;

/// 从待导入目录扫描已命名 PNG 部件，并生成预裁剪与 800×800 适配后的内存字节表。
///
/// # Errors
/// 找不到或无法读取目录下任何有效图片时返回中文说明。
pub fn scan_import_folder(
    folder: &Path,
    existing_ids: &[&str],
) -> Result<(CharImportDraft, HashMap<String, Vec<u8>>), String> {
    let entries = std::fs::read_dir(folder).map_err(|e| format!("无法读取所选文件夹：{e}"))?;
    let mut png_files = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            png_files.push(p);
        }
    }
    png_files.sort();
    if png_files.is_empty() {
        return Err("所选文件夹里没有找到 PNG 图片文件".into());
    }

    let folder_name = folder
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("新角色")
        .to_owned();
    let manifest_info = std::fs::read(folder.join(MANIFEST_FILE))
        .ok()
        .and_then(|b| PackInfo::parse(&b).ok());
    let name = manifest_info
        .as_ref()
        .map(|i| i.name.clone())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| folder_name.clone());
    let id_hint = manifest_info
        .as_ref()
        .map_or(folder_name.as_str(), |i| i.id.as_str());
    let id = slugify_character_id(id_hint, existing_ids);

    struct MatchedPart {
        path: String,
        filename: String,
        fitted: FittedPng,
    }

    let mut matched: HashMap<&'static str, MatchedPart> = HashMap::new();
    let mut unmatched_files = Vec::new();
    for path in png_files {
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        if let Some(def) = match_part_slot(stem)
            && !matched.contains_key(def.id)
        {
            let Ok(fitted) = load_and_fit_png(&path) else {
                unmatched_files.push(file_name);
                continue;
            };
            matched.insert(
                def.id,
                MatchedPart {
                    path: path.to_string_lossy().into_owned(),
                    filename: file_name,
                    fitted,
                },
            );
        } else {
            unmatched_files.push(file_name);
        }
    }

    let mut cached_pngs = HashMap::new();
    let parts: Vec<PartMappingRow> = part_slots()
        .iter()
        .map(|def| {
            if let Some(item) = matched.get(def.id) {
                cached_pngs.insert(def.id.to_owned(), item.fitted.bytes.clone());
                PartMappingRow {
                    slot_id: def.id.to_owned(),
                    label: def.label.to_owned(),
                    category: def.category.to_owned(),
                    source_path: Some(item.path.clone()),
                    filename: item.filename.clone(),
                    original_size: Some(item.fitted.original_size),
                    auto_resized: item.fitted.auto_resized,
                    accessory_slot: def.accessory_slot,
                    accessory_target: def.default_target,
                }
            } else {
                PartMappingRow {
                    slot_id: def.id.to_owned(),
                    label: def.label.to_owned(),
                    category: def.category.to_owned(),
                    source_path: None,
                    filename: String::new(),
                    original_size: None,
                    auto_resized: false,
                    accessory_slot: def.accessory_slot,
                    accessory_target: def.default_target,
                }
            }
        })
        .collect();

    let draft = CharImportDraft {
        source_dir: folder.to_string_lossy().into_owned(),
        id,
        name,
        parts,
        unmatched_files,
        preview_mode: CharPreviewMode::Chill,
        preview_expression: "neutral".into(),
        preview_timer: false,
        available_expressions: default_preview_expressions(),
        error: None,
        saving: false,
    };
    Ok((draft, cached_pngs))
}

fn default_preview_expressions() -> Vec<(String, String)> {
    vec![
        ("neutral".into(), "自然".into()),
        ("happy".into(), "开心".into()),
        ("sad".into(), "难过".into()),
        ("think".into(), "思考".into()),
        ("doze".into(), "打瞌睡".into()),
        ("shock".into(), "震惊".into()),
        ("love".into(), "喜欢".into()),
    ]
}

/// 按 800×800 标准画布适配后的 PNG 结果。
pub struct FittedPng {
    pub original_size: (u32, u32),
    pub auto_resized: bool,
    pub bytes: Vec<u8>,
}

/// 读取单张 PNG 并如有需要等比居中缩放至 800×800。
///
/// # Errors
/// 读取、解码或编码失败时返回中文错误。
pub fn load_and_fit_png(path: &Path) -> Result<FittedPng, String> {
    let raw = std::fs::read(path).map_err(|e| format!("无法读取图片：{e}"))?;
    let decoded = decode_png(&raw)?;
    let original_size = (decoded.width, decoded.height);
    if original_size == (STANDARD_CANVAS, STANDARD_CANVAS) {
        Ok(FittedPng {
            original_size,
            auto_resized: false,
            bytes: raw,
        })
    } else {
        let fitted = resize_decoded(&decoded, STANDARD_CANVAS, STANDARD_CANVAS);
        let bytes = encode_png(&fitted)?;
        Ok(FittedPng {
            original_size,
            auto_resized: true,
            bytes,
        })
    }
}

/// 为单个部件槽位弹出 PNG 选择框。
pub fn pick_part(owner: Option<isize>, slot_id: &str) -> (Option<Vec<u8>>, Command) {
    let Some(path) =
        yume_win::pick_open_file(owner, "选择部件透明 PNG", "PNG 图片 (*.png)", "*.png")
    else {
        return (None, Command::Tick);
    };
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_owned();
    match load_and_fit_png(&path) {
        Ok(fitted) => (
            Some(fitted.bytes),
            Command::CharEditor(CharEditorCommand::PartPicked {
                slot_id: slot_id.to_owned(),
                path: path.to_string_lossy().into_owned(),
                filename,
                original_size: fitted.original_size,
                auto_resized: fitted.auto_resized,
            }),
        ),
        Err(msg) => (
            None,
            Command::CharEditor(CharEditorCommand::PartRejected(msg)),
        ),
    }
}

/// 将确认导入的新角色写出至 `%APPDATA%\韵梦桌伴\characters\<id>\`。
///
/// # Errors
/// 找不到用户目录或磁盘写入失败时返回中文错误。
pub fn commit_import(
    user_dir: Option<&Path>,
    id: &str,
    name: &str,
    parts: &[(String, String)],
    accessory_targets: &HashMap<String, AccessoryPartTarget>,
    cached_pngs: &HashMap<String, Vec<u8>>,
) -> Result<(), String> {
    let Some(base) = user_dir else {
        return Err("找不到用户数据目录，无法保存角色包".into());
    };
    let dest_dir = base.join("characters").join(id);
    std::fs::create_dir_all(&dest_dir).map_err(|e| format!("创建角色目录失败：{e}"))?;

    let mut present_slots = std::collections::HashSet::new();
    for (slot_id, src_path) in parts {
        let bytes = if let Some(cached) = cached_pngs.get(slot_id) {
            cached.clone()
        } else {
            load_and_fit_png(Path::new(src_path))?.bytes
        };
        std::fs::write(dest_dir.join(format!("{slot_id}.png")), bytes)
            .map_err(|e| format!("写入 {slot_id}.png 失败：{e}"))?;
        present_slots.insert(slot_id.as_str());
    }

    let (manifest, expressions) =
        build_manifest_and_expressions(id, name, &present_slots, accessory_targets);
    let m_json =
        serde_json::to_string_pretty(&manifest).map_err(|e| format!("序列化清单失败：{e}"))?;
    let e_json = expressions.to_pretty_json()?;
    yume_win::storage::write_text_atomic(&dest_dir.join(MANIFEST_FILE), &m_json)
        .map_err(|e| format!("写入 {MANIFEST_FILE} 失败：{e}"))?;
    yume_win::storage::write_text_atomic(&dest_dir.join(EXPRESSIONS_FILE), &e_json)
        .map_err(|e| format!("写入 {EXPRESSIONS_FILE} 失败：{e}"))?;
    Ok(())
}

/// 驱动独立角色编辑器中的 30 fps 实时预览渲染器。
pub struct PreviewSession {
    pub cached_pngs: HashMap<String, Vec<u8>>,
    renderer: Option<LayeredCharacter>,
    frame: Frame,
    mono: Mono,
    timer: slint::Timer,
}

impl PreviewSession {
    #[must_use]
    pub fn new(mono: Mono) -> Self {
        Self {
            cached_pngs: HashMap::new(),
            renderer: None,
            frame: Frame::default(),
            mono,
            timer: slint::Timer::default(),
        }
    }

    pub fn clear(&mut self, console: &Console) {
        self.timer.stop();
        self.renderer = None;
        self.cached_pngs.clear();
        console.clear_char_preview_frame();
    }

    pub fn rebuild(&mut self, draft: &CharImportDraft, console: &Console) {
        let slot_pngs: Vec<(String, Vec<u8>)> = draft
            .parts
            .iter()
            .filter(|r| r.source_path.is_some())
            .filter_map(|r| {
                self.cached_pngs
                    .get(&r.slot_id)
                    .map(|bytes| (r.slot_id.clone(), bytes.clone()))
            })
            .collect();
        if slot_pngs.is_empty() {
            self.timer.stop();
            self.renderer = None;
            console.clear_char_preview_frame();
            return;
        }
        let accessory_targets: HashMap<String, AccessoryPartTarget> = draft
            .parts
            .iter()
            .filter_map(|r| r.accessory_target.map(|t| (r.slot_id.clone(), t)))
            .collect();
        let safe_id = if draft.id.is_empty() {
            "preview"
        } else {
            draft.id.as_str()
        };
        let safe_name = if draft.name.is_empty() {
            "预览角色"
        } else {
            draft.name.as_str()
        };
        match build_memory_pack(safe_id, safe_name, &slot_pngs, &accessory_targets) {
            Ok(pack) => {
                self.renderer = Some(LayeredCharacter::new(pack, 7));
                if !self.timer.running() {
                    self.timer.start(
                        slint::TimerMode::Repeated,
                        Duration::from_millis(33),
                        || {
                            crate::app::with_app(|app| app.step_char_preview());
                        },
                    );
                }
            }
            Err(e) => {
                log::warn!("构建角色导入预览失败：{e}");
                self.renderer = None;
                console.clear_char_preview_frame();
            }
        }
    }

    pub fn step(&mut self, draft: &CharImportDraft, console: &Console) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let now = self.mono.now_ms();
        let is_music = draft.preview_mode == CharPreviewMode::Music;
        let is_study = draft.preview_mode == CharPreviewMode::Study;
        let accessory = matches!(
            draft.preview_expression.as_str(),
            "think" | "doze" | "shock" | "love"
        )
        .then(|| draft.preview_expression.clone());
        let base_expression = if accessory.is_some() {
            "neutral".to_owned()
        } else {
            draft.preview_expression.clone()
        };
        let scene = PetScene {
            activity: if is_study {
                ActivityMode::Study
            } else {
                ActivityMode::Chill
            },
            music: is_music,
            follow_beat: is_music,
            head_beat_style: yume_core::model::settings::HeadBeatStyle::Nod,
            timer_running: draft.preview_timer,
            base_expression,
            accessory_expression: accessory,
            event: None,
            dozing: draft.preview_expression == "doze" && !is_music,
            accessories_visible: [true, true, true],
            hide_body: false,
        };
        let period = 500.0;
        let phase = (now % period) / period;
        let motion = if is_music {
            MotionFrame {
                beat: phase < 0.08,
                onset: phase < 0.08,
                strength: 0.85,
                level: 0.65,
                bass: 0.72,
                bpm: 120.0,
                beats: 16,
                locked: true,
                next_beat_at: Some(now - (now % period) + period),
                period_ms: Some(period),
            }
        } else {
            MotionFrame::default()
        };
        renderer.advance(now, &scene, &motion);
        if renderer.render(&mut self.frame, 0.75) {
            console.set_char_preview_frame(
                self.frame.bgra(),
                self.frame.width(),
                self.frame.height(),
            );
        }
    }
}
