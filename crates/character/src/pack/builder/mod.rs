//! 从散装 PNG 部件目录自动识别命名、生成角色包配置并拼装可渲染预览包。

mod slots;
#[cfg(test)]
mod tests;

pub use slots::{PartSlotDef, match_part_slot, part_slots};

use super::expressions::{ExpressionDef, ExpressionsFile, KindDef, Resources};
use super::manifest::{
    BlinkDef, Condition, Effects, FORMAT, LayerDef, LayerEffect, Manifest, Motion, NotesDef, Rect,
    RigDef, RigName, Rigs, RingDef, Size, Slot,
};
use super::{EXPRESSIONS_FILE, MANIFEST_FILE, MemorySource, Pack, PackError};
use std::collections::{HashMap, HashSet};
use yume_core::model::char_editor::AccessoryPartTarget;
use yume_core::model::events::{ActivityMode, RandomEvent};

pub const STANDARD_CANVAS: u32 = 800;

/// 根据已有部件集合及可选自定义配件部位，生成规范 `character.json` 与 `expressions.json`。
#[must_use]
pub fn build_manifest_and_expressions(
    id: &str,
    name: &str,
    present_slots: &HashSet<&str>,
    accessory_targets: &HashMap<String, AccessoryPartTarget>,
) -> (Manifest, ExpressionsFile) {
    let layers = build_layers(present_slots, accessory_targets);
    let blink = present_slots.contains("eyes_blink").then(|| BlinkDef {
        image: "eyes_blink.png".into(),
        min_interval_ms: 2400.0,
        max_interval_ms: 5200.0,
        duration_ms: 150.0,
    });
    let note_images: Vec<String> = ["note_1", "note_2", "note_3", "note_4", "note_5"]
        .into_iter()
        .filter(|s| present_slots.contains(s))
        .map(|s| format!("{s}.png"))
        .collect();
    let notes = (!note_images.is_empty()).then_some(NotesDef {
        images: note_images,
        area: Rect {
            x: 240.0,
            y: 128.0,
            width: 320.0,
            height: 80.0,
        },
        size: 36.0,
        rise: 110.0,
        drift: 50.0,
        hue: [190.0, 320.0],
        chance: 0.85,
        max: 12,
        duration_ms: 1500.0,
    });

    let manifest = Manifest {
        format: FORMAT,
        id: id.to_owned(),
        name: name.to_owned(),
        version: "1.0.0".into(),
        author: String::new(),
        canvas: Size {
            width: STANDARD_CANVAS,
            height: STANDARD_CANVAS,
        },
        viewport: Rect {
            x: 30.0,
            y: 0.0,
            width: 740.0,
            height: 745.0,
        },
        display_scale: 0.675,
        rigs: Rigs {
            body: RigDef {
                pivot: [400.0, 704.0],
            },
            head: RigDef {
                pivot: [400.0, 452.0],
            },
            wings: Some(RigDef {
                pivot: [400.0, 475.0],
            }),
            wing_left: Some(RigDef {
                pivot: [315.0, 472.0],
            }),
            wing_right: Some(RigDef {
                pivot: [485.0, 472.0],
            }),
            tail: Some(RigDef {
                pivot: [418.0, 550.0],
            }),
            cat_ears: Some(RigDef {
                pivot: [400.0, 452.0],
            }),
            halo: Some(RigDef {
                pivot: [400.0, 146.0],
            }),
        },
        motion: Motion::default(),
        layers,
        blink,
        effects: Effects {
            beat_ring: Some(RingDef {
                center: [400.0, 340.0],
                radius: [140.0, 325.0],
                width: [13.5, 1.5],
                color: "#c084fc".into(),
                opacity: 0.42,
                duration_ms: 620.0,
            }),
            notes,
        },
    };

    let expressions = build_expressions(present_slots);
    (manifest, expressions)
}

fn accessory_rig(slot_id: &str, target: AccessoryPartTarget) -> RigName {
    match target {
        AccessoryPartTarget::Tail => RigName::Tail,
        AccessoryPartTarget::Halo => RigName::Halo,
        AccessoryPartTarget::Wings => match slot_id {
            "wing_left" => RigName::WingLeft,
            "wing_right" => RigName::WingRight,
            _ => RigName::Wings,
        },
        AccessoryPartTarget::Head => RigName::Head,
        AccessoryPartTarget::Body => RigName::Body,
        AccessoryPartTarget::Root => RigName::Root,
    }
}

