// Release builds are a GUI app: no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("Tabesh is a Windows application. `tabesh-core` is the portable part.");

mod admin;
mod backup;
mod benchmark;
mod cheats;
mod clean;
mod commands;
mod disks;
mod fps;
mod helper;
mod http;
mod icon;
mod library;
mod menu;
mod monitor;
mod overlay;
mod pads;
mod playtime;
mod rgb;
mod rtss;
mod screen;
mod sensors;
mod settings;
mod shm;
mod specs;
mod stats;
mod state;
mod tray;
mod typing;
mod updater;
mod windows;

use std::sync::Arc;
use tauri::Manager;

fn main() {
    // The elevated frame timing helper, not the launcher.
    let args: Vec<String> = std::env::args().collect();
    // The elevated sensor reader's starter, not the launcher.
    if let [_, flag, launcher] = args.as_slice() {
        if flag == "--sensors" {
            if let Ok(launcher) = launcher.parse() {
                stats::run(launcher);
            }
            return;
        }
    }
    // The elevated reader of drive health, not the launcher either.
    if let [_, flag, launcher] = args.as_slice() {
        if flag == "--disks" {
            if let Ok(launcher) = launcher.parse() {
                disks::run(launcher);
            }
            return;
        }
    }
    if let [_, flag, launcher, user] = args.as_slice() {
        if flag == "--frames" {
            if let Ok(launcher) = launcher.parse() {
                helper::run(launcher, user);
            }
            return;
        }
    }

    // Ask for administrator rights once, before there is a window.
    if !admin::start() {
        return;
    }

    tauri::Builder::default()
        // A second instance would draw a second overlay; focus the first instead.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            admin::hear_others();
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let shared = Arc::new(state::Shared::load(settings_path));
            updater::clean_up();
            // Before anything looks for running games.
            library::rescan(&shared);
            tray::spawn(app.handle().clone(), shared.clone());
            benchmark::set_folder(app.path().app_config_dir()?.join("benchmarks"));
            cheats::refresh_installed(&shared);
            monitor::spawn(app.handle().clone(), shared.clone());
            sensors::spawn(shared.clone());
            app.manage(shared.clone());
            menu::create(app.handle())?;
            // Started by Windows at sign-in, rather than by the user.
            if std::env::args().any(|arg| arg == windows::AUTOSTART_FLAG)
                && shared.preferences().start_minimized
            {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = if shared.preferences().close_to_tray {
                        window.hide()
                    } else {
                        window.minimize()
                    };
                }
            }
            overlay::spawn(app.handle().clone(), shared.clone());
            // For games set up before this was automatic. After the first look
            // at what is running.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                for game in tabesh_core::catalog() {
                    screen::prepare(&handle, game, &shared);
                }
            });
            Ok(())
        })
        // The hidden cheat menu must not keep Tabesh running by itself.
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::CloseRequested { api, .. }
                    if tray::keeps_running(window.app_handle()) =>
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
                tauri::WindowEvent::Destroyed => window.app_handle().exit(0),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            library::add_game,
            benchmark::benchmarks,
            benchmark::benchmark_delete,
            benchmark::benchmark_folder,
            rgb::rgb_profiles,
            rgb::rgb_profile_save,
            rgb::rgb_profile_apply,
            rgb::rgb_profile_delete,
            rgb::rgb_profile_game,
            library::remove_game,
            library::show_hidden,
            library::rescan_games,
            cheats::cheats_view,
            cheats::cheats_enable,
            cheats::cheats_set,
            cheats::cheats_action,
            cheats::cheats_type,
            menu::menu_state,
            menu::menu_open,
            menu::menu_close,
            commands::launch_game,
            commands::set_overlay,
            commands::reset_overlay,
            commands::apply_overlay_to_all,
            commands::preview_overlay,
            commands::set_preferences,
            commands::set_favorite,
            commands::set_autostart,
            admin::restart_elevated,
            backup::export_settings,
            backup::import_settings,
            backup::reset_preferences,
            commands::pick_game_path,
            commands::clear_game_path,
            updater::check_update,
            updater::install_update,
            updater::open_downloads,
            updater::release_notes,
            commands::allow_fps,
            commands::set_page,
            commands::reset_page,
            commands::pick_art,
            commands::clear_art,
            commands::art_url,
            commands::reset_playtime,
            commands::set_fill_screen,
            commands::setup_rtss,
            updater::open_rtss_page,
            updater::open_store,
            cheats::cheat_games,
            rgb::rgb_view,
            rgb::rgb_install,
            rgb::rgb_start,
            rgb::rgb_color,
            rgb::rgb_off,
            rgb::rgb_mode,
            rgb::rgb_resize,
            rgb::rgb_zone,
            rgb::rgb_revive,
            rgb::rgb_effect,
            rgb::rgb_restart,
            rgb::rgb_report,
            clean::ram_view,
            clean::ram_clean,
            clean::temp_scan,
            clean::temp_clean,
            disks::disks_view,
            disks::disks_install,
            disks::disks_read,
            stats::sensors_view,
            stats::fan_set,
            stats::sensors_start,
            stats::sensors_driver,
            specs::specs,
            icon::set_app_icon,
            pads::pads_view,
            pads::pads_input,
            pads::pads_measure,
            pads::pads_emulate,
            pads::pads_rumble,
            pads::pads_light,
            pads::pads_stop,
            pads::pads_driver,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Tabesh")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(shared) = app.try_state::<Arc<state::Shared>>() {
                    shared.flush_playtime();
                }
                tray::remove();
                // Both outlive the process unless cleared.
                fps::stop_session(fps::SESSION);
                rtss::release();
            }
        });
}
