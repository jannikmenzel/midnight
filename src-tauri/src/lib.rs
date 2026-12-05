mod activities;
mod categories;
mod commands;
mod customers;
mod db;
mod desktop;
mod einvoice;
mod error;
mod expense_recurring;
mod expenses;
mod extract;
mod files;
mod forecast;
mod i18n;
mod invoices;
mod jobs;
mod latex;
mod ledger;
mod mcp;
mod migrations;
mod places;
mod products;
mod reports;
mod schedule;
mod search;
mod security;
mod settings;
mod tax;
mod tax_export;
mod templates;
mod tracker;
#[cfg(any(target_os = "macos", test))]
mod tray;
mod units;
mod util;
mod vat;
mod vault;

use mid_core::{Config, Hooks, McpConfig, McpHooks, SyncKind, UpdaterConfig};
use tauri::Manager;

const MCP_INSTRUCTIONS: &str = "Midnight is a local bookkeeping app for freelancers in Germany. \
Money amounts are always whole cents (€12.50 = 1250), dates are YYYY-MM-DD. \
save_* tools create a record without id and update it with id; before changing a record, always read it and write it back in full. \
Updates with missing fields are rejected. Only draft invoices can be changed or deleted. \
File paths must be absolute. Resetting all data is only possible inside the app.";

pub static CONFIG: Config = Config {
    name: "Midnight",
    slug: "midnight",
    identifier: "app.midnight",
    version: env!("CARGO_PKG_VERSION"),
    migrations: migrations::ALL,
    sync: SyncKind::Archive {
        skip: &["previews"],
    },
    mcp: McpConfig {
        instructions: MCP_INSTRUCTIONS,
        tools: commands::TOOLS,
        dispatch: mcp::dispatch,
        full_writes: &[],
        hooks: McpHooks {
            hidden: Some(mcp::hidden),
            before: Some(mcp::before),
            after: Some(mcp::after),
            note: Some(mcp::note),
        },
    },
    updater: UpdaterConfig {
        latest: "https://github.com/jannikmenzel/midnight/releases/latest/download/latest.json",
        apk: "",
        changelog: include_str!("../../CHANGELOG.md"),
    },
    hooks: Hooks {
        after_open: Some(db::after_open),
        after_restore: Some(db::after_restore),
    },
};

pub fn init() {
    mid_core::init(&CONFIG);
}

pub fn run_mcp() {
    init();
    if let Ok(dir) = mid_core::mcp::data_dir() {
        let _ = files::move_legacy_data_dir(&dir);
    }
    mid_core::mcp::run(&CONFIG)
}

#[cfg(target_os = "macos")]
fn app_menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem as P, Submenu};
    let info = app.package_info();
    let about = AboutMetadata {
        name: Some(info.name.clone()),
        version: Some(info.version.to_string()),
        ..Default::default()
    };
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                &info.name,
                true,
                &[
                    &P::about(app, None, Some(about))?,
                    &P::separator(app)?,
                    &P::services(app, None)?,
                    &P::separator(app)?,
                    &P::hide(app, None)?,
                    &P::hide_others(app, None)?,
                    &P::separator(app)?,
                    &MenuItem::with_id(
                        app,
                        APP_QUIT,
                        i18n::pick("Quit Midnight", "Midnight beenden"),
                        true,
                        Some("CmdOrCtrl+Q"),
                    )?,
                    &MenuItem::with_id(
                        app,
                        APP_QUIT_ALL,
                        i18n::pick("Quit Completely", "Vollständig beenden"),
                        true,
                        Some("Alt+CmdOrCtrl+Q"),
                    )?,
                ],
            )?,
            &Submenu::with_items(
                app,
                i18n::pick("File", "Ablage"),
                true,
                &[&P::close_window(app, None)?],
            )?,
            &Submenu::with_items(
                app,
                i18n::pick("Edit", "Bearbeiten"),
                true,
                &[
                    &P::undo(app, None)?,
                    &P::redo(app, None)?,
                    &P::separator(app)?,
                    &P::cut(app, None)?,
                    &P::copy(app, None)?,
                    &P::paste(app, None)?,
                    &P::select_all(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                i18n::pick("View", "Darstellung"),
                true,
                &[&P::fullscreen(app, None)?],
            )?,
            &Submenu::with_items(
                app,
                i18n::pick("Window", "Fenster"),
                true,
                &[
                    &P::minimize(app, None)?,
                    &P::maximize(app, None)?,
                    &P::separator(app)?,
                    &P::close_window(app, None)?,
                ],
            )?,
        ],
    )
}

