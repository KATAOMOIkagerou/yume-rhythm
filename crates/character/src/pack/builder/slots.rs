//! 标准角色部件槽位定义与文件名别名识别。

use yume_core::model::char_editor::AccessoryPartTarget;
use yume_core::model::settings::AccessorySlot;

/// 标准角色部件槽位定义，对应樱音标准命名体系并支持常见中英文别名识别。
#[derive(Clone, Copy, Debug)]
pub struct PartSlotDef {
    pub id: &'static str,
    pub filename: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub aliases: &'static [&'static str],
    pub accessory_slot: Option<AccessorySlot>,
    pub default_target: Option<AccessoryPartTarget>,
}

const SLOTS: &[PartSlotDef] = &[
    acc_slot(
        "tail",
        "配件1 · 尾巴",
        "配件1",
        &["cattail", "尾巴", "猫尾", "配件1", "accessory1"],
        AccessorySlot::Accessory1,
        AccessoryPartTarget::Tail,
    ),
    acc_slot(
        "halo",
        "配件2 · 光环",
        "配件2",
        &["angelhalo", "光环", "天使光环", "配件2", "accessory2"],
        AccessorySlot::Accessory2,
        AccessoryPartTarget::Halo,
    ),
    acc_slot(
        "wings",
        "配件3 · 翅膀（整图）",
        "配件3",
        &["wing", "翅膀", "天使翅膀", "配件3", "accessory3"],
        AccessorySlot::Accessory3,
        AccessoryPartTarget::Wings,
    ),
    acc_slot(
        "wing_left",
        "配件3 · 左翅",
        "配件3",
        &["wingleft", "leftwing", "左翅", "左翅膀"],
        AccessorySlot::Accessory3,
        AccessoryPartTarget::Wings,
    ),
    acc_slot(
        "wing_right",
        "配件3 · 右翅",
        "配件3",
        &["wingright", "rightwing", "右翅", "右翅膀"],
        AccessorySlot::Accessory3,
        AccessoryPartTarget::Wings,
    ),
    slot(
        "cat_ears",
        "猫耳",
        "身体与头部",
        &["catears", "ears", "猫耳", "猫耳朵"],
    ),
    slot(
        "chair_back",
        "椅背",
        "场景与道具",
        &["chairback", "chair", "椅背"],
    ),
    slot(
        "body_base",
        "身体底图",
        "身体与头部",
        &["body", "身体", "身体底图"],
    ),
    slot(
        "neck_shadow",
        "颈部阴影",
        "身体与头部",
        &["neckshadow", "颈部阴影", "脖子阴影"],
    ),
    slot(
        "hair_back",
        "后发",
        "身体与头部",
        &["hairback", "backhair", "后发", "背发"],
    ),
    slot(
        "head_base",
        "头部底图",
        "身体与头部",
        &["head", "face", "头部", "脸"],
    ),
    slot("blush_base", "基础腮红", "身体与头部", &["blush", "腮红"]),
    slot(
        "hair_front",
        "前发",
        "身体与头部",
        &["hairfront", "fronthair", "bangs", "前发", "刘海"],
    ),
    slot(
        "head_headphones",
        "听歌耳机",
        "场景与道具",
        &["headphones", "headphone", "耳机"],
    ),
    slot(
        "desk_surface",
        "桌面",
        "场景与道具",
        &["desk", "table", "桌面", "桌子"],
    ),
    slot(
        "prop_computer_on",
        "电脑（开机）",
        "场景与道具",
        &["computeron", "laptopon", "电脑开", "开机电脑"],
    ),
    slot(
        "prop_computer_off",
        "电脑（待机）",
        "场景与道具",
        &["computeroff", "laptopoff", "电脑关", "待机电脑"],
    ),
    slot(
        "prop_books",
        "桌面书本",
        "场景与道具",
        &["books", "book", "书", "书本"],
    ),
    slot(
        "prop_timer_clock",
        "计时钟",
        "场景与道具",
        &["timerclock", "clock", "timer", "计时钟", "闹钟"],
    ),
    slot(
        "arms_study",
        "手臂（自习）",
        "身体与头部",
        &["armstudy", "arms_study", "自习手臂", "学习手臂"],
    ),
    slot(
        "arms_chill",
        "手臂（休闲）",
        "身体与头部",
        &["armchill", "arms_chill", "休闲手臂", "待机手臂"],
    ),
    slot(
        "eyes_neutral",
        "自然眼睛",
        "一级表情",
        &["eyeneutral", "自然眼", "自然眼睛", "默认眼睛"],
    ),
    slot(
        "mouth_neutral",
        "自然嘴巴",
        "一级表情",
        &["mouthneutral", "自然嘴", "自然嘴巴", "默认嘴巴"],
    ),
    slot(
        "eyes_blink",
        "眨眼",
        "一级表情",
        &["eyeblink", "blink", "眨眼", "闭眼"],
    ),
    slot(
        "eyes_happy",
        "开心眼睛",
        "一级表情",
        &["eyehappy", "开心眼", "开心眼睛", "笑眼"],
    ),
    slot(
        "mouth_happy",
        "开心嘴巴",
        "一级表情",
        &["mouthhappy", "开心嘴", "开心嘴巴", "笑嘴"],
    ),
    slot(
        "eyes_sad",
        "难过眼睛",
        "一级表情",
        &["eyesad", "难过眼", "难过眼睛", "哭眼"],
    ),
    slot(
        "mouth_sad",
        "难过嘴巴",
        "一级表情",
        &["mouthsad", "难过嘴", "难过嘴巴"],
    ),
    slot(
        "eyes_think",
        "思考眼睛",
        "二级表情",
        &["eyethink", "思考眼", "思考眼睛"],
    ),
    slot(
        "mouth_think",
        "思考嘴巴",
        "二级表情",
        &["mouththink", "思考嘴", "思考嘴巴"],
    ),
    slot(
        "fx_think_bubble",
        "思考泡泡",
        "二级表情",
        &["thinkbubble", "思考泡泡", "思考特效"],
    ),
    slot(
        "eyes_doze",
        "打瞌睡眼睛",
        "二级表情",
        &["eyedoze", "dozeeye", "打瞌睡眼", "瞌睡眼睛"],
    ),
    slot(
        "mouth_doze",
        "打瞌睡嘴巴",
        "二级表情",
        &["mouthdoze", "dozemouth", "打瞌睡嘴", "瞌睡嘴巴"],
    ),
    slot(
        "fx_doze_zzz",
        "瞌睡 ZZZ 特效",
        "二级表情",
        &["dozezzz", "zzz", "瞌睡特效", "打瞌睡特效"],
    ),
    slot(
        "eyes_shock",
        "震惊眼睛",
        "二级表情",
        &["eyeshock", "震惊眼", "震惊眼睛"],
    ),
    slot(
        "mouth_shock",
        "震惊嘴巴",
        "二级表情",
        &["mouthshock", "震惊嘴", "震惊嘴巴"],
    ),
    slot(
        "fx_shock_marks",
        "震惊感叹号",
        "二级表情",
        &["shockmarks", "shockfx", "震惊特效"],
    ),
    slot(
        "fx_love_hearts",
        "喜欢爱心",
        "二级表情",
        &["lovehearts", "hearts", "爱心", "喜欢特效"],
    ),
    slot("note_1", "音符 1", "特效音符", &["note1", "音符1"]),
    slot("note_2", "音符 2", "特效音符", &["note2", "音符2"]),
    slot("note_3", "音符 3", "特效音符", &["note3", "音符3"]),
    slot("note_4", "音符 4", "特效音符", &["note4", "音符4"]),
    slot("note_5", "音符 5", "特效音符", &["note5", "音符5"]),
];

