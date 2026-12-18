//! 自定义提示音、多角色目录、快捷键打开角色目录及独立角色编辑器测试。

use crate::clock::{Ctx, SplitMix64, WallMs};
use crate::command::{CharEditorCommand, CharacterCommand, Command, SettingsCommand, StudyCommand};
use crate::effect::Effect;
use crate::model::char_editor::{
    AutoImportResult, CharImportDraft, CharPreviewMode, PartMappingRow, UnimportedCharacter,
};
use crate::model::pet::CharacterInfo;
use crate::state::AppState;

fn send(state: &mut AppState, now: WallMs, cmd: Command) -> Vec<Effect> {
    let mut rng = SplitMix64::new(13);
    let mut ctx = Ctx::new(now, &mut rng);
    super::update(state, cmd, &mut ctx)
}

#[test]
fn custom_chime_plays_custom_path_and_resets_cleanly() {
    let mut s = AppState::default();
    let now = WallMs(2_000_000);
    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::CustomChimeLoaded {
            path: "C:/chime.wav".into(),
        }),
    );
    assert_eq!(
        s.settings().custom_chime_path.as_deref(),
        Some("C:/chime.wav")
    );
    assert_eq!(
        send(
            &mut s,
            now,
            Command::Settings(SettingsCommand::PreviewChime)
        ),
        vec![Effect::PlayChime {
            path: Some("C:/chime.wav".into())
        }]
    );

    send(&mut s, now, Command::Study(StudyCommand::SetMinutes(1)));
    send(&mut s, now, Command::Study(StudyCommand::Start));
    let fx = send(&mut s, now.plus(60_000), Command::Tick);
    assert_eq!(
        fx,
        vec![Effect::PlayChime {
            path: Some("C:/chime.wav".into())
        }]
    );

    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::ClearCustomChime),
    );
    assert_eq!(s.settings().custom_chime_path, None);
}

#[test]
fn extra_dirs_and_open_character_folder_follow_current_character() {
    let mut s = AppState::default();
    let now = WallMs(2_000_000);
    send(
        &mut s,
        now,
        Command::Character(CharacterCommand::Scanned(vec![
            CharacterInfo {
                id: "sakura".into(),
                name: "樱音".into(),
                dir: "D:/built/sakura".into(),
            },
            CharacterInfo {
                id: "miku".into(),
                name: "初音".into(),
                dir: "E:/custom/miku".into(),
            },
        ])),
    );
    assert_eq!(s.character().dir.as_deref(), Some("D:/built/sakura"));

    let fx = send(
        &mut s,
        now,
        Command::Character(CharacterCommand::Select("miku".into())),
    );
    assert_eq!(s.character().dir.as_deref(), Some("E:/custom/miku"));
    assert_eq!(fx, vec![Effect::LoadCharacter { id: "miku".into() }]);
    assert_eq!(
        send(
            &mut s,
            now,
            Command::Character(CharacterCommand::OpenFolder)
        ),
        vec![Effect::OpenCharacterFolder { id: "miku".into() }]
    );

    let fx_add = send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::ExtraCharacterDirAdded("E:/custom".into())),
    );
    assert_eq!(fx_add, vec![Effect::ScanCharacters]);
    assert_eq!(s.settings().extra_character_dirs, vec!["E:/custom"]);
}

#[test]
fn char_editor_allows_missing_parts_and_commits_import() {
    let mut s = AppState::default();
    let now = WallMs(2_000_000);
    send(
        &mut s,
        now,
        Command::Character(CharacterCommand::Scanned(vec![CharacterInfo {
            id: "sakura".into(),
            name: "樱音".into(),
            dir: "D:/chars/sakura".into(),
        }])),
    );

    let draft = CharImportDraft {
        source_dir: "D:/art/lumi".into(),
        id: "lumi".into(),
        name: "露米".into(),
        parts: vec![
            PartMappingRow {
                slot_id: "body_base".into(),
                label: "身体底图".into(),
                category: "身体".into(),
                accessory_slot: None,
                accessory_target: None,
                source_path: Some("D:/art/lumi/body.png".into()),
                filename: "body.png".into(),
                original_size: Some((1200, 1200)),
                auto_resized: true,
            },
            PartMappingRow {
                slot_id: "tail".into(),
                label: "配件1 · 尾巴".into(),
                category: "配件1".into(),
                accessory_slot: Some(crate::model::settings::AccessorySlot::Accessory1),
                accessory_target: Some(crate::model::char_editor::AccessoryPartTarget::Tail),
                source_path: Some("D:/art/lumi/tail.png".into()),
                filename: "tail.png".into(),
                original_size: Some((800, 800)),
                auto_resized: false,
            },
            PartMappingRow {
                slot_id: "eyes_neutral".into(),
                label: "自然眼睛".into(),
                category: "眼睛".into(),
                accessory_slot: None,
                accessory_target: None,
                source_path: None,
                filename: String::new(),
                original_size: None,
                auto_resized: false,
            },
        ],
        unmatched_files: vec![],
        preview_mode: CharPreviewMode::Music,
        preview_expression: "neutral".into(),
        preview_timer: false,
        available_expressions: vec![("neutral".into(), "自然".into())],
        error: None,
        saving: false,
    };

    let fx = send(
        &mut s,
        now,
        Command::CharEditor(CharEditorCommand::FolderScanned(draft)),
    );
    assert!(s.char_editor().open);
    assert!(fx.contains(&Effect::FocusCharacterEditor));
    assert!(fx.contains(&Effect::RebuildCharacterPreview));

    let fx_target = send(
        &mut s,
        now,
        Command::CharEditor(CharEditorCommand::SetPartTarget {
            slot_id: "tail".into(),
            target: crate::model::char_editor::AccessoryPartTarget::Head,
        }),
    );
    assert_eq!(fx_target, vec![Effect::RebuildCharacterPreview]);

    let fx_save = send(
        &mut s,
        now,
        Command::CharEditor(CharEditorCommand::ConfirmImport),
    );
    assert_eq!(
        fx_save,
        vec![Effect::CommitCharacterImport {
            id: "lumi".into(),
            name: "露米".into(),
            parts: vec![
                ("body_base".into(), "D:/art/lumi/body.png".into()),
                ("tail".into(), "D:/art/lumi/tail.png".into()),
            ],
            accessory_targets: vec![(
                "tail".into(),
                crate::model::char_editor::AccessoryPartTarget::Head
            )],
        }]
    );
}

