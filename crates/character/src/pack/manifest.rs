//! character.json 的数据结构（docs/角色包格式.md 第 1、2、4 节）。

use serde::{Deserialize, Serialize};
use yume_core::model::events::ActivityMode;
use yume_core::model::settings::AccessorySlot;

pub const FORMAT: u32 = 2;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    pub canvas: Size,
    pub viewport: Rect,
    pub display_scale: f32,
    pub rigs: Rigs,
    #[serde(default)]
    pub motion: Motion,
    pub layers: Vec<LayerDef>,
    #[serde(default)]
    pub blink: Option<BlinkDef>,
    #[serde(default)]
    pub effects: Effects,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rigs {
    pub body: RigDef,
    pub head: RigDef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wings: Option<RigDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wing_left: Option<RigDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wing_right: Option<RigDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<RigDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cat_ears: Option<RigDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub halo: Option<RigDef>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RigDef {
    pub pivot: [f32; 2],
}

/// 动作幅度倍率，1.0 为默认。
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Motion {
    pub nod_amplitude: f32,
    pub nod_tilt: f32,
    pub breath: f32,
    pub sway: f32,
    pub wing_swing_deg: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            nod_amplitude: 1.0,
            nod_tilt: 1.0,
            breath: 1.0,
            sway: 1.0,
            wing_swing_deg: 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum RigName {
    #[default]
    Root,
    Body,
    Head,
    Wings,
    WingLeft,
    WingRight,
    Tail,
    CatEars,
    Halo,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    Eyes,
    Mouth,
    Overlay,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LayerEffect {
    /// 柔和发光脉动。
    Glow,
    /// 上下漂浮。
    Float,
}

/// 显示条件，全部满足才显示。
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<ActivityMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LayerDef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<Slot>,
    #[serde(default)]
    pub rig: RigName,
    #[serde(default)]
    pub when: Condition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<LayerEffect>,
    /// 若该图层属于配件 1 / 2 / 3，则可显式声明；缺省时按默认配饰骨骼归类以兼容旧角色包。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessory: Option<AccessorySlot>,
}

impl LayerDef {
    /// 返回该图层所属的配件槽位（显式配置优先，其次按传统配饰骨骼自动归类）。
    #[must_use]
    pub const fn effective_accessory(&self) -> Option<AccessorySlot> {
        if let Some(slot) = self.accessory {
            return Some(slot);
        }
        match self.rig {
            RigName::Tail => Some(AccessorySlot::Accessory1),
            RigName::Halo => Some(AccessorySlot::Accessory2),
            RigName::Wings | RigName::WingLeft | RigName::WingRight => {
                Some(AccessorySlot::Accessory3)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BlinkDef {
    pub image: String,
    #[serde(default = "default_blink_min")]
    pub min_interval_ms: f32,
    #[serde(default = "default_blink_max")]
    pub max_interval_ms: f32,
    #[serde(default = "default_blink_duration")]
    pub duration_ms: f32,
}

fn default_blink_min() -> f32 {
    2400.0
}
fn default_blink_max() -> f32 {
    5200.0
}
fn default_blink_duration() -> f32 {
    150.0
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Effects {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat_ring: Option<RingDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<NotesDef>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RingDef {
    pub center: [f32; 2],
    /// 起始与结束半径。
    pub radius: [f32; 2],
    /// 起始与结束线宽。
    pub width: [f32; 2],
    pub color: String,
    pub opacity: f32,
    pub duration_ms: f32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NotesDef {
    pub images: Vec<String>,
    pub area: Rect,
    /// 音符高度。
    pub size: f32,
    /// 上升距离。
    pub rise: f32,
    /// 左右漂移的最大幅度（总宽）。
    pub drift: f32,
    pub hue: [f32; 2],
    pub chance: f32,
    pub max: usize,
    pub duration_ms: f32,
}
