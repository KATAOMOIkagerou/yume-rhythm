//! 主线程的组装：持有 `AppState`，执行 `update` 与 `Effect`，
//! 再把派生值的变化应用到桌宠、节拍线程、托盘、控制台、独立编辑器与存档（docs/架构.md 第 3 节）。

use crate::beat::BeatControl;
use crate::char_import::PreviewSession;
use crate::characters;
use crate::clock::{self, Mono};
use crate::effects;
use crate::io_tasks;
use crate::pet::PetControl;
use crate::shell;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;
use yume_audio::AudioService;
use yume_character::{CharacterRenderer, LayeredCharacter};
use yume_console::Console;
use yume_core::command::{CharacterCommand, SettingsCommand, TodoCommand};
use yume_core::derive::{self, PetScene, PetWindow};
use yume_core::model::settings::opacity_to_u8;
use yume_core::model::shortcuts::Shortcuts;
use yume_core::model::todo_md::render_md;
use yume_core::persist::Persisted;
use yume_core::{AppState, Command, Ctx, SplitMix64, WallMs, update};
use yume_win::{Hotkeys, Tray};

mod save_retry;

const SAVE_DELAY: Duration = Duration::from_millis(500);
const AUTOSTART_NAME: &str = "韵梦桌伴";

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Command>> = const { RefCell::new(VecDeque::new()) };
}

/// 在主线程上处理命令。可重入：处理过程中产生的命令先排队，由最外层依次处理。
pub fn dispatch(cmd: Command) {
    QUEUE.with(|q| q.borrow_mut().push_back(cmd));
    with_app(|app| {
        while let Some(cmd) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
            app.handle(cmd);
        }
    });
}

/// 借用 `App` 执行一段操作。正在处理命令（重入）时不执行。
pub fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut()
            && let Some(app) = guard.as_mut()
        {
            f(app);
        }
    });
}

pub fn install(app: App) {
    APP.with(|cell| *cell.borrow_mut() = Some(app));
}

pub fn uninstall() -> Option<App> {
    APP.with(|cell| cell.borrow_mut().take())
}

/// 其他线程与主线程之间的连接。
pub struct Links {
    pub pet: Sender<PetControl>,
    pub beat: Sender<BeatControl>,
    pub audio: AudioService,
    pub tray: Option<Tray>,
    pub hotkeys: Option<Hotkeys>,
}

pub struct App {
    pub(crate) state: AppState,
    rng: SplitMix64,
    pub(crate) console: Console,
    pub(crate) links: Links,
    pub(crate) roots: Vec<PathBuf>,
    pub(crate) user_dir: Option<PathBuf>,
    state_file: Option<PathBuf>,
    pub(crate) current_canvas: (u32, u32),
    pub(crate) char_preview: PreviewSession,
    saved: Persisted,
    saved_md_seq: u64,
    save_timer: slint::Timer,
    save_retry: save_retry::SaveRetry,
    last: Applied,
    pub(crate) quitting: bool,
    pub(crate) focus_console: bool,
    pub(crate) focus_expr: bool,
    pub(crate) focus_char: bool,
    pub(crate) auto_import_prompting: bool,
}

#[derive(Default)]
struct Applied {
    scene: Option<PetScene>,
    window: Option<PetWindow>,
    music: Option<bool>,
    locked: Option<bool>,
    autostart: Option<bool>,
    console: bool,
    expr_window: bool,
    char_window: bool,
    console_opacity: Option<u8>,
    shortcuts: Option<Shortcuts>,
}

struct LoadedCharacter {
    name: String,
    dir: String,
    expressions: Vec<yume_core::model::expression::ExpressionMeta>,
    canvas: (u32, u32),
    custom_warning: Option<String>,
    renderer: Box<dyn CharacterRenderer>,
}

