#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Strandis desktop shell: Tauri v2 runtime over `strandis-core`.
//!
//! The renderer talks to the privileged side exclusively through the async
//! commands registered below and receives core events on `strandis://event`.
//! The window itself is sandboxed by the strict CSP and the minimal capability
//! in `capabilities/default.json`.

mod commands_client;
mod commands_host;
mod commands_settings;
mod commands_update;
mod events;

use std::sync::Arc;

use strandis_core::{Core, CoreConfig};

/// Builds the shared core handle before the Tauri runtime starts.
///
/// Core initialization failure is fatal: the shell never starts in a degraded
/// state with a missing persistence layer or identity store.
fn initialize_core() -> Arc<Core> {
    match Core::with_default_paths(CoreConfig::default()) {
        Ok(core) => Arc::new(core),
        Err(error) => {
            eprintln!("[strandis] failed to initialize core: {error}");
            std::process::exit(1);
        }
    }
}

fn main() {
    let core = initialize_core();
    let bridge_core = Arc::clone(&core);
    let shutdown_core = Arc::clone(&core);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(core)
        .invoke_handler(tauri::generate_handler![
            commands_host::host_get_status,
            commands_host::host_start,
            commands_host::host_stop,
            commands_host::host_set_control,
            commands_host::host_reset_limiter,
            commands_host::host_approve,
            commands_host::host_rotate_password,
            commands_host::network_diagnostics,
            commands_settings::settings_get,
            commands_settings::settings_save,
            commands_settings::settings_set_permanent_password,
            commands_settings::settings_clear_permanent_password,
            commands_settings::hosts_list,
            commands_settings::hosts_save,
            commands_settings::hosts_remove,
            commands_settings::hosts_reset_trust,
            commands_settings::history_list,
            commands_settings::history_clear,
            commands_client::client_get_status,
            commands_client::client_connect,
            commands_client::client_confirm_trust,
            commands_client::client_submit_auth,
            commands_client::client_cancel_connect,
            commands_client::client_disconnect,
            commands_client::client_send_input,
            commands_client::client_configure_stream,
            commands_client::client_subscribe_video,
            commands_update::update_check,
            commands_update::update_install,
        ])
        .setup(move |app| {
            events::spawn_event_bridge(app.handle().clone(), Arc::clone(&bridge_core));
            Ok(())
        });

    match builder.build(tauri::generate_context!()) {
        Ok(app) => {
            app.run(|_handle, _event| {});
            let shutdown = tauri::async_runtime::block_on(shutdown_core.shutdown());
            if let Err(error) = shutdown {
                eprintln!("[strandis] shutdown finished with error: {error}");
            }
        }
        Err(error) => {
            eprintln!("[strandis] failed to start desktop shell: {error}");
            std::process::exit(1);
        }
    }
}
