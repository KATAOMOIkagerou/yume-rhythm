//! 角色包校验（docs/角色包格式.md 第 5 节）。错误信息是给用户看的中文。

use super::expressions::{DURATION_MAX_MS, DURATION_MIN_MS, ExpressionDef, KindDef};
use super::manifest::{FORMAT, Manifest, NotesDef};
use yume_core::model::expression::NEUTRAL;
use yume_core::persist::is_valid_character_id;

pub const MAX_IMAGES: usize = 200;
/// Upper bound for the pixel area held by all decoded pack images.
pub const MAX_TOTAL_IMAGE_PIXELS: u64 = 64 * 1024 * 1024;
pub const MAX_NOTES: usize = 64;
pub const MAX_NOTES_DURATION_MS: f32 = 60_000.0;
const MAX_NOTE_DISTANCE: f32 = 4096.0;

/// 包内相对路径：不能以 `/` 开头，不能含 `..`、`\`、`:`，只允许常见文件名字符。
///
/// # Errors
/// 返回中文描述。
pub fn check_path(path: &str) -> Result<(), String> {
    let ok_chars = path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c));
    let bad = path.is_empty()
        || path.starts_with('/')
        || !ok_chars
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");
    if bad {
        return Err(format!(
            "文件名「{path}」不合法：只能是包内的相对路径，且只含字母、数字、_-./"
        ));
    }
    Ok(())
}

/// 校验 character.json 中与图片无关的规则。
///
/// # Errors
/// 返回第一条不满足的规则。
pub fn check_manifest(m: &Manifest, expected_id: &str) -> Result<(), String> {
    if m.format != FORMAT {
        return Err(format!(
            "character.json 的 format 应为 {FORMAT}，实际为 {}",
            m.format
        ));
    }
    if !is_valid_character_id(&m.id) || m.id != expected_id {
        return Err(format!(
            "角色 id「{}」必须与目录名「{expected_id}」一致",
            m.id
        ));
    }
    let (cw, ch) = (m.canvas.width, m.canvas.height);
    if cw == 0 || ch == 0 || cw > crate::sprite::MAX_SIDE || ch > crate::sprite::MAX_SIDE {
        return Err(format!("画布尺寸 {cw}×{ch} 超出范围"));
    }
    let v = &m.viewport;
    #[allow(clippy::cast_precision_loss, reason = "画布不超过 4096")]
    let inside = v.x >= 0.0
        && v.y >= 0.0
        && v.width > 0.0
        && v.height > 0.0
        && v.x + v.width <= cw as f32
        && v.y + v.height <= ch as f32;
    if !inside {
        return Err("viewport 必须在画布范围内".into());
    }
    if !(m.display_scale > 0.0 && m.display_scale <= 4.0) {
        return Err("display_scale 必须在 0–4 之间".into());
    }
    if m.layers.is_empty() {
        return Err("layers 不能为空".into());
    }
    if !(0.0..=45.0).contains(&m.motion.wing_swing_deg) {
        return Err("wing_swing_deg 必须在 0–45 度之间".into());
    }
    for (i, layer) in m.layers.iter().enumerate() {
        if layer.image.is_some() == layer.slot.is_some() {
            return Err(format!(
                "第 {} 个图层必须且只能写 image 或 slot 之一",
                i + 1
            ));
        }
    }
    if let Some(notes) = &m.effects.notes {
        validate_notes(notes, cw, ch)?;
    }
    if let Some(ring) = &m.effects.beat_ring
        && (crate::sprite::parse_hex(&ring.color).is_none() || ring.duration_ms <= 0.0)
    {
        return Err("beat_ring 的 color 必须是 #rrggbb，duration_ms 必须大于 0".into());
    }
    Ok(())
}

fn validate_notes(notes: &NotesDef, canvas_width: u32, canvas_height: u32) -> Result<(), String> {
    let area = &notes.area;
    let numbers = [
        area.x,
        area.y,
        area.width,
        area.height,
        notes.size,
        notes.rise,
        notes.drift,
        notes.hue[0],
        notes.hue[1],
        notes.chance,
        notes.duration_ms,
    ];
    if numbers.iter().any(|value| !value.is_finite()) {
        return Err("notes 的数值必须是有限数".into());
    }
    #[allow(clippy::cast_precision_loss, reason = "画布尺寸最多 4096")]
    let area_inside_canvas = area.x >= 0.0
        && area.y >= 0.0
        && area.width > 0.0
        && area.height > 0.0
        && area.x + area.width <= canvas_width as f32
        && area.y + area.height <= canvas_height as f32;
    if notes.images.is_empty()
        || !area_inside_canvas
        || !(0.0 < notes.size && notes.size <= MAX_NOTE_DISTANCE)
        || !(0.0..=MAX_NOTE_DISTANCE).contains(&notes.rise)
        || !(0.0..=MAX_NOTE_DISTANCE).contains(&notes.drift)
        || !(0.0..=360.0).contains(&notes.hue[0])
        || !(0.0..=360.0).contains(&notes.hue[1])
        || !(0.0..=1.0).contains(&notes.chance)
        || !(1..=MAX_NOTES).contains(&notes.max)
        || !(notes.duration_ms > 0.0 && notes.duration_ms <= MAX_NOTES_DURATION_MS)
    {
        return Err(format!(
            "notes 参数超出范围：出生区域须在画布内，size 为 (0, {}]，rise/drift 为 0–{}，hue 为 0–360，chance 为 0–1，max 为 1–{}，duration_ms 为 (0, {}]",
            crate::sprite::MAX_SIDE,
            crate::sprite::MAX_SIDE,
            MAX_NOTES,
            MAX_NOTES_DURATION_MS
        ));
    }
    Ok(())
}

