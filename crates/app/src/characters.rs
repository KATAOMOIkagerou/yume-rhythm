//! 角色包的查找、多文件夹扫描与后台加载（文件读取在这里，格式解析与校验在 yume-character）。

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use yume_character::{Pack, PackInfo, PackSource};
use yume_core::model::char_editor::{UnimportedCharacter, normalize_dir_key};
use yume_core::model::pet::CharacterInfo;
use yume_core::persist::is_valid_character_id;

const MANIFEST: &str = "character.json";

/// 从目录读取角色包文件。拒绝绝对路径和 `..`，包里的文件只能在包目录内。
pub struct DirSource(PathBuf);

impl PackSource for DirSource {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        let relative = Path::new(path);
        let safe = relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if !safe {
            return Err(format!("非法路径：{path}"));
        }
        match std::fs::read(self.0.join(relative)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{path}：{e}")),
        }
    }
}

/// 内置及环境变量、`%APPDATA%` 默认角色根目录，按优先级排列。
#[must_use]
pub fn roots(user_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(dir) = std::env::var_os("YUME_CHARACTERS") {
        roots.push(PathBuf::from(dir));
    }
    if let Some(dir) = user_dir {
        roots.push(dir.join("characters"));
    }
    if let Some(dir) = builtin_dir() {
        roots.push(dir);
    }
    roots
}

/// 合并默认根目录与用户在设置中添加的额外角色文件夹（保持去重与顺序）。
#[must_use]
pub fn effective_roots(base_roots: &[PathBuf], extra_dirs: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(base_roots.len() + extra_dirs.len());
    for root in base_roots {
        if !out.contains(root) {
            out.push(root.clone());
        }
    }
    for dir in extra_dirs {
        let trimmed = dir.trim();
        if trimmed.is_empty() {
            continue;
        }
        let pb = PathBuf::from(trimmed);
        if !out.contains(&pb) {
            out.push(pb);
        }
    }
    out
}

/// 程序旁边的 `characters`。开发时可执行文件在 `target/<profile>/` 下，向上找仓库根目录。
fn builtin_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .take(4)
        .map(|dir| dir.join("characters"))
        .find(|dir| dir.is_dir())
}

/// 列出可用角色（兼容根目录下的多个角色子目录，及直接指向单个角色包的额外目录）。
#[must_use]
pub fn scan(base_roots: &[PathBuf], extra_dirs: &[String]) -> Vec<CharacterInfo> {
    let mut found: Vec<CharacterInfo> = Vec::new();
    for root in effective_roots(base_roots, extra_dirs) {
        if root.join(MANIFEST).is_file() {
            inspect_candidate(&root, &mut found);
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            inspect_candidate(&dir, &mut found);
        }
    }
    found
}

fn inspect_candidate(dir: &Path, found: &mut Vec<CharacterInfo>) {
    let Some(id) = dir.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if !is_valid_character_id(id) || found.iter().any(|c| c.id == id) {
        return;
    }
    let Ok(bytes) = std::fs::read(dir.join(MANIFEST)) else {
        return;
    };
    match PackInfo::parse(&bytes) {
        Ok(info) if info.id == id => found.push(CharacterInfo {
            id: info.id,
            name: info.name,
            dir: dir.to_string_lossy().into_owned(),
        }),
        Ok(info) => log::warn!("角色目录 {id} 里的 id 是 {}，已跳过", info.id),
        Err(e) => log::warn!("角色 {id} 的清单有误：{e}"),
    }
}

/// 自定义表情根目录：`%APPDATA%\韵梦桌伴\custom_expressions`。
#[must_use]
pub fn custom_root(user_dir: Option<&Path>) -> Option<PathBuf> {
    user_dir.map(|d| d.join("custom_expressions"))
}

/// 查找指定角色的磁盘目录（同样兼容父目录或直接指向角色包自身）。
#[must_use]
pub fn resolve_dir(base_roots: &[PathBuf], extra_dirs: &[String], id: &str) -> Option<PathBuf> {
    if !is_valid_character_id(id) {
        return None;
    }
    for root in effective_roots(base_roots, extra_dirs) {
        if root.file_name().and_then(|n| n.to_str()) == Some(id) && root.join(MANIFEST).is_file() {
            return Some(root);
        }
        let sub = root.join(id);
        if sub.join(MANIFEST).is_file() {
            return Some(sub);
        }
    }
    None
}

