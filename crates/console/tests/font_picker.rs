//! 字体搜索与点击回写回归测试：过滤后再点击候选行必须准确选中对应字体。
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "测试辅助函数，出错即测试失败"
)]

use slint::ComponentHandle;
use slint::Model;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use std::cell::RefCell;
use std::rc::Rc;
use yume_console::{Console, Store};
use yume_core::command::SettingsCommand;
use yume_core::{AppState, Command, Ctx, SplitMix64, WallMs, update};

struct Headless;

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}

#[test]
fn filtered_font_selection_maps_back_to_original_family() {
    slint::platform::set_platform(Box::new(Headless)).expect("设置平台");

    let dispatched: Rc<RefCell<Vec<Command>>> = Rc::new(RefCell::new(Vec::new()));
    let cap = dispatched.clone();
    let console = Console::new(Rc::new(move |cmd| cap.borrow_mut().push(cmd))).expect("创建控制台");

    let mut state = AppState::default();
    let mut rng = SplitMix64::new(1);
    let now = WallMs(1_000_000);
    update(
        &mut state,
        Command::Settings(SettingsCommand::FontsListed(vec![
            "Microsoft YaHei UI".into(),
            "KaiTi".into(),
            "Consolas".into(),
        ])),
        &mut Ctx::new(now, &mut rng),
    );
    console.render(&state, now);

    let store = console.window().global::<Store>();
    store.invoke_filter_zh_fonts("kai".into());
    let zh_opts = store.get_zh_fonts();
    assert_eq!(zh_opts.row_count(), 1);
    let matched_zh = zh_opts.row_data(0).expect("应命中 KaiTi");
    assert_eq!(matched_zh.label.as_str(), "KaiTi");
    store.invoke_select_zh_font(matched_zh.index);

    store.invoke_filter_en_fonts("con".into());
    let en_opts = store.get_en_fonts();
    assert_eq!(en_opts.row_count(), 1);
    let matched_en = en_opts.row_data(0).expect("应命中 Consolas");
    assert_eq!(matched_en.label.as_str(), "Consolas");
    store.invoke_select_en_font(matched_en.index);

    let cmds = dispatched.borrow();
    assert_eq!(
        cmds.as_slice(),
        &[
            Command::Settings(SettingsCommand::SetZhFontFamily(Some("KaiTi".into()))),
            Command::Settings(SettingsCommand::SetEnFontFamily(Some("Consolas".into()))),
        ]
    );
}