#[test]
fn startup_and_editor_open_scan_unimported_and_report_errors() {
    let mut s = AppState::default();
    let now = WallMs(2_000_000);
    let startup_fx = send(&mut s, now, Command::Startup);
    assert!(startup_fx.contains(&Effect::ScanUnimportedCharacters { from_editor: false }));

    let open_fx = send(&mut s, now, Command::CharEditor(CharEditorCommand::Open));
    assert!(open_fx.contains(&Effect::ScanUnimportedCharacters { from_editor: true }));

    let candidate = UnimportedCharacter {
        dir: "D:/chars/raw_lumi".into(),
        name: "raw_lumi".into(),
        png_count: 3,
    };
    let prompt_fx = send(
        &mut s,
        now,
        Command::CharEditor(CharEditorCommand::UnimportedFound {
            candidates: vec![candidate.clone()],
            from_editor: true,
        }),
    );
    assert_eq!(
        prompt_fx,
        vec![Effect::PromptAutoImport {
            candidates: vec![candidate.clone()],
            from_editor: true,
        }]
    );

    let done_fx = send(
        &mut s,
        now,
        Command::CharEditor(CharEditorCommand::AutoImportCompleted {
            result: AutoImportResult {
                imported: vec![("raw_lumi".into(), "露米".into(), "D:/chars/raw_lumi".into())],
                failed: vec![("broken".into(), "未识别到任何标准部件文件名".into())],
            },
            from_editor: false,
        }),
    );
    assert!(done_fx.contains(&Effect::ScanCharacters));
    assert!(matches!(
        done_fx.last(),
        Some(Effect::ShowImportError {
            from_editor: false,
            ..
        })
    ));
    assert!(s.char_editor().status_failed);

    // 已成功导入的目录再次扫描时会被过滤
    let second_fx = send(
        &mut s,
        now,
        Command::CharEditor(CharEditorCommand::UnimportedFound {
            candidates: vec![candidate],
            from_editor: false,
        }),
    );
    assert!(second_fx.is_empty());
}

#[test]
fn factory_reset_requires_confirmation_and_restores_defaults() {
    use crate::model::pet::Dialog;
    use crate::model::settings::HeadBeatStyle;
    use crate::model::theme::BackgroundMode;

    let mut s = AppState::default();
    let now = WallMs(2_000_000);
    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::SetBackgroundMode(BackgroundMode::Dark)),
    );
    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::SetHeadBeatStyle(HeadBeatStyle::Sway)),
    );
    assert_eq!(s.settings().head_beat_style, HeadBeatStyle::Sway);

    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::RequestFactoryReset),
    );
    assert_eq!(s.dialog(), Dialog::ConfirmFactoryReset);

    // 取消时直接关闭弹窗且不改动设置
    send(&mut s, now, Command::Study(StudyCommand::CancelDialog));
    assert_eq!(s.dialog(), Dialog::None);
    assert_eq!(s.settings().background, BackgroundMode::Dark);
    assert_eq!(s.settings().head_beat_style, HeadBeatStyle::Sway);

    // 确认后恢复全部默认设置
    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::RequestFactoryReset),
    );
    let fx = send(&mut s, now, Command::Study(StudyCommand::ConfirmDialog));
    assert_eq!(s.dialog(), Dialog::None);
    assert_eq!(s.settings().background, BackgroundMode::Light);
    assert_eq!(s.settings().head_beat_style, HeadBeatStyle::Nod);
    assert!(fx.contains(&Effect::ApplyBackgroundImage { path: None }));
    assert!(fx.contains(&Effect::LoadCharacter {
        id: "sakura".into()
    }));
}

#[test]
fn accessories_toggles_and_hide_body_beta_derive_into_pet_scene() {
    use crate::derive::pet_scene;
    use crate::model::settings::AccessorySlot;

    let mut s = AppState::default();
    let now = WallMs(2_000_000);
    assert_eq!(pet_scene(&s).accessories_visible, [true, true, true]);
    assert!(!pet_scene(&s).hide_body);

    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::ToggleAccessory(AccessorySlot::Accessory2)),
    );
    assert_eq!(pet_scene(&s).accessories_visible, [true, false, true]);

    // 有任意配件显示时，总开关先全部隐藏；全隐藏时再一键全部打开
    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::ToggleAllAccessories),
    );
    assert_eq!(pet_scene(&s).accessories_visible, [false, false, false]);
    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::ToggleAllAccessories),
    );
    assert_eq!(pet_scene(&s).accessories_visible, [true, true, true]);

    send(
        &mut s,
        now,
        Command::Settings(SettingsCommand::SetHideBodyBeta(true)),
    );
    assert!(pet_scene(&s).hide_body);
}