/// 加载角色包并同时返回实际解析到的素材文件夹路径。
///
/// # Errors
/// 找不到或主包格式有误时返回中文描述。
pub fn load(
    base_roots: &[PathBuf],
    extra_dirs: &[String],
    custom_root: Option<&Path>,
    id: &str,
) -> Result<(Pack, PathBuf), String> {
    if !is_valid_character_id(id) {
        return Err(format!("角色 id 不合法：{id}"));
    }
    let dir =
        resolve_dir(base_roots, extra_dirs, id).ok_or_else(|| format!("找不到角色「{id}」"))?;
    let custom_dir = custom_root.map(|root| DirSource(root.join(id)));
    let custom_ref = custom_dir.as_ref().map(|d| d as &dyn PackSource);
    let pack = Pack::load(&DirSource(dir.clone()), id, custom_ref).map_err(|e| e.to_string())?;
    Ok((pack, dir))
}

/// 扫描所有 `characters` 根目录下的未导入散装角色目录（包含含散装 PNG 的目录或清单有误的角色目录）。
#[must_use]
pub fn scan_unimported(
    base_roots: &[PathBuf],
    extra_dirs: &[String],
    installed: &[CharacterInfo],
    ignored_sources: &[String],
) -> Vec<UnimportedCharacter> {
    let installed_dirs: HashSet<String> = installed
        .iter()
        .map(|c| normalize_dir_key(&c.dir))
        .filter(|k| !k.is_empty())
        .collect();
    let ignored: HashSet<String> = ignored_sources
        .iter()
        .map(|s| normalize_dir_key(s))
        .filter(|k| !k.is_empty())
        .collect();
    let mut seen = HashSet::new();
    let mut found = Vec::new();

    for root in effective_roots(base_roots, extra_dirs) {
        if root.join(MANIFEST).is_file() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            if !dir.is_dir() {
                continue;
            }
            let dir_str = dir.to_string_lossy().into_owned();
            let key = normalize_dir_key(&dir_str);
            if key.is_empty()
                || installed_dirs.contains(&key)
                || ignored.contains(&key)
                || !seen.insert(key)
            {
                continue;
            }
            let png_count = count_png_files(&dir);
            let has_manifest = dir.join(MANIFEST).is_file();
            if png_count > 0 || has_manifest {
                let name = dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("新角色")
                    .to_owned();
                found.push(UnimportedCharacter {
                    dir: dir_str,
                    name,
                    png_count,
                });
            }
        }
    }
    found
}

fn count_png_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let p = e.path();
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_characters() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../characters")
    }

    #[test]
    fn finds_and_loads_builtin_and_resolves_dir() {
        let roots = vec![repo_characters()];
        let list = scan(&roots, &[]);
        assert!(list.iter().any(|c| c.id == "sakura"), "{list:?}");
        assert!(resolve_dir(&roots, &[], "sakura").is_some());
        assert!(load(&roots, &[], None, "sakura").is_ok());
        assert!(load(&roots, &[], None, "../sakura").is_err());
        assert!(load(&roots, &[], None, "nobody").is_err());
    }

    #[test]
    fn dir_source_rejects_escape() {
        let source = DirSource(repo_characters().join("sakura"));
        assert!(source.read("../sakura/character.json").is_err());
        assert!(source.read("/etc/passwd").is_err());
        assert!(matches!(source.read("character.json"), Ok(Some(_))));
        assert!(matches!(source.read("missing.png"), Ok(None)));
    }

    #[test]
    fn scan_unimported_finds_raw_dirs_and_skips_installed_or_ignored() {
        let base =
            std::env::temp_dir().join(format!("yume_scan_unimported_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let raw_dir = base.join("Miku");
        let empty_dir = base.join("Empty");
        assert!(std::fs::create_dir_all(&raw_dir).is_ok());
        assert!(std::fs::create_dir_all(&empty_dir).is_ok());
        assert!(std::fs::write(raw_dir.join("body_base.png"), b"png").is_ok());

        let roots = vec![base.clone(), repo_characters()];
        let installed = scan(&roots, &[]);
        let found = scan_unimported(&roots, &[], &installed, &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Miku");
        assert_eq!(found[0].png_count, 1);

        let ignored = vec![raw_dir.to_string_lossy().into_owned()];
        assert!(scan_unimported(&roots, &[], &installed, &ignored).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
}
