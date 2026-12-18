use super::*;

fn test_png(width: u32, height: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    rgba[3] = 255;
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    if let Ok(mut writer) = encoder.write_header() {
        let _ = writer.write_image_data(&rgba);
    }
    out
}

fn transparent_png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    if let Ok(mut writer) = encoder.write_header() {
        let _ = writer.write_image_data(&[0, 0, 0, 0]);
    }
    out
}

fn base_source() -> MemorySource {
    let mut src = MemorySource::default();
    src.insert(
        MANIFEST_FILE,
        r#"{
            "format": 2,
            "id": "mini",
            "name": "测试角色",
            "canvas": { "width": 16, "height": 16 },
            "viewport": { "x": 0, "y": 0, "width": 16, "height": 16 },
            "display_scale": 1.0,
            "rigs": {
                "body": { "pivot": [8, 12] },
                "head": { "pivot": [8, 8] }
            },
            "layers": [
                { "slot": "eyes" },
                { "slot": "mouth" },
                { "slot": "overlay" }
            ]
        }"#
        .as_bytes()
        .to_vec(),
    );
    src.insert(
        EXPRESSIONS_FILE,
        r#"{
            "version": 1,
            "expressions": [
                {
                    "id": "neutral",
                    "name": "自然",
                    "type": "base",
                    "resources": { "eyes": "e.png", "mouth": "m.png" },
                    "durationMs": 3200
                }
            ]
        }"#
        .as_bytes()
        .to_vec(),
    );
    let png16 = test_png(16, 16);
    src.insert("e.png", png16.clone());
    src.insert("m.png", png16);
    src
}

#[test]
fn loads_and_renders_custom_accessory_with_overlay_only() {
    let main = base_source();
    let mut custom = MemorySource::default();
    custom.insert(
        EXPRESSIONS_FILE,
        r#"{
            "version": 1,
            "expressions": [
                {
                    "id": "custom-1",
                    "name": "星星",
                    "type": "accessory",
                    "resources": { "overlay": "stars.png" },
                    "durationMs": 3000,
                    "random": true
                }
            ]
        }"#
        .as_bytes()
        .to_vec(),
    );
    custom.insert("stars.png", test_png(16, 16));

    let Ok(pack) = Pack::load(&main, "mini", Some(&custom)) else {
        assert!(Pack::load(&main, "mini", Some(&custom)).is_ok());
        return;
    };
    assert_eq!(pack.custom_warning, None);
    let meta = pack.expression_meta();
    let custom_meta = meta.iter().find(|m| m.id == "custom-1");
    assert!(custom_meta.is_some_and(|m| m.custom));
    assert!(pack.images.contains_key("custom/stars.png"));

    let mut renderer = crate::LayeredCharacter::new(pack, 1);
    let scene = yume_core::derive::PetScene {
        activity: yume_core::model::events::ActivityMode::Chill,
        music: false,
        follow_beat: false,
        head_beat_style: yume_core::model::settings::HeadBeatStyle::Nod,
        accessories_visible: [true, true, true],
        hide_body: false,
        timer_running: false,
        base_expression: "neutral".into(),
        accessory_expression: Some("custom-1".into()),
        event: None,
        dozing: false,
    };
    let mut frame = crate::Frame::default();
    use crate::CharacterRenderer;
    renderer.advance(0.0, &scene, &yume_beat::MotionFrame::default());
    assert!(renderer.render(&mut frame, 1.0));
}