impl App {
    #[must_use]
    #[allow(clippy::too_many_arguments, reason = "应用组装依赖一次性注入")]
    pub fn new(
        state: AppState,
        console: Console,
        links: Links,
        roots: Vec<PathBuf>,
        user_dir: Option<PathBuf>,
        state_file: Option<PathBuf>,
        first_run: bool,
        mono: Mono,
    ) -> Self {
        let mut saved = state.persisted();
        if first_run {
            saved.version = 0;
        }
        let initial_shortcuts = state.settings().shortcuts.clone();
        Self {
            state,
            rng: SplitMix64::new(clock::seed()),
            console,
            links,
            roots,
            user_dir,
            state_file,
            current_canvas: (800, 800),
            char_preview: PreviewSession::new(mono),
            saved,
            saved_md_seq: 0,
            save_timer: slint::Timer::default(),
            save_retry: save_retry::SaveRetry::default(),
            last: Applied {
                shortcuts: Some(initial_shortcuts),
                ..Applied::default()
            },
            quitting: false,
            focus_console: false,
            focus_expr: false,
            focus_char: false,
            auto_import_prompting: false,
        }
    }

    fn handle(&mut self, cmd: Command) {
        if self.quitting {
            return;
        }
        let now = clock::wall_now();
        let may_persist = !matches!(
            &cmd,
            Command::Audio(yume_core::command::AudioCommand::Telemetry(_)) | Command::Tick
        );
        let effects = {
            let mut ctx = Ctx::new(now, &mut self.rng);
            update(&mut self.state, cmd, &mut ctx)
        };
        for effect in effects {
            effects::run(self, effect);
        }
        self.sync(now, may_persist);
        if std::mem::take(&mut self.focus_console)
            && let Some(hwnd) = self.console.native_handle()
        {
            yume_win::bring_to_front(hwnd);
        }
        if std::mem::take(&mut self.focus_expr)
            && let Some(hwnd) = self.console.expr_native_handle()
        {
            yume_win::bring_to_front(hwnd);
        }
        if std::mem::take(&mut self.focus_char)
            && let Some(hwnd) = self.console.char_native_handle()
        {
            yume_win::bring_to_front(hwnd);
        }
        if self.quitting {
            self.shutdown();
        }
    }

    pub(crate) fn rebuild_char_preview(&mut self) {
        let Some(draft) = self.state.char_editor().draft.as_ref() else {
            self.char_preview.clear(&self.console);
            return;
        };
        let active: Vec<String> = draft
            .parts
            .iter()
            .filter(|r| r.source_path.is_some())
            .map(|r| r.slot_id.clone())
            .collect();
        self.char_preview
            .rebuild(&draft.id, &draft.name, &active, &self.console);
    }

    pub(crate) fn step_char_preview(&mut self) {
        if let Some(draft) = self.state.char_editor().draft.as_ref() {
            self.char_preview.step(draft, &self.console);
        } else {
            self.char_preview.clear(&self.console);
        }
    }

    /// 在后台线程读图、建渲染器，完成后回到主线程交给桌宠。
    pub(crate) fn load_character(&mut self, id: String) {
        let roots = self.roots.clone();
        let extra = self.state.settings().extra_character_dirs.clone();
        let custom_root = characters::custom_root(self.user_dir.as_deref());
        let seed = clock::seed();
        let spawned = std::thread::Builder::new()
            .name("load-character".into())
            .spawn(move || {
                let result = characters::load(&roots, &extra, custom_root.as_deref(), &id).map(
                    |(pack, dir)| {
                        let canvas = (pack.manifest.canvas.width, pack.manifest.canvas.height);
                        LoadedCharacter {
                            name: pack.manifest.name.clone(),
                            dir: dir.to_string_lossy().into_owned(),
                            expressions: pack.expression_meta(),
                            canvas,
                            custom_warning: pack.custom_warning.clone(),
                            renderer: Box::new(LayeredCharacter::new(pack, seed)),
                        }
                    },
                );
                let posted = slint::invoke_from_event_loop(move || {
                    let mut report = None;
                    with_app(|app| report = Some(app.accept_character(id, result)));
                    if let Some(cmd) = report {
                        dispatch(cmd);
                    }
                });
                if posted.is_err() {
                    log::debug!("事件循环已结束，丢弃角色加载结果");
                }
            });
        if let Err(e) = spawned {
            log::error!("无法启动角色加载线程：{e}");
        }
    }

