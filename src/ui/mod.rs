//! GPUI Kit 图形界面入口。

pub mod app;
pub mod history_page;
pub mod search_page;
pub mod settings_page;
pub mod tables;
pub mod theme;
pub mod widgets;

use gpui_kit::*;
use gpui_kit::component::TitleBar;

use crate::core::captcha::verify_model_files;
use crate::platform;
use crate::storage::config::load_settings;
use crate::storage::db::Database;
use crate::storage::logging::init_logging;
use crate::storage::paths::AppPaths;
use app::{AppView, APP_TITLE};

/// 根表面插件：gpui-component 的默认插件会给根表面铺上主题不透明背景，
/// 从而盖住 DWM Mica。此插件在它之后注册，仅把根表面改为透明；实际背景由
/// AppView 根据当前材质绘制（Mica 时页面透明，非 Mica 时使用主题底色）。
struct TransparentRoot;

impl Render for TransparentRoot {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl gpui_kit::base::RootPlugin for TransparentRoot {
    fn style(&self, surface: &mut Stateful<Div>, _window: &mut Window, _cx: &mut App) {
        use gpui_kit::gpui::Refineable;
        surface
            .style()
            .refine(&StyleRefinement::default().bg(gpui_kit::transparent_black()));
    }
}

/// 启动 GUI（由 `fujian-zfcg-gui` 调用）。
pub fn run_gui() {
    let paths = match AppPaths::from_current_exe() {
        Ok(paths) => paths,
        Err(error) => {
            platform::message_box_error("启动失败", &error.user_message());
            return;
        }
    };
    if let Err(error) = paths.ensure_dirs() {
        platform::message_box_error(
            "启动失败",
            &format!("无法创建数据目录：{error}"),
        );
        return;
    }
    if let Err(error) = init_logging(&paths, false) {
        // 日志初始化失败不应阻止应用运行；记录到 stderr，继续启动界面。
        eprintln!("{error}");
    }
    if let Err(error) = verify_model_files(&paths.models_dir()) {
        log::error!("{error}");
        platform::message_box_error("启动失败", &error.user_message());
        return;
    }
    let (settings, warnings) = load_settings(&paths.config_path(), &paths.export_dir());
    for warning in &warnings {
        log::warn!("{warning}");
    }
    let db = match Database::open(paths.db_path()) {
        Ok(db) => db,
        Err(error) => {
            log::error!("打开数据库失败：{error}");
            platform::message_box_error(
                "无法打开数据库",
                &format!("数据文件 data/app.db 无法打开：{error}"),
            );
            return;
        }
    };

    // AllAssets 包含完整 Lucide 图标集（约 +1MB），避免运行时缺失 circle-stop/download 等图标。
    let app = gpui_kit::application().with_assets(gpui_kit::assets::AllAssets);
    app.run(move |cx| {
        gpui_kit::init(cx);
        gpui_kit::base::Root::register_plugin(cx, |_, _| TransparentRoot);
        // 关闭最后一个窗口时退出应用；退出回调中会停止检索线程并等待最多 8 秒。
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let options = WindowOptions {
            // GPUI 的窗口 bounds 使用逻辑像素（与 Qt 的窗口尺寸语义一致）。
            window_bounds: Some(WindowBounds::centered(None, size(px(1180.), px(780.)), cx)),
            window_min_size: Some(size(px(1080.), px(720.))),
            // 初始即告知 GPUI 目标材质（Build>=22621 且启用特效时）；实际 DWM 调用与失败回退在 AppView::new 中完成。
            window_background: if platform::material_for_build(
                platform::windows_build_number(),
                settings.window_effect,
            ) == platform::MaterialMode::Mica
            {
                WindowBackgroundAppearance::MicaBackdrop
            } else {
                WindowBackgroundAppearance::Opaque
            },
            app_id: Some("FujianZfcg.Desktop".to_string()),
            // 自定义标题栏由 AppView 绘制；appears_transparent = true 使客户区
            // 延伸到标题栏区域，Mica 得以从标题栏与正文连续透出。
            ..TitleBar::window_options()
        };
        let paths_for_view = paths.clone();
        let db_for_view = db.clone();
        let settings_for_view = settings.clone();
        if let Err(error) = gpui_kit::open_window(options, cx, move |window, cx| {
            let view = cx.new(|cx| {
                AppView::new(
                    window,
                    cx,
                    paths_for_view.clone(),
                    db_for_view.clone(),
                    settings_for_view.clone(),
                )
            });
            window.set_window_title(APP_TITLE);
            view
        }) {
            log::error!("创建主窗口失败：{error}");
        }
    });
}
