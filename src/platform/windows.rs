//! Windows 原生交互：真实 Build 号、DWM Mica 材质、标题栏深色模式、ShellExecuteW。
//!
//! 材质策略（任务要求）：
//! - Windows 11 22H2 及以上（Build >= 22621）：若设置启用，尝试 DWM Mica；
//! - Windows 10、Windows 11 21H2、无法识别的版本：不透明背景；
//! - Mica 调用失败：清理为 DWMSBT_NONE，回退不透明背景，绝不影响启动；
//! - 不使用 Acrylic，不设置透明窗口。

use std::ffi::OsStr;

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

use crate::error::AppError;

/// 首个支持 `DWMWA_SYSTEMBACKDROP_TYPE` Mica 的系统 Build：Windows 11 22H2。
pub const MICA_MIN_BUILD: u32 = 22621;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialMode {
    Mica,
    Opaque,
}

impl MaterialMode {
    pub fn is_mica(self) -> bool {
        self == MaterialMode::Mica
    }
}

/// Windows 11 22H2 及以上（Build >= 22621）支持 DWM Mica。
pub fn supports_mica(build: u32) -> bool {
    build >= MICA_MIN_BUILD
}

/// 纯决策函数：按真实 Build 和用户设置选择材质。
pub fn material_for_build(build: u32, effect_enabled: bool) -> MaterialMode {
    if effect_enabled && supports_mica(build) {
        MaterialMode::Mica
    } else {
        MaterialMode::Opaque
    }
}