const fn acc_slot(
    id: &'static str,
    label: &'static str,
    category: &'static str,
    aliases: &'static [&'static str],
    accessory_slot: AccessorySlot,
    default_target: AccessoryPartTarget,
) -> PartSlotDef {
    let mut def = slot(id, label, category, aliases);
    def.accessory_slot = Some(accessory_slot);
    def.default_target = Some(default_target);
    def
}

const fn slot(
    id: &'static str,
    label: &'static str,
    category: &'static str,
    aliases: &'static [&'static str],
) -> PartSlotDef {
    PartSlotDef {
        id,
        filename: match id.as_bytes() {
            b"wings" => "wings.png",
            b"wing_left" => "wing_left.png",
            b"wing_right" => "wing_right.png",
            b"tail" => "tail.png",
            b"cat_ears" => "cat_ears.png",
            b"halo" => "halo.png",
            b"chair_back" => "chair_back.png",
            b"body_base" => "body_base.png",
            b"neck_shadow" => "neck_shadow.png",
            b"hair_back" => "hair_back.png",
            b"head_base" => "head_base.png",
            b"blush_base" => "blush_base.png",
            b"hair_front" => "hair_front.png",
            b"head_headphones" => "head_headphones.png",
            b"desk_surface" => "desk_surface.png",
            b"prop_computer_on" => "prop_computer_on.png",
            b"prop_computer_off" => "prop_computer_off.png",
            b"prop_books" => "prop_books.png",
            b"prop_timer_clock" => "prop_timer_clock.png",
            b"arms_study" => "arms_study.png",
            b"arms_chill" => "arms_chill.png",
            b"eyes_neutral" => "eyes_neutral.png",
            b"mouth_neutral" => "mouth_neutral.png",
            b"eyes_blink" => "eyes_blink.png",
            b"eyes_happy" => "eyes_happy.png",
            b"mouth_happy" => "mouth_happy.png",
            b"eyes_sad" => "eyes_sad.png",
            b"mouth_sad" => "mouth_sad.png",
            b"eyes_think" => "eyes_think.png",
            b"mouth_think" => "mouth_think.png",
            b"fx_think_bubble" => "fx_think_bubble.png",
            b"eyes_doze" => "eyes_doze.png",
            b"mouth_doze" => "mouth_doze.png",
            b"fx_doze_zzz" => "fx_doze_zzz.png",
            b"eyes_shock" => "eyes_shock.png",
            b"mouth_shock" => "mouth_shock.png",
            b"fx_shock_marks" => "fx_shock_marks.png",
            b"fx_love_hearts" => "fx_love_hearts.png",
            b"note_1" => "note_1.png",
            b"note_2" => "note_2.png",
            b"note_3" => "note_3.png",
            b"note_4" => "note_4.png",
            _ => "note_5.png",
        },
        label,
        category,
        aliases,
        accessory_slot: None,
        default_target: None,
    }
}

/// 全部标准角色部件槽位目录（顺序即推荐图层检查顺序）。
#[must_use]
pub fn part_slots() -> &'static [PartSlotDef] {
    SLOTS
}

/// 按文件名（不含扩展名）匹配标准部件槽位。
#[must_use]
pub fn match_part_slot(file_stem: &str) -> Option<&'static PartSlotDef> {
    let raw = file_stem.trim().to_lowercase();
    if raw.is_empty() {
        return None;
    }
    let compact: String = raw
        .chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .collect();
    for def in SLOTS {
        if raw == def.id || raw == def.label.to_lowercase() {
            return Some(def);
        }
        let id_compact: String = def.id.chars().filter(|&c| c != '_').collect();
        if compact == id_compact {
            return Some(def);
        }
        if def
            .aliases
            .iter()
            .any(|a| raw == *a || compact == a.chars().filter(|&c| c != '_').collect::<String>())
        {
            return Some(def);
        }
    }
    None
}