    fn accept_character(&mut self, id: String, result: Result<LoadedCharacter, String>) -> Command {
        match result {
            Ok(loaded) => {
                if self.state.settings().character == id {
                    self.current_canvas = loaded.canvas;
                    let _ = self.links.pet.send(PetControl::Character(loaded.renderer));
                }
                log::info!("角色已加载：{id}（{}）", loaded.dir);
                Command::Character(CharacterCommand::Loaded {
                    id,
                    name: loaded.name,
                    dir: loaded.dir,
                    expressions: loaded.expressions,
                    canvas: loaded.canvas,
                    custom_warning: loaded.custom_warning,
                })
            }
            Err(message) => {
                log::warn!("角色 {id} 加载失败：{message}");
                Command::Character(CharacterCommand::LoadFailed { id, message })
            }
        }
    }

    fn sync(&mut self, now: WallMs, may_persist: bool) {
        let links = &self.links;
        let last = &mut self.last;

        let scene = derive::pet_scene(&self.state);
        if last.scene.as_ref() != Some(&scene) {
            let _ = links.pet.send(PetControl::Scene(scene.clone()));
            last.scene = Some(scene);
        }
        let window = derive::pet_window(&self.state);
        if last.window != Some(window) {
            let _ = links.pet.send(PetControl::Window(window));
            last.window = Some(window);
        }

        let music = self.state.audio().is_active();
        if last.music != Some(music) {
            let _ = links.beat.send(BeatControl::Active(music));
            let _ = links.pet.send(PetControl::MusicActive(music));
            if let Some(tray) = &links.tray {
                tray.set_label(
                    "audio",
                    if music {
                        "停止听歌"
                    } else {
                        "开始听歌"
                    },
                );
            }
            last.music = Some(music);
        }

        let locked = self.state.pet().locked;
        if last.locked != Some(locked) {
            if let Some(tray) = &links.tray {
                tray.set_checked("lock", locked);
            }
            last.locked = Some(locked);
        }

        let autostart = self.state.settings().autostart;
        if last.autostart != Some(autostart) {
            apply_autostart(autostart);
            if let Some(tray) = &links.tray {
                tray.set_checked("autostart", autostart);
            }
            last.autostart = Some(autostart);
        }

        if self.state.char_editor().draft.is_none() {
            self.char_preview.clear(&self.console);
        }

        let console_vis = self.state.pet().console_visible;
        let expr_vis = self.state.editor().open;
        let char_vis = self.state.char_editor().open;
        if console_vis || expr_vis || char_vis {
            self.console.render(&self.state, now);
        }
        let console_alpha = opacity_to_u8(derive::console_opacity(&self.state));
        let alpha_changed = last.console_opacity != Some(console_alpha);

        if console_vis != last.console
            && let Err(e) = self.console.set_visible(console_vis)
        {
            log::warn!("控制台窗口显示失败：{e}");
        }
        if expr_vis != last.expr_window
            && let Err(e) = self.console.set_expr_visible(expr_vis)
        {
            log::warn!("表情编辑器窗口显示失败：{e}");
        }
        if char_vis != last.char_window
            && let Err(e) = self.console.set_char_visible(char_vis)
        {
            log::warn!("角色编辑器窗口显示失败：{e}");
        }
        if console_vis
            && ((!last.console && console_vis) || alpha_changed)
            && let Some(hwnd) = self.console.native_handle()
        {
            yume_win::set_window_opacity(hwnd, console_alpha);
        }
        if expr_vis
            && ((!last.expr_window && expr_vis) || alpha_changed)
            && let Some(hwnd) = self.console.expr_native_handle()
        {
            yume_win::set_window_opacity(hwnd, console_alpha);
        }
        if char_vis
            && ((!last.char_window && char_vis) || alpha_changed)
            && let Some(hwnd) = self.console.char_native_handle()
        {
            yume_win::set_window_opacity(hwnd, console_alpha);
        }
        last.console = console_vis;
        last.expr_window = expr_vis;
        last.char_window = char_vis;
        last.console_opacity = Some(console_alpha);

        if last.shortcuts.as_ref() != Some(&self.state.settings().shortcuts) {
            let current_shortcuts = self.state.settings().shortcuts.clone();
            last.shortcuts = Some(current_shortcuts.clone());
            if let Some(hotkeys) = self.links.hotkeys.as_mut() {
                let failed = shell::rebind_hotkeys(hotkeys, &current_shortcuts);
                dispatch(Command::Settings(SettingsCommand::GlobalHotkeysFailed(
                    failed,
                )));
            }
        }

        if may_persist {
            let needs_save = self.state.persisted() != self.saved
                || self.state.todo_md_dirty_seq() != self.saved_md_seq;
            if needs_save && !self.save_timer.running() {
                self.save_timer
                    .start(slint::TimerMode::SingleShot, SAVE_DELAY, || {
                        with_app(App::save);
                    });
            }
        }
    }