#[cfg(windows)]
mod native {
    use super::*;

    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, SW_SHOWNORMAL};
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;

    #[repr(C)]
    struct OsVersionInfoW {
        os_version_info_size: u32,
        major_version: u32,
        minor_version: u32,
        build_number: u32,
        platform_id: u32,
        csd_version: [u16; 128],
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(version_info: *mut OsVersionInfoW) -> i32;
    }

    /// 读取真实 Windows Build 号；失败时返回 0（按不支持 Mica 处理）。
    pub fn windows_build_number() -> u32 {
        let mut info = OsVersionInfoW {
            os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
            major_version: 0,
            minor_version: 0,
            build_number: 0,
            platform_id: 0,
            csd_version: [0; 128],
        };
        // RtlGetVersion 不受应用 manifest 的兼容性版本声明影响，返回 NTSTATUS（>= 0 成功）。
        let status = unsafe { RtlGetVersion(&mut info) };
        if status >= 0 {
            info.build_number
        } else {
            0
        }
    }

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    fn shell_open(target: &OsStr) -> Result<(), AppError> {
        let operation = wide(OsStr::new("open"));
        let file = wide(target);
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        // ShellExecuteW 返回值 > 32 表示成功。
        if result as isize > 32 {
            Ok(())
        } else {
            Err(AppError::Platform(format!(
                "ShellExecuteW 打开失败（代码 {}）：{}",
                result as isize,
                target.to_string_lossy()
            )))
        }
    }

    pub fn open_url(url: &str) -> Result<(), AppError> {
        shell_open(OsStr::new(url))
    }

    /// 系统 DPI 缩放（96 DPI = 1.0），用于窗口尺寸与视口计算。
    pub fn system_dpi_scale() -> f32 {
        let dpi = unsafe { GetDpiForSystem() };
        if dpi == 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    }

    pub fn open_dir(path: &std::path::Path) -> Result<(), AppError> {
        std::fs::create_dir_all(path).map_err(|e| AppError::io(path, e))?;
        shell_open(path.as_os_str())
    }

    /// 启动阶段致命错误提示（原生消息框，GUI 子系统下也可见）。
    pub fn message_box_error(title: &str, text: &str) {
        let title_wide = wide(OsStr::new(title));
        let text_wide = wide(OsStr::new(text));
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text_wide.as_ptr(),
                title_wide.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }

    #[cfg(feature = "gui")]
    pub use gui_impl::*;

    #[cfg(feature = "gui")]
    mod gui_impl {
        use super::*;
        use std::ffi::c_void;

        use gpui_kit::{Window, WindowBackgroundAppearance};
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMWA_SYSTEMBACKDROP_TYPE,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

        const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: i32 = 19;

        fn hwnd_from_window(window: &Window) -> Option<HWND> {
            // 注意：`Window` 自身有同名 `window_handle() -> AnyWindowHandle`，
            // 这里必须用 `HasWindowHandle` trait 的关联函数取原生句柄。
            let handle = HasWindowHandle::window_handle(window).ok()?;
            match handle.as_raw() {
                RawWindowHandle::Win32(raw) => Some(raw.hwnd.get() as isize as HWND),
                _ => None,
            }
        }

        fn set_dwm_i32(hwnd: HWND, attribute: i32, value: i32) -> bool {
            let result = unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    attribute as u32,
                    &value as *const i32 as *const c_void,
                    std::mem::size_of::<i32>() as u32,
                )
            };
            result >= 0
        }

        /// 通过 Win32 读取真实客户区物理像素，再换算为逻辑像素。
        /// 用于修正 GPUI 在非 100% DPI 下初始逻辑视口偶尔等于物理像素的问题。
        pub fn logical_client_size(window: &Window) -> Option<(f32, f32)> {
            let hwnd = hwnd_from_window(window)?;
            let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let ok = unsafe { GetClientRect(hwnd, &mut rect) };
            if ok == 0 {
                return None;
            }
            let scale = window.scale_factor();
            if scale <= 0.0 {
                return None;
            }
            Some((
                (rect.right - rect.left) as f32 / scale,
                (rect.bottom - rect.top) as f32 / scale,
            ))
        }

        fn set_titlebar_dark(hwnd: HWND, dark: bool) {
            let value = i32::from(dark);
            if set_dwm_i32(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, value) {
                return;
            }
            // Windows 10 1809-1903 使用旧属性号 19；失败不影响主流程。
            if !set_dwm_i32(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE_OLD, value) {
                log::debug!("设置标题栏深色模式失败（忽略）");
            }
        }

        /// 在 GPUI 窗口上应用窗口材质，返回实际生效的模式。
        /// 调用失败或系统不支持时始终安全回退到不透明背景。
        pub fn apply_window_material(
            window: &Window,
            effect_enabled: bool,
            dark: bool,
        ) -> MaterialMode {
            let build = windows_build_number();
            let Some(hwnd) = hwnd_from_window(window) else {
                log::warn!("无法获取窗口句柄，窗口使用不透明背景");
                window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                return MaterialMode::Opaque;
            };
            set_titlebar_dark(hwnd, dark);

            let desired = material_for_build(build, effect_enabled);
            if desired == MaterialMode::Mica {
                let ok = set_dwm_i32(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW);
                if ok {
                    // 让 GPUI 走非不透明背景的渲染路径（其内部同样调用 DWM 设置 Mica）。
                    window.set_background_appearance(WindowBackgroundAppearance::MicaBackdrop);
                    log::info!("窗口材质：Mica（Windows Build {build}）");
                    return MaterialMode::Mica;
                }
                // 初始化失败：清理系统背景类型并回退不透明；不影响应用启动。
                let _ = set_dwm_i32(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE);
                window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                log::warn!("Mica 初始化失败，已回退为不透明背景（Windows Build {build}）");
                return MaterialMode::Opaque;
            }

            // 不支持的版本（或用户关闭了特效）：清理可能的系统背景并明确使用不透明背景。
            if build >= MICA_MIN_BUILD {
                let _ = set_dwm_i32(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE);
            }
            window.set_background_appearance(WindowBackgroundAppearance::Opaque);
            log::info!("窗口材质：不透明背景（Windows Build {build}，特效启用={effect_enabled}）");
            MaterialMode::Opaque
        }
    }
}

#[cfg(windows)]
pub use native::{message_box_error, open_dir, open_url, system_dpi_scale, windows_build_number};
#[cfg(all(windows, feature = "gui"))]
pub use native::{apply_window_material, logical_client_size};

#[cfg(not(windows))]
pub fn windows_build_number() -> u32 {
    0
}

#[cfg(not(windows))]
pub fn open_url(_url: &str) -> Result<(), AppError> {
    Err(AppError::Platform("仅支持 Windows".to_string()))
}

#[cfg(not(windows))]
pub fn open_dir(_path: &std::path::Path) -> Result<(), AppError> {
    Err(AppError::Platform("仅支持 Windows".to_string()))
}

#[cfg(not(windows))]
pub fn message_box_error(_title: &str, _text: &str) {}

#[cfg(not(windows))]
pub fn system_dpi_scale() -> f32 {
    1.0
}