fn push_accessories(
    layers: &mut Vec<LayerDef>,
    present_slots: &HashSet<&str>,
    accessory_targets: &HashMap<String, AccessoryPartTarget>,
    wanted: AccessoryPartTarget,
) {
    for def in part_slots() {
        let (Some(slot), Some(default_target)) = (def.accessory_slot, def.default_target) else {
            continue;
        };
        if !present_slots.contains(def.id) {
            continue;
        }
        let target = accessory_targets
            .get(def.id)
            .copied()
            .unwrap_or(default_target);
        if target == wanted {
            layers.push(LayerDef {
                image: Some(format!("{}.png", def.id)),
                slot: None,
                rig: accessory_rig(def.id, target),
                when: Condition::default(),
                effect: None,
                accessory: Some(slot),
            });
        }
    }
}

fn build_layers(
    present_slots: &HashSet<&str>,
    accessory_targets: &HashMap<String, AccessoryPartTarget>,
) -> Vec<LayerDef> {
    let cond =
        |activity: Option<ActivityMode>, music: Option<bool>, timer: Option<bool>| Condition {
            activity,
            music,
            timer,
        };
    let layer_img = |slot_id: &str, rig: RigName, when: Condition, effect: Option<LayerEffect>| {
        present_slots.contains(slot_id).then(|| LayerDef {
            image: Some(format!("{slot_id}.png")),
            slot: None,
            rig,
            when,
            effect,
            accessory: None,
        })
    };
    let mut layers: Vec<LayerDef> = Vec::new();
    // 从后到前：椅子 → 尾巴 → 翅膀 → 身体（即从前到后：身体 — 翅膀 — 尾巴 — 椅子）。
    if let Some(chair) = layer_img("chair_back", RigName::Root, cond(None, None, None), None) {
        layers.push(chair);
    }
    push_accessories(
        &mut layers,
        present_slots,
        accessory_targets,
        AccessoryPartTarget::Tail,
    );
    push_accessories(
        &mut layers,
        present_slots,
        accessory_targets,
        AccessoryPartTarget::Wings,
    );
    if let Some(body) = layer_img("body_base", RigName::Body, cond(None, None, None), None) {
        layers.push(body);
    }
    push_accessories(
        &mut layers,
        present_slots,
        accessory_targets,
        AccessoryPartTarget::Body,
    );
    for item in [
        layer_img("neck_shadow", RigName::Head, cond(None, None, None), None),
        layer_img("hair_back", RigName::Head, cond(None, None, None), None),
        layer_img("head_base", RigName::Head, cond(None, None, None), None),
        layer_img("blush_base", RigName::Head, cond(None, None, None), None),
    ]
    .into_iter()
    .flatten()
    {
        layers.push(item);
    }
    layers.push(LayerDef {
        image: None,
        slot: Some(Slot::Eyes),
        rig: RigName::Head,
        when: cond(None, None, None),
        effect: None,
        accessory: None,
    });
    layers.push(LayerDef {
        image: None,
        slot: Some(Slot::Mouth),
        rig: RigName::Head,
        when: cond(None, None, None),
        effect: None,
        accessory: None,
    });
    if let Some(front) = layer_img("hair_front", RigName::Head, cond(None, None, None), None) {
        layers.push(front);
    }
    push_accessories(
        &mut layers,
        present_slots,
        accessory_targets,
        AccessoryPartTarget::Head,
    );
    for item in [
        layer_img("cat_ears", RigName::CatEars, cond(None, None, None), None),
        layer_img(
            "head_headphones",
            RigName::Head,
            cond(None, Some(true), None),
            None,
        ),
    ]
    .into_iter()
    .flatten()
    {
        layers.push(item);
    }
    push_accessories(
        &mut layers,
        present_slots,
        accessory_targets,
        AccessoryPartTarget::Halo,
    );
    for item in [
        layer_img("desk_surface", RigName::Root, cond(None, None, None), None),
        layer_img(
            "prop_computer_on",
            RigName::Root,
            cond(Some(ActivityMode::Study), None, None),
            None,
        ),
        layer_img(
            "prop_computer_off",
            RigName::Root,
            cond(Some(ActivityMode::Chill), None, None),
            None,
        ),
        layer_img("prop_books", RigName::Root, cond(None, None, None), None),
    ]
    .into_iter()
    .flatten()
    {
        layers.push(item);
    }
    push_accessories(
        &mut layers,
        present_slots,
        accessory_targets,
        AccessoryPartTarget::Root,
    );
    for item in [
        layer_img(
            "prop_timer_clock",
            RigName::Root,
            cond(None, None, Some(true)),
            Some(LayerEffect::Glow),
        ),
        layer_img(
            "arms_study",
            RigName::Body,
            cond(Some(ActivityMode::Study), None, None),
            None,
        ),
        layer_img(
            "arms_chill",
            RigName::Body,
            cond(Some(ActivityMode::Chill), None, None),
            None,
        ),
    ]
    .into_iter()
    .flatten()
    {
        layers.push(item);
    }
    layers.push(LayerDef {
        image: None,
        slot: Some(Slot::Overlay),
        rig: RigName::Head,
        when: cond(None, None, None),
        effect: Some(LayerEffect::Float),
        accessory: None,
    });
    layers
}

