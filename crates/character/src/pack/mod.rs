//! 角色包：读取、校验、解码与自动尺寸适配（docs/角色包格式.md）。

pub mod builder;
pub mod expressions;
pub mod manifest;
mod source;
#[cfg(test)]
mod tests;
pub mod validate;

pub use source::{MemorySource, PackSource};

use crate::sprite::{Sprite, decode_png, resize_decoded};
use expressions::{ExpressionDef, ExpressionsFile};
use manifest::Manifest;
use serde::Deserialize;
use std::collections::HashMap;
use yume_core::model::expression::ExpressionMeta;

pub const MANIFEST_FILE: &str = "character.json";
pub const EXPRESSIONS_FILE: &str = "expressions.json";

/// 加载失败的原因，`Display` 是给用户看的中文。
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("缺少文件 {0}")]
    Missing(String),
    #[error("读取 {file} 失败：{detail}")]
    Io { file: String, detail: String },
    #[error("{file} 格式错误：{detail}")]
    Syntax { file: String, detail: String },
    #[error("{0}")]
    Invalid(String),
    #[error("图片 {file}：{detail}")]
    Image { file: String, detail: String },
}

/// 已加载并校验通过的角色包。
#[derive(Clone, Debug)]
pub struct Pack {
    pub manifest: Manifest,
    pub expressions: Vec<ExpressionDef>,
    /// 按文件名索引的图片。画布图层已裁边；音符图片保持原尺寸（坐标为 0）。
    pub images: HashMap<String, Sprite>,
    /// 缺失但被清单引用的部件文件名（允许缺件继续显示）。
    pub missing_parts: Vec<String>,
    /// 自定义表情目录读取或校验失败时的中文提示（主包仍正常加载）。
    pub custom_warning: Option<String>,
}

const CUSTOM_PREFIX: &str = "custom/";

struct LayeredSource<'a> {
    main: &'a dyn PackSource,
    custom: &'a dyn PackSource,
}

impl PackSource for LayeredSource<'_> {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        if let Some(rel) = path.strip_prefix(CUSTOM_PREFIX) {
            self.custom.read(rel)
        } else {
            self.main.read(path)
        }
    }
}

/// 只读 id 和名字，用于列出可选角色。
#[derive(Clone, Debug, Deserialize)]
pub struct PackInfo {
    pub id: String,
    pub name: String,
}

impl PackInfo {
    /// # Errors
    /// character.json 不是合法 JSON 或缺少 id、name。
    pub fn parse(bytes: &[u8]) -> Result<Self, PackError> {
        serde_json::from_slice(bytes).map_err(|e| syntax(MANIFEST_FILE, &e))
    }
}

impl Pack {
    /// 读取并校验角色包，同时尝试合并用户自定义表情。`expected_id` 是目录名。
    ///
    /// 允许缺失非关键部件与不同尺寸图片（加载时自动等比缩放到画布尺寸）；
    /// 自定义表情加载失败只会记录 `custom_warning` 并舍弃自定义项，不影响主角色包返回 `Ok`。
    ///
    /// # Errors
    /// 主包格式非法、完全没有任何可用图片或存在损坏图片时返回 `PackError`。
    pub fn load(
        source: &dyn PackSource,
        expected_id: &str,
        custom: Option<&dyn PackSource>,
    ) -> Result<Self, PackError> {
        let mut manifest: Manifest = read_json(source, MANIFEST_FILE)?;
        validate::check_manifest(&manifest, expected_id).map_err(PackError::Invalid)?;
        let mut file: ExpressionsFile = read_json(source, EXPRESSIONS_FILE)?;
        validate::check_expressions(&file.expressions).map_err(PackError::Invalid)?;

        let canvas_files = canvas_files(&manifest, &file.expressions);
        let free_files: Vec<String> = manifest
            .effects
            .notes
            .iter()
            .flat_map(|n| n.images.iter())
            .cloned()
            .collect();
        let base_image_count = canvas_files.len() + free_files.len();
        if base_image_count > validate::MAX_IMAGES {
            return Err(PackError::Invalid(format!(
                "图片数量超过 {}",
                validate::MAX_IMAGES
            )));
        }

        let mut images = HashMap::new();
        let mut total_image_pixels = 0;
        let mut missing_parts = Vec::new();
        for name in canvas_files {
            match try_load_canvas_sprite(source, name, &manifest, &mut total_image_pixels)? {
                Some(sprite) => {
                    images.insert(name.to_string(), sprite);
                }
                None => missing_parts.push(name.to_string()),
            }
        }
        for name in &free_files {
            match try_read_image(source, name)? {
                Some(decoded) => {
                    validate::add_image_pixels(
                        &mut total_image_pixels,
                        u64::from(decoded.width) * u64::from(decoded.height),
                    )
                    .map_err(PackError::Invalid)?;
                    let size = tiny_skia::IntSize::from_wh(decoded.width, decoded.height);
                    let premul = decoded.into_sprite();
                    let mut full = size.and_then(|s| tiny_skia::Pixmap::new(s.width(), s.height()));
                    if let Some(full) = full.as_mut() {
                        let paint = tiny_skia::PixmapPaint::default();
                        let t = tiny_skia::Transform::identity();
                        full.draw_pixmap(
                            premul.x,
                            premul.y,
                            premul.pixmap.as_ref(),
                            &paint,
                            t,
                            None,
                        );
                    }
                    let pixmap = full.unwrap_or_else(crate::sprite::blank);
                    images.insert(name.clone(), Sprite { pixmap, x: 0, y: 0 });
                }
                None => missing_parts.push(name.clone()),
            }
        }
        if let Some(notes) = &mut manifest.effects.notes {
            notes.images.retain(|name| images.contains_key(name));
            if notes.images.is_empty() {
                manifest.effects.notes = None;
            }
        }
        if images.is_empty() {
            return Err(PackError::Invalid("角色包里没有找到可用的图片素材".into()));
        }

        let mut custom_warning = None;
        if let Some(custom_source) = custom {
            let layered = LayeredSource {
                main: source,
                custom: custom_source,
            };
            match load_custom(
                &layered,
                custom_source,
                &manifest,
                &file.expressions,
                base_image_count,
                &mut total_image_pixels,
            ) {
                Ok((extra_exprs, extra_images)) => {
                    file.expressions.extend(extra_exprs);
                    images.extend(extra_images);
                }
                Err(msg) => custom_warning = Some(msg),
            }
        }

        Ok(Self {
            manifest,
            expressions: file.expressions,
            images,
            missing_parts,
            custom_warning,
        })
    }

