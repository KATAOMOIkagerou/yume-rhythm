//! 角色编辑器与新角色文件夹导入模型（功能清单第 12 节）。

use crate::persist::is_valid_character_id;

pub const CHAR_NAME_MAX_CHARS: usize = 24;

/// 角色导入预览的活动与音频状态。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CharPreviewMode {
    #[default]
    Chill,
    Study,
    Music,
}

/// 单个部件槽位的匹配结果（允许缺失）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartMappingRow {
    pub slot_id: String,
    pub label: String,
    pub category: String,
    pub source_path: Option<String>,
    pub filename: String,
    pub original_size: Option<(u32, u32)>,
    pub auto_resized: bool,
}

/// 正在编辑导入的新角色草稿。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharImportDraft {
    pub source_dir: String,
    pub id: String,
    pub name: String,
    pub parts: Vec<PartMappingRow>,
    pub unmatched_files: Vec<String>,
    pub preview_mode: CharPreviewMode,
    pub preview_expression: String,
    pub preview_timer: bool,
    pub available_expressions: Vec<(String, String)>,
    pub error: Option<String>,
    pub saving: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharEditorState {
    pub open: bool,
    pub draft: Option<CharImportDraft>,
    pub status: Option<String>,
    pub status_failed: bool,
}

/// 扫描 `characters` 目录发现的待导入散装角色目录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnimportedCharacter {
    pub dir: String,
    pub name: String,
    pub png_count: usize,
}

/// 自动批量导入完成后回传主状态的汇总结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoImportResult {
    /// 成功导入项：`(id, name, source_dir)`。
    pub imported: Vec<(String, String, String)>,
    /// 导入失败项：`(folder_name, reason)`。
    pub failed: Vec<(String, String)>,
}

/// 规范化目录键，用于跨平台去重与比对已导入源目录（兼容 Windows `\\?\` 规范化前缀）。
#[must_use]
pub fn normalize_dir_key(path: &str) -> String {
    let slash = path.trim().replace('\\', "/");
    let stripped = slash.strip_prefix("//?/").unwrap_or(&slash);
    stripped.trim_end_matches('/').to_lowercase()
}

/// 校验新角色导入草稿（允许缺少部件，但至少需要一张可用部件 PNG）。
///
/// # Errors
/// 返回可读中文错误原因。
pub fn validate_char_import(draft: &CharImportDraft, existing_ids: &[&str]) -> Result<(), String> {
    let name = draft.name.trim();
    if name.is_empty() {
        return Err("请填写角色显示名称".into());
    }
    if name.chars().count() > CHAR_NAME_MAX_CHARS {
        return Err(format!("角色名称最多 {CHAR_NAME_MAX_CHARS} 个字"));
    }
    let id = draft.id.trim();
    if !is_valid_character_id(id) {
        return Err("角色目录名（ID）只能包含小写字母、数字、- 和 _，且不能为空".into());
    }
    if existing_ids.contains(&id) {
        return Err(format!("已存在 id 为「{id}」的角色，请更换目录名"));
    }
    if !draft.parts.iter().any(|p| p.source_path.is_some()) {
        return Err("至少需要匹配或导入 1 张部件图片".into());
    }
    Ok(())
}

/// 由文件夹名称推导不冲突且合法的字符包 `id`。
#[must_use]
pub fn slugify_character_id(folder_name: &str, existing_ids: &[&str]) -> String {
    let mut base = String::new();
    let mut prev_dash = false;
    for ch in folder_name.trim().chars() {
        let low = ch.to_ascii_lowercase();
        if low.is_ascii_lowercase() || low.is_ascii_digit() || low == '_' {
            base.push(low);
            prev_dash = false;
        } else if !base.is_empty() && !prev_dash && (low == '-' || low.is_whitespace()) {
            base.push('-');
            prev_dash = true;
        }
    }
    let trimmed = base.trim_matches(['-', '_']).to_owned();
    let stem = if is_valid_character_id(&trimmed) {
        trimmed
    } else {
        "custom-character".to_owned()
    };
    if !existing_ids.contains(&stem.as_str()) {
        return stem;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{stem}-{n}");
        if !existing_ids.contains(&candidate.as_str()) {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, path: Option<&str>) -> PartMappingRow {
        PartMappingRow {
            slot_id: id.into(),
            label: id.into(),
            category: "基础".into(),
            source_path: path.map(str::to_owned),
            filename: path.unwrap_or_default().into(),
            original_size: path.map(|_| (800, 800)),
            auto_resized: false,
        }
    }

    #[test]
    fn slugify_handles_unicode_and_collisions() {
        assert_eq!(slugify_character_id("My Char 01", &[]), "my-char-01");
        assert_eq!(slugify_character_id("初音未来", &[]), "custom-character");
        assert_eq!(
            slugify_character_id("sakura", &["sakura", "sakura-2"]),
            "sakura-3"
        );
    }

    #[test]
    fn validate_allows_missing_parts_but_requires_at_least_one() {
        let empty = CharImportDraft {
            source_dir: "D:/char".into(),
            id: "new_char".into(),
            name: "测试角色".into(),
            parts: vec![row("body_base", None), row("head_base", None)],
            unmatched_files: Vec::new(),
            preview_mode: CharPreviewMode::Chill,
            preview_expression: "neutral".into(),
            preview_timer: false,
            available_expressions: Vec::new(),
            error: None,
            saving: false,
        };
        assert!(validate_char_import(&empty, &["sakura"]).is_err());

        let partial = CharImportDraft {
            parts: vec![
                row("body_base", Some("D:/char/body.png")),
                row("head_base", None),
            ],
            ..empty
        };
        assert!(validate_char_import(&partial, &["sakura"]).is_ok());
        assert!(validate_char_import(&partial, &["new_char"]).is_err());
    }

    #[test]
    fn normalize_dir_key_handles_slashes_and_win_verbatim_prefix() {
        assert_eq!(
            normalize_dir_key(r" \\?\D:\Chars\Sakura\ "),
            normalize_dir_key("d:/chars/sakura")
        );
    }
}