fn build_expressions(present_slots: &HashSet<&str>) -> ExpressionsFile {
    let opt_img = |slot_id: &str| {
        present_slots
            .contains(slot_id)
            .then(|| format!("{slot_id}.png"))
    };
    let mut expressions = vec![ExpressionDef {
        id: "neutral".into(),
        name: "自然".into(),
        kind: KindDef::Base,
        resources: Resources {
            eyes: opt_img("eyes_neutral"),
            mouth: opt_img("mouth_neutral"),
            overlay: None,
            animation: None,
        },
        duration_ms: 3200,
        random: false,
        event: None,
        blink: true,
        custom: false,
    }];
    let maybe_add = |list: &mut Vec<ExpressionDef>,
                     id: &str,
                     label: &str,
                     kind: KindDef,
                     event: Option<RandomEvent>,
                     blink: bool,
                     res: Resources| {
        if res.files().next().is_some() {
            list.push(ExpressionDef {
                id: id.into(),
                name: label.into(),
                kind,
                resources: res,
                duration_ms: if kind == KindDef::Base { 4000 } else { 3200 },
                random: true,
                event,
                blink,
                custom: false,
            });
        }
    };
    maybe_add(
        &mut expressions,
        "happy",
        "开心",
        KindDef::Base,
        None,
        false,
        Resources {
            eyes: opt_img("eyes_happy"),
            mouth: opt_img("mouth_happy"),
            overlay: None,
            animation: None,
        },
    );
    maybe_add(
        &mut expressions,
        "sad",
        "难过",
        KindDef::Base,
        None,
        true,
        Resources {
            eyes: opt_img("eyes_sad"),
            mouth: opt_img("mouth_sad"),
            overlay: None,
            animation: None,
        },
    );
    maybe_add(
        &mut expressions,
        "think",
        "思考",
        KindDef::Accessory,
        Some(RandomEvent::Think),
        true,
        Resources {
            eyes: opt_img("eyes_think"),
            mouth: opt_img("mouth_think"),
            overlay: opt_img("fx_think_bubble"),
            animation: None,
        },
    );
    maybe_add(
        &mut expressions,
        "doze",
        "打瞌睡",
        KindDef::Accessory,
        Some(RandomEvent::Doze),
        true,
        Resources {
            eyes: opt_img("eyes_doze"),
            mouth: opt_img("mouth_doze"),
            overlay: opt_img("fx_doze_zzz"),
            animation: None,
        },
    );
    maybe_add(
        &mut expressions,
        "shock",
        "震惊",
        KindDef::Accessory,
        Some(RandomEvent::Shock),
        true,
        Resources {
            eyes: opt_img("eyes_shock"),
            mouth: opt_img("mouth_shock"),
            overlay: opt_img("fx_shock_marks"),
            animation: None,
        },
    );
    maybe_add(
        &mut expressions,
        "love",
        "喜欢",
        KindDef::Accessory,
        Some(RandomEvent::Love),
        true,
        Resources {
            eyes: opt_img("eyes_happy"),
            mouth: opt_img("mouth_happy"),
            overlay: opt_img("fx_love_hearts"),
            animation: None,
        },
    );
    ExpressionsFile {
        version: 1,
        expressions,
    }
}

/// 由部件 PNG 字节构建内存态角色包，用于导入界面的实时动态预览。
///
/// # Errors
/// 清单序列化或 PNG 解码失败时返回 `PackError`。
pub fn build_memory_pack(
    id: &str,
    name: &str,
    slot_pngs: &[(String, Vec<u8>)],
    accessory_targets: &HashMap<String, AccessoryPartTarget>,
) -> Result<Pack, PackError> {
    let present: HashSet<&str> = slot_pngs.iter().map(|(s, _)| s.as_str()).collect();
    let (manifest, expressions) =
        build_manifest_and_expressions(id, name, &present, accessory_targets);
    let mut mem = MemorySource::default();
    let m_bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| PackError::Syntax {
        file: MANIFEST_FILE.into(),
        detail: e.to_string(),
    })?;
    let e_bytes = serde_json::to_vec_pretty(&expressions).map_err(|e| PackError::Syntax {
        file: EXPRESSIONS_FILE.into(),
        detail: e.to_string(),
    })?;
    mem.insert(MANIFEST_FILE, m_bytes);
    mem.insert(EXPRESSIONS_FILE, e_bytes);
    for (slot_id, png_bytes) in slot_pngs {
        mem.insert(&format!("{slot_id}.png"), png_bytes.clone());
    }
    Pack::load(&mem, id, None)
}