#[cfg(target_os = "macos")]
const APP_QUIT: &str = "app-quit";
#[cfg(target_os = "macos")]
const APP_QUIT_ALL: &str = "app-quit-all";

fn close_or_quit(app: &tauri::AppHandle) {
    let keep = desktop::settings_of(app).is_some_and(|s| desktop::keeps_running_on_close(&s));
    #[cfg(target_os = "macos")]
    if keep {
        return tray::hide_to_menu_bar(app);
    }
    let _ = keep;
    app.exit(0);
}

pub fn run() {
    init();
    let builder = mid_core::builder();
    #[cfg(not(debug_assertions))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        desktop::open_main_window(app.clone())
    }));
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![desktop::BACKGROUND_ARG]),
        ))
        .setup(|app| {
            files::move_legacy_data_dir(&app.path().app_data_dir()?)?;
            mid_core::setup(app)?;
            let state = app.state::<db::AppState>().inner().clone();
            security::move_lock_to_file(&state)?;
            let settings = db::load_settings(&*state.conn()?)?;
            jobs::spawn(state.clone());
            #[cfg(target_os = "macos")]
            {
                tray::init(app.handle(), state.db.clone())?;
                app.set_menu(app_menu(app.handle())?)?;
            }
            let args: Vec<String> = std::env::args().collect();
            if desktop::starts_in_background(&args, &settings) {
                mid_core::desktop::keep_hidden();
                #[cfg(target_os = "macos")]
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }
            Ok(())
        })
        .on_page_load(|webview, payload| {
            if webview.label() == "main"
                && payload.event() == tauri::webview::PageLoadEvent::Finished
            {
                mid_core::desktop::page_loaded(webview.app_handle());
            }
        })
        .on_menu_event(|app, event| {
            #[cfg(target_os = "macos")]
            match event.id().as_ref() {
                APP_QUIT => close_or_quit(app),
                APP_QUIT_ALL => app.exit(0),
                _ => {}
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    close_or_quit(window.app_handle());
                }
            }
        })
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!())
        .expect("error while running Midnight")
        .run(|app, event| {
            mid_core::on_event(app, &event);
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                tray::show_main(app);
            }
        });
}

#[cfg(test)]
mod tests {
    use mid_core::SyncKind;
    use serde_json::Value;

    #[test]
    fn the_config_matches_tauri_conf() {
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], super::CONFIG.identifier);
        assert_eq!(conf["productName"], super::CONFIG.name);
        assert_eq!(conf["version"], super::CONFIG.version);
        assert_eq!(
            conf["plugins"]["updater"]["endpoints"][0],
            super::CONFIG.updater.latest
        );
    }

    #[test]
    fn data_keeps_the_names_of_earlier_versions() {
        crate::init();
        let config = mid_core::config();
        assert_eq!(config.db_file(), "midnight.db");
        assert_eq!(
            config.mcp_binary(),
            if cfg!(windows) {
                "midnight-mcp.exe"
            } else {
                "midnight-mcp"
            }
        );
        assert_eq!(config.data_dir_env(), "MIDNIGHT_DATA_DIR");
        assert_eq!(
            config.sync,
            SyncKind::Archive {
                skip: &["previews"]
            }
        );
    }

    #[test]
    fn opening_the_data_prepares_files_and_the_kit_settings() {
        let dir = tempfile::tempdir().unwrap();
        {
            let state = crate::db::state(dir.path());
            let conn = state.conn().unwrap();
            let mut settings = crate::db::load_settings(&conn).unwrap();
            settings.check_updates = false;
            crate::db::store_settings(&conn, &settings).unwrap();
            conn.execute(
                "DELETE FROM settings WHERE key IN ('language', 'check_updates')",
                [],
            )
            .unwrap();
        }
        let state = crate::db::state(dir.path());
        let conn = state.conn().unwrap();
        assert_eq!(
            mid_core::settings::get(&conn, "language")
                .unwrap()
                .as_deref(),
            Some("en")
        );
        assert!(!mid_core::settings::flag(&conn, "check_updates", true).unwrap());
        for sub in ["vault", "receipts", "invoices", "previews", "latex"] {
            assert!(state.files_dir().join(sub).is_dir(), "{sub}");
        }
    }
}