    #[must_use]
    pub fn expression_meta(&self) -> Vec<ExpressionMeta> {
        self.expressions.iter().map(ExpressionDef::meta).collect()
    }

    #[must_use]
    pub fn expression(&self, id: &str) -> Option<&ExpressionDef> {
        self.expressions.iter().find(|e| e.id == id)
    }
}

/// 需要与画布同尺寸的图片：图层、眨眼、表情资源。去重并保持顺序。
fn canvas_files<'a>(m: &'a Manifest, list: &'a [ExpressionDef]) -> Vec<&'a str> {
    let layers = m.layers.iter().filter_map(|l| l.image.as_deref());
    let blink = m.blink.iter().map(|b| b.image.as_str());
    let faces = list.iter().flat_map(|e| e.resources.files());
    let mut out: Vec<&str> = Vec::new();
    for name in layers.chain(blink).chain(faces) {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

fn try_read_bytes(source: &dyn PackSource, name: &str) -> Result<Option<Vec<u8>>, PackError> {
    validate::check_path(name).map_err(PackError::Invalid)?;
    match source.read(name) {
        Ok(opt) => Ok(opt),
        Err(detail) => Err(PackError::Io {
            file: name.into(),
            detail,
        }),
    }
}

fn read_bytes(source: &dyn PackSource, name: &str) -> Result<Vec<u8>, PackError> {
    try_read_bytes(source, name)?.ok_or_else(|| PackError::Missing(name.into()))
}

fn read_json<T: for<'de> Deserialize<'de>>(
    source: &dyn PackSource,
    name: &str,
) -> Result<T, PackError> {
    let bytes = read_bytes(source, name)?;
    serde_json::from_slice(&bytes).map_err(|e| syntax(name, &e))
}

fn try_read_image(
    source: &dyn PackSource,
    name: &str,
) -> Result<Option<crate::sprite::Decoded>, PackError> {
    let Some(bytes) = try_read_bytes(source, name)? else {
        return Ok(None);
    };
    decode_png(&bytes)
        .map(Some)
        .map_err(|detail| PackError::Image {
            file: name.into(),
            detail,
        })
}

fn syntax(file: &str, e: &serde_json::Error) -> PackError {
    PackError::Syntax {
        file: file.into(),
        detail: e.to_string(),
    }
}

fn try_load_canvas_sprite(
    source: &dyn PackSource,
    name: &str,
    manifest: &Manifest,
    total_image_pixels: &mut u64,
) -> Result<Option<Sprite>, PackError> {
    let Some(bytes) = try_read_bytes(source, name)? else {
        return Ok(None);
    };
    let (cw, ch) = (manifest.canvas.width, manifest.canvas.height);
    validate::add_image_pixels(total_image_pixels, u64::from(cw) * u64::from(ch))
        .map_err(PackError::Invalid)?;
    let decoded = decode_png(&bytes).map_err(|detail| PackError::Image {
        file: name.into(),
        detail,
    })?;
    let fitted = if (decoded.width, decoded.height) == (cw, ch) {
        decoded
    } else {
        resize_decoded(&decoded, cw, ch)
    };
    Ok(Some(fitted.into_sprite()))
}

fn load_custom(
    layered: &LayeredSource<'_>,
    custom_source: &dyn PackSource,
    manifest: &Manifest,
    builtin: &[ExpressionDef],
    base_image_count: usize,
    total_image_pixels: &mut u64,
) -> Result<(Vec<ExpressionDef>, HashMap<String, Sprite>), String> {
    let bytes = match custom_source.read(EXPRESSIONS_FILE) {
        Ok(Some(b)) => b,
        Ok(None) => return Ok((Vec::new(), HashMap::new())),
        Err(detail) => return Err(format!("读取自定义表情配置失败：{detail}")),
    };
    let mut file: ExpressionsFile =
        serde_json::from_slice(&bytes).map_err(|e| format!("自定义表情配置格式错误：{e}"))?;
    validate::check_custom_expressions(&file.expressions, builtin)?;

    let mut unique_files: Vec<String> = Vec::new();
    for def in &mut file.expressions {
        def.custom = true;
        def.resources.prefix_dir(CUSTOM_PREFIX);
        for file_name in def.resources.files() {
            if !unique_files.iter().any(|u| u == file_name) {
                unique_files.push(file_name.to_owned());
            }
        }
    }
    if base_image_count + unique_files.len() > validate::MAX_IMAGES {
        return Err(format!(
            "自定义表情导致图片总数超过 {}",
            validate::MAX_IMAGES
        ));
    }

    let mut extra_images = HashMap::new();
    for prefixed in unique_files {
        let Some(sprite) = try_load_canvas_sprite(layered, &prefixed, manifest, total_image_pixels)
            .map_err(|e| e.to_string())?
        else {
            return Err(format!("缺少自定义表情素材 {prefixed}"));
        };
        extra_images.insert(prefixed, sprite);
    }
    Ok((file.expressions, extra_images))
}
