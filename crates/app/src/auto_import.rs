//! 启动与角色编辑器自动扫描未导入角色的批量识别与安装。

use crate::char_import::{commit_import, scan_import_folder};
use std::path::Path;
use yume_character::pack::{MANIFEST_FILE, PackInfo};
use yume_core::model::char_editor::{AutoImportResult, UnimportedCharacter, validate_char_import};

/// 对扫描发现的未导入角色目录逐个执行自动识别与安装，单条失败不影响其余角色和主程序启动。
#[must_use]
pub fn auto_import_candidates(
    user_dir: Option<&Path>,
    candidates: &[UnimportedCharacter],
    existing_ids: &[String],
) -> AutoImportResult {
    let mut result = AutoImportResult::default();
    let mut taken_ids = existing_ids.to_vec();
    for item in candidates {
        let folder = Path::new(&item.dir);
        let manifest_path = folder.join(MANIFEST_FILE);
        if manifest_path.is_file()
            && let Ok(bytes) = std::fs::read(&manifest_path)
            && let Err(e) = PackInfo::parse(&bytes)
        {
            result
                .failed
                .push((item.name.clone(), format!("清单 {MANIFEST_FILE} 有误：{e}")));
            continue;
        }
        let refs: Vec<&str> = taken_ids.iter().map(String::as_str).collect();
        let (draft, cached) = match scan_import_folder(folder, &refs) {
            Ok(v) => v,
            Err(err) => {
                result.failed.push((item.name.clone(), err));
                continue;
            }
        };
        if !draft.parts.iter().any(|p| p.source_path.is_some()) {
            result.failed.push((
                item.name.clone(),
                format!(
                    "文件夹内有 {} 张 PNG，但均未匹配标准部件名称（可在角色编辑器中手动导入映射）",
                    item.png_count
                ),
            ));
            continue;
        }
        if let Err(err) = validate_char_import(&draft, &refs) {
            result.failed.push((item.name.clone(), err));
            continue;
        }
        let parts: Vec<(String, String)> = draft
            .parts
            .iter()
            .filter_map(|p| {
                p.source_path
                    .as_ref()
                    .map(|path| (p.slot_id.clone(), path.clone()))
            })
            .collect();
        let accessory_targets: std::collections::HashMap<_, _> = draft
            .parts
            .iter()
            .filter_map(|p| p.accessory_target.map(|t| (p.slot_id.clone(), t)))
            .collect();
        let id = draft.id.trim().to_owned();
        let name = draft.name.trim().to_owned();
        match commit_import(user_dir, &id, &name, &parts, &accessory_targets, &cached) {
            Ok(()) => {
                taken_ids.push(id.clone());
                result.imported.push((id, name, item.dir.clone()));
            }
            Err(err) => result.failed.push((item.name.clone(), err)),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_png() -> Vec<u8> {
        yume_character::Frame::default()
            .to_png()
            .unwrap_or_default()
    }

    #[test]
    fn auto_import_handles_mixed_success_and_failure_cleanly() {
        let base = std::env::temp_dir().join(format!("yume_auto_import_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let ok_dir = base.join("good_char");
        let bad_dir = base.join("bad_char");
        let user_dir = base.join("user");
        assert!(std::fs::create_dir_all(&ok_dir).is_ok());
        assert!(std::fs::create_dir_all(&bad_dir).is_ok());
        assert!(std::fs::write(ok_dir.join("body_base.png"), minimal_png()).is_ok());
        assert!(std::fs::write(bad_dir.join("random_layer.png"), minimal_png()).is_ok());

        let candidates = vec![
            UnimportedCharacter {
                dir: ok_dir.to_string_lossy().into_owned(),
                name: "good_char".into(),
                png_count: 1,
            },
            UnimportedCharacter {
                dir: bad_dir.to_string_lossy().into_owned(),
                name: "bad_char".into(),
                png_count: 1,
            },
        ];
        let res = auto_import_candidates(Some(&user_dir), &candidates, &["sakura".into()]);
        assert_eq!(res.imported.len(), 1);
        assert_eq!(res.imported[0].0, "good_char");
        assert_eq!(res.failed.len(), 1);
        assert_eq!(res.failed[0].0, "bad_char");
        assert!(
            user_dir
                .join("characters/good_char/character.json")
                .is_file()
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