    pub fn save(&mut self) {
        let mut failed = false;
        let persisted = self.state.persisted();
        if persisted != self.saved {
            if let Some(path) = &self.state_file {
                match yume_win::storage::write_text_atomic(path, &persisted.to_json()) {
                    Ok(()) => self.saved = persisted,
                    Err(e) => {
                        log::warn!("保存失败：{e}");
                        failed = true;
                    }
                }
            } else {
                self.saved = persisted;
            }
        }
        let md_seq = self.state.todo_md_dirty_seq();
        if md_seq != self.saved_md_seq {
            if let Some(path) = self.state.settings().todo_md_path.clone() {
                let content = render_md(self.state.todo_md_doc(), self.state.todo());
                match io_tasks::save_todo_md(&path, &content) {
                    Ok(()) => self.saved_md_seq = md_seq,
                    Err(err) => {
                        failed = true;
                        dispatch(Command::Todo(TodoCommand::MdFailed(err)));
                    }
                }
            } else {
                self.saved_md_seq = md_seq;
            }
        }
        if failed {
            self.schedule_save_retry();
        } else {
            self.save_retry.reset();
        }
    }

    fn schedule_save_retry(&mut self) {
        if self.quitting {
            return;
        }
        let delay = self.save_retry.next_delay();
        self.save_timer
            .start(slint::TimerMode::SingleShot, delay, || {
                with_app(App::save);
            });
    }

    pub fn shutdown(&mut self) {
        self.quitting = true;
        self.save_timer.stop();
        self.char_preview.clear(&self.console);
        self.save();
        self.links.audio.stop();
        let _ = self.links.pet.send(PetControl::Quit);
        let _ = self.links.beat.send(BeatControl::Quit);
        let _ = self.console.set_expr_visible(false);
        let _ = self.console.set_char_visible(false);
        let _ = self.console.set_visible(false);
        let _ = slint::quit_event_loop();
    }
}

fn apply_autostart(on: bool) {
    let command = std::env::current_exe()
        .ok()
        .map(|exe| format!("\"{}\"", exe.display()));
    let result = if on {
        command
            .as_deref()
            .map_or(Ok(()), |c| yume_win::set_autostart(AUTOSTART_NAME, Some(c)))
    } else {
        yume_win::set_autostart(AUTOSTART_NAME, None)
    };
    if let Err(e) = result {
        log::warn!("设置开机自启失败：{e}");
    }
}