#[test]
fn auto_resizes_off_dimension_png_and_tolerates_missing_parts() {
    let mut src = MemorySource::default();
    src.insert(
        MANIFEST_FILE,
        r#"{
            "format": 2,
            "id": "partial",
            "name": "残缺测试",
            "canvas": { "width": 16, "height": 16 },
            "viewport": { "x": 0, "y": 0, "width": 16, "height": 16 },
            "display_scale": 1.0,
            "rigs": { "body": { "pivot": [8, 12] }, "head": { "pivot": [8, 8] } },
            "layers": [
                { "image": "body.png" },
                { "slot": "eyes" },
                { "slot": "mouth" }
            ],
            "blink": { "image": "missing_blink.png" }
        }"#
        .as_bytes()
        .to_vec(),
    );
    src.insert(
        EXPRESSIONS_FILE,
        r#"{
            "version": 1,
            "expressions": [
                {
                    "id": "neutral",
                    "name": "自然",
                    "type": "base",
                    "resources": { "eyes": "missing_eyes.png" },
                    "durationMs": 3200
                }
            ]
        }"#
        .as_bytes()
        .to_vec(),
    );
    // 给不同尺寸（32×32）的 body.png，其余缺失
    src.insert("body.png", test_png(32, 32));

    let Ok(pack) = Pack::load(&src, "partial", None) else {
        assert!(Pack::load(&src, "partial", None).is_ok());
        return;
    };
    assert!(pack.images.contains_key("body.png"));
    assert!(pack.missing_parts.contains(&"missing_eyes.png".to_owned()));
    assert!(pack.missing_parts.contains(&"missing_blink.png".to_owned()));

    let mut renderer = crate::LayeredCharacter::new(pack, 1);
    let scene = yume_core::derive::PetScene {
        activity: yume_core::model::events::ActivityMode::Chill,
        music: false,
        follow_beat: false,
        head_beat_style: yume_core::model::settings::HeadBeatStyle::Nod,
        accessories_visible: [true, true, true],
        hide_body: false,
        timer_running: false,
        base_expression: "neutral".into(),
        accessory_expression: None,
        event: None,
        dozing: false,
    };
    let mut frame = crate::Frame::default();
    use crate::CharacterRenderer;
    renderer.advance(0.0, &scene, &yume_beat::MotionFrame::default());
    assert!(renderer.render(&mut frame, 1.0));
}

#[test]
fn rejects_pack_over_cumulative_image_pixel_budget() {
    let mut src = MemorySource::default();
    let layers: Vec<_> = (0..64)
        .map(|i| serde_json::json!({ "image": format!("layer_{i}.png") }))
        .collect();
    let manifest = serde_json::json!({
        "format": 2,
        "id": "pixel-budget",
        "name": "像素预算测试",
        "canvas": { "width": 1025, "height": 1025 },
        "viewport": { "x": 0, "y": 0, "width": 1025, "height": 1025 },
        "display_scale": 1.0,
        "rigs": {
            "body": { "pivot": [512, 800] },
            "head": { "pivot": [512, 400] }
        },
        "layers": layers
    });
    src.insert(MANIFEST_FILE, manifest.to_string().into_bytes());
    src.insert(
        EXPRESSIONS_FILE,
        r#"{"version":1,"expressions":[{"id":"neutral","name":"自然","type":"base","resources":{},"durationMs":3200}]}"#.as_bytes().to_vec(),
    );
    let png = transparent_png();
    for i in 0..64 {
        src.insert(&format!("layer_{i}.png"), png.clone());
    }

    assert!(matches!(
        Pack::load(&src, "pixel-budget", None),
        Err(PackError::Invalid(detail)) if detail.contains("图片总像素数超过")
    ));
}

#[test]
fn duplicate_custom_id_warns_without_failing_main_pack() {
    let main = base_source();
    let mut dup = MemorySource::default();
    dup.insert(
        EXPRESSIONS_FILE,
        r#"{
            "version": 1,
            "expressions": [
                {
                    "id": "neutral",
                    "name": "冲突",
                    "type": "accessory",
                    "resources": { "overlay": "ok.png" },
                    "durationMs": 3000
                }
            ]
        }"#
        .as_bytes()
        .to_vec(),
    );
    dup.insert("ok.png", test_png(16, 16));
    let Ok(pack_dup) = Pack::load(&main, "mini", Some(&dup)) else {
        assert!(Pack::load(&main, "mini", Some(&dup)).is_ok());
        return;
    };
    assert!(pack_dup.custom_warning.is_some());
    assert_eq!(pack_dup.expressions.len(), 1);
}