pub(crate) fn add_image_pixels(total: &mut u64, pixels: u64) -> Result<(), String> {
    let Some(next) = total.checked_add(pixels) else {
        return Err("角色包图片总像素数溢出".into());
    };
    if next > MAX_TOTAL_IMAGE_PIXELS {
        return Err(format!(
            "角色包图片总像素数超过 {}（约 {} MiB RGBA8）",
            MAX_TOTAL_IMAGE_PIXELS,
            MAX_TOTAL_IMAGE_PIXELS * 4 / (1024 * 1024)
        ));
    }
    *total = next;
    Ok(())
}

/// 校验表情列表。
///
/// # Errors
/// 返回第一条不满足的规则。
pub fn check_expressions(list: &[ExpressionDef]) -> Result<(), String> {
    for (i, e) in list.iter().enumerate() {
        if e.id.is_empty() {
            return Err(format!("第 {} 个表情缺少 id", i + 1));
        }
        if list[..i].iter().any(|other| other.id == e.id) {
            return Err(format!("表情 id「{}」重复", e.id));
        }
        if !(DURATION_MIN_MS..=DURATION_MAX_MS).contains(&e.duration_ms) {
            return Err(format!(
                "表情「{}」的 durationMs 必须在 {DURATION_MIN_MS}–{DURATION_MAX_MS} 之间",
                e.id
            ));
        }
    }
    let neutral = list
        .iter()
        .find(|e| e.id == NEUTRAL)
        .ok_or("表情列表必须包含 id 为 neutral 的自然表情")?;
    if neutral.kind != KindDef::Base {
        return Err("neutral 必须是基础表情".into());
    }
    Ok(())
}

/// 校验用户自定义表情列表（与主包表情不重复，且各自满足资源完整度要求）。
///
/// # Errors
/// 返回第一条不满足的规则。
pub fn check_custom_expressions(
    custom: &[ExpressionDef],
    builtin: &[ExpressionDef],
) -> Result<(), String> {
    for (i, e) in custom.iter().enumerate() {
        if e.id.is_empty() {
            return Err(format!("第 {} 个自定义表情缺少 id", i + 1));
        }
        if builtin.iter().any(|b| b.id == e.id) {
            return Err(format!("自定义表情 id「{}」与内置表情重复", e.id));
        }
        if custom[..i].iter().any(|other| other.id == e.id) {
            return Err(format!("自定义表情 id「{}」重复", e.id));
        }
        if !(DURATION_MIN_MS..=DURATION_MAX_MS).contains(&e.duration_ms) {
            return Err(format!(
                "自定义表情「{}」的 durationMs 必须在 {DURATION_MIN_MS}–{DURATION_MAX_MS} 之间",
                e.id
            ));
        }
        let r = &e.resources;
        match e.kind {
            KindDef::Base => {
                if r.eyes.is_none() || r.mouth.is_none() {
                    return Err(format!("自定义一级表情「{}」缺少眼睛或嘴巴素材", e.name));
                }
            }
            KindDef::Accessory => {
                if r.eyes.is_none() && r.mouth.is_none() && r.overlay.is_none() {
                    return Err(format!("自定义二级表情「{}」至少需要一张素材", e.name));
                }
            }
        }
        for file in r.files() {
            check_path(file)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes() -> NotesDef {
        NotesDef {
            images: vec!["note.png".into()],
            area: super::super::manifest::Rect {
                x: 100.0,
                y: 100.0,
                width: 100.0,
                height: 100.0,
            },
            size: 36.0,
            rise: 110.0,
            drift: 50.0,
            hue: [190.0, 320.0],
            chance: 0.85,
            max: 12,
            duration_ms: 1500.0,
        }
    }

    #[test]
    fn rejects_escaping_paths() {
        for bad in [
            "../x.png", "/x.png", "a\\b.png", "C:x.png", "a//b.png", "", "./a.png", "中.png",
        ] {
            assert!(check_path(bad).is_err(), "{bad}");
        }
        assert!(check_path("fx/note_1.png").is_ok());
    }

    #[test]
    fn rejects_unbounded_note_counts_and_durations() {
        let mut definition = notes();
        definition.max = MAX_NOTES + 1;
        assert!(validate_notes(&definition, 800, 800).is_err());

        let mut definition = notes();
        definition.duration_ms = MAX_NOTES_DURATION_MS + 1.0;
        assert!(validate_notes(&definition, 800, 800).is_err());
    }

    #[test]
    fn rejects_invalid_note_numbers_and_areas() {
        let mut definition = notes();
        definition.chance = f32::INFINITY;
        assert!(validate_notes(&definition, 800, 800).is_err());

        let mut definition = notes();
        definition.area.x = 750.0;
        assert!(validate_notes(&definition, 800, 800).is_err());
    }

    #[test]
    fn enforces_cumulative_image_pixel_budget() {
        let mut total = 0;
        assert!(add_image_pixels(&mut total, MAX_TOTAL_IMAGE_PIXELS).is_ok());
        assert!(add_image_pixels(&mut total, 1).is_err());
        assert_eq!(total, MAX_TOTAL_IMAGE_PIXELS);
    }
}
