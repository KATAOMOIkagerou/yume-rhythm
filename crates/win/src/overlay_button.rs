//! 可点击的悬浮分层按钮窗口（不抢焦点，且始终可响应点击，用于锁头快速切换）。

use crate::surface::Surface;
use std::cell::Cell;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging as wm;
use windows::core::{HSTRING, PCWSTR, Result, w};

const OVERLAY_CLASS: PCWSTR = w!("YunMengZhuoBanOverlayBtn");

struct OverlayState {
    clicked: Cell<bool>,
}

pub struct OverlayButton {
    hwnd: HWND,
    state: Box<OverlayState>,
    surface: Option<Surface>,
    visible: bool,
}

impl OverlayButton {
    /// 创建悬浮按钮（初始隐藏）。
    ///
    /// # Errors
    /// 系统拒绝创建窗口时返回错误。
    pub fn create(title: &str) -> Result<Self> {
        // SAFETY: 标准 Win32 分层工具窗口创建，`state` 装箱后地址固定并在 `Drop` 时销毁窗口后才释放。
        unsafe {
            let instance = GetModuleHandleW(None)?;
            register_class(instance.into())?;
            let ex_style =
                wm::WS_EX_LAYERED | wm::WS_EX_TOOLWINDOW | wm::WS_EX_TOPMOST | wm::WS_EX_NOACTIVATE;
            let hwnd = wm::CreateWindowExW(
                ex_style,
                OVERLAY_CLASS,
                &HSTRING::from(title),
                wm::WS_POPUP,
                -32_000,
                -32_000,
                1,
                1,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            let state = Box::new(OverlayState {
                clicked: Cell::new(false),
            });
            let ptr: *const OverlayState = &*state;
            wm::SetWindowLongPtrW(hwnd, wm::GWLP_USERDATA, ptr as isize);
            Ok(Self {
                hwnd,
                state,
                surface: None,
                visible: false,
            })
        }
    }

    /// 更新预乘 BGRA 画面并提交位置。
    ///
    /// # Errors
    /// 位图或 `UpdateLayeredWindow` 失败。
    pub fn present(&mut self, bgra: &[u8], width: u32, height: u32) -> Result<()> {
        let (w, h) = (
            i32::try_from(width).unwrap_or(i32::MAX),
            i32::try_from(height).unwrap_or(i32::MAX),
        );
        if self.surface.as_ref().is_none_or(|s| s.size() != (w, h)) {
            self.surface = Some(Surface::new(w, h)?);
        }
        let Some(surface) = self.surface.as_mut() else {
            return Ok(());
        };
        surface.write(bgra);
        let size = SIZE { cx: w, cy: h };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: `self.hwnd` 与 `surface` 均有效，指针仅指向本函数栈上局部变量。
        unsafe {
            wm::UpdateLayeredWindow(
                self.hwnd,
                None,
                None,
                Some(&raw const size),
                Some(surface.dc()),
                Some(&raw const origin),
                COLORREF(0),
                Some(&raw const blend),
                wm::ULW_ALPHA,
            )?;
        }
        Ok(())
    }

    pub fn set_position(&self, x: i32, y: i32) {
        let flags = wm::SWP_NOSIZE | wm::SWP_NOZORDER | wm::SWP_NOACTIVATE;
        // SAFETY: 窗口有效，仅调整位置。
        unsafe {
            let _ = wm::SetWindowPos(self.hwnd, None, x, y, 0, 0, flags);
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        let cmd = if visible {
            wm::SW_SHOWNOACTIVATE
        } else {
            wm::SW_HIDE
        };
        // SAFETY: 窗口有效，不激活窗口。
        unsafe {
            let _ = wm::ShowWindow(self.hwnd, cmd);
        }
        if visible {
            self.ensure_topmost();
        }
    }

    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn ensure_topmost(&self) {
        if !self.visible {
            return;
        }
        let flags = wm::SWP_NOMOVE | wm::SWP_NOSIZE | wm::SWP_NOACTIVATE;
        // SAFETY: 保持浮标始终在桌宠之上的 TOPMOST 层级。
        unsafe {
            let _ = wm::SetWindowPos(self.hwnd, Some(wm::HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }

    #[must_use]
    pub fn contains_point(&self, x: i32, y: i32) -> bool {
        let mut rect = RECT::default();
        // SAFETY: `rect` 为局部变量。
        unsafe {
            if wm::GetWindowRect(self.hwnd, &raw mut rect).is_err() {
                return false;
            }
        }
        x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
    }

    #[must_use]
    pub fn take_clicked(&self) -> bool {
        self.state.clicked.replace(false)
    }
}

impl Drop for OverlayButton {
    fn drop(&mut self) {
        // SAFETY: 清空 user data 并销毁窗口。
        unsafe {
            wm::SetWindowLongPtrW(self.hwnd, wm::GWLP_USERDATA, 0);
            let _ = wm::DestroyWindow(self.hwnd);
        }
    }
}

fn register_class(instance: windows::Win32::Foundation::HINSTANCE) -> Result<()> {
    static REGISTER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let ok = *REGISTER.get_or_init(|| {
        // SAFETY: 结构体字段均为有效值，类名与光标句柄来自系统。
        unsafe {
            let class = wm::WNDCLASSEXW {
                cbSize: u32::try_from(std::mem::size_of::<wm::WNDCLASSEXW>()).unwrap_or(0),
                lpfnWndProc: Some(overlay_proc),
                hInstance: instance,
                hCursor: wm::LoadCursorW(None, wm::IDC_HAND).unwrap_or_default(),
                lpszClassName: OVERLAY_CLASS,
                ..Default::default()
            };
            wm::RegisterClassExW(&raw const class) != 0
        }
    });
    if ok {
        Ok(())
    } else {
        Err(windows::core::Error::from_thread())
    }
}

extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: `GWLP_USERDATA` 由 `create` 设置并在 `Drop` 前一直有效。
    let state =
        unsafe { (wm::GetWindowLongPtrW(hwnd, wm::GWLP_USERDATA) as *const OverlayState).as_ref() };
    let Some(state) = state else {
        // SAFETY: 默认消息处理。
        return unsafe { wm::DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    match msg {
        wm::WM_MOUSEACTIVATE => LRESULT(wm::MA_NOACTIVATE as isize),
        wm::WM_LBUTTONUP => {
            state.clicked.set(true);
            LRESULT(0)
        }
        // SAFETY: 默认消息处理。
        _ => unsafe { wm::DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
