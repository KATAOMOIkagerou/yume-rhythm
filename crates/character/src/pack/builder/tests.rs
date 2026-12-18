use super::*;
use yume_core::model::settings::AccessorySlot;

fn tiny_png() -> Vec<u8> {
    let mut rgba = vec![0u8; 4 * 4 * 4];
    rgba[3] = 255;
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 4, 4);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    if let Ok(mut w) = enc.write_header() {
        let _ = w.write_image_data(&rgba);
    }
    out
}

#[test]
fn matches_standard_names_and_chinese_aliases() {
    assert_eq!(
        match_part_slot("body_base").map(|s| s.id),
        Some("body_base")
    );
    assert_eq!(
        match_part_slot("自然眼睛").map(|s| s.id),
        Some("eyes_neutral")
    );
    assert_eq!(
        match_part_slot("fx-love-hearts").map(|s| s.id),
        Some("fx_love_hearts")
    );
    assert_eq!(match_part_slot("音符2").map(|s| s.id), Some("note_2"));
    assert_eq!(match_part_slot("左翅").map(|s| s.id), Some("wing_left"));
    assert_eq!(match_part_slot("配件2").map(|s| s.id), Some("halo"));
    assert!(match_part_slot("unknown_layer").is_none());
}

#[test]
fn builds_and_renders_partial_memory_pack() {
    let png = tiny_png();
    let mut targets = HashMap::new();
    targets.insert("tail".into(), AccessoryPartTarget::Head);
    let pack = build_memory_pack(
        "demo",
        "测试",
        &[
            ("chair_back".into(), png.clone()),
            ("tail".into(), png.clone()),
            ("wings".into(), png.clone()),
            ("body_base".into(), png.clone()),
            ("head_base".into(), png.clone()),
            ("arms_study".into(), png.clone()),
            ("arms_chill".into(), png),
        ],
        &targets,
    );
    assert!(pack.is_ok());
    if let Ok(pack) = pack {
        for name in ["arms_study.png", "arms_chill.png"] {
            assert!(pack.manifest.layers.iter().any(|layer| {
                layer.image.as_deref() == Some(name) && layer.rig == RigName::Body
            }));
        }
        assert!(pack.manifest.layers.iter().any(|layer| {
            layer.image.as_deref() == Some("tail.png")
                && layer.rig == RigName::Head
                && layer.accessory == Some(AccessorySlot::Accessory1)
        }));
        assert!(pack.manifest.layers.iter().any(|layer| {
            layer.image.as_deref() == Some("wings.png")
                && layer.rig == RigName::Wings
                && layer.accessory == Some(AccessorySlot::Accessory3)
        }));
    }
}

#[test]
fn default_layer_order_matches_body_wings_tail_chair() {
    let png = tiny_png();
    let pack = build_memory_pack(
        "order",
        "层级测试",
        &[
            ("chair_back".into(), png.clone()),
            ("tail".into(), png.clone()),
            ("wing_left".into(), png.clone()),
            ("wing_right".into(), png.clone()),
            ("body_base".into(), png),
        ],
        &HashMap::new(),
    );
    let Ok(pack) = pack else {
        panic!("应构建成功");
    };
    let pos = |name| {
        pack.manifest
            .layers
            .iter()
            .position(|l| l.image.as_deref() == Some(name))
    };
    let (Some(chair), Some(tail), Some(wl), Some(wr), Some(body)) = (
        pos("chair_back.png"),
        pos("tail.png"),
        pos("wing_left.png"),
        pos("wing_right.png"),
        pos("body_base.png"),
    ) else {
        panic!("缺少图层");
    };
    assert!(chair < tail && tail < wl && tail < wr && wl < body && wr < body);
}
