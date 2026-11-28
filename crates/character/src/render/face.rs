//! 由场景与眨眼状态决定眼、嘴、特效用哪张图。

use crate::pack::Pack;
use yume_core::derive::PetScene;
use yume_core::model::events::RandomEvent;
use yume_core::model::expression::NEUTRAL;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Face {
    pub eyes: Option<String>,
    pub mouth: Option<String>,
    pub overlay: Option<String>,
    /// 基础表情的整图：有它时只画这张图（跟随头部）和特效。
    pub full: Option<String>,
}

/// 此刻是否允许眨眼。
#[must_use]
pub fn blink_allowed(pack: &Pack, scene: &PetScene) -> bool {
    let Some(base) = pack.expression(&scene.base_expression) else {
        return false;
    };
    let accessory_has_eyes = scene
        .accessory_expression
        .as_deref()
        .and_then(|id| pack.expression(id))
        .is_some_and(|a| a.resources.eyes.is_some());
    pack.manifest
        .blink
        .as_ref()
        .is_some_and(|b| pack.images.contains_key(&b.image))
        && base.blink
        && base.resources.animation.is_none()
        && !accessory_has_eyes
        && !matches!(scene.event, Some(RandomEvent::Love | RandomEvent::Doze))
}

#[must_use]
pub fn resolve(pack: &Pack, scene: &PetScene, blinking: bool) -> Face {
    let has_img =
        |opt: Option<&String>| opt.filter(|name| pack.images.contains_key(*name)).cloned();
    let neutral = pack.expression(NEUTRAL).map(|e| &e.resources);
    let base = pack
        .expression(&scene.base_expression)
        .map(|e| &e.resources)
        .or(neutral);
    let accessory = scene
        .accessory_expression
        .as_deref()
        .and_then(|id| pack.expression(id))
        .map(|e| &e.resources);

    let base_eyes = base
        .and_then(|r| has_img(r.eyes.as_ref()))
        .or_else(|| neutral.and_then(|r| has_img(r.eyes.as_ref())));
    let blink_eyes = pack
        .manifest
        .blink
        .as_ref()
        .and_then(|b| has_img(Some(&b.image)));
    let eyes = accessory
        .and_then(|a| has_img(a.eyes.as_ref()))
        .or(if blinking { blink_eyes } else { None })
        .or(base_eyes);
    let mouth = accessory
        .and_then(|a| has_img(a.mouth.as_ref()))
        .or_else(|| base.and_then(|r| has_img(r.mouth.as_ref())))
        .or_else(|| neutral.and_then(|r| has_img(r.mouth.as_ref())));
    let overlay = accessory
        .and_then(|a| has_img(a.overlay.as_ref()).or_else(|| has_img(a.animation.as_ref())));
    let full = base.and_then(|r| has_img(r.animation.as_ref()));
    Face {
        eyes,
        mouth,
        overlay,
        full,
    }
}
