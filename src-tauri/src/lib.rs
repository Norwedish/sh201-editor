//! The SH-201 editor app: the connection to the synth (Task 19), and the
//! commands the knob prototype's benchmark uses (Task 18).

mod audio;
mod backup;
mod commands;
mod emulator;
mod guide;
mod history;
mod library;
mod params;
mod pattern;
mod session;
mod setup;

use tauri::{AppHandle, Emitter, Manager, RunEvent};

/// Whether the app was started for an automatic benchmark run, with the
/// environment variable `SH201_BENCH=auto`.
#[tauri::command]
fn bench_auto() -> bool {
    std::env::var("SH201_BENCH").is_ok_and(|value| value == "auto")
}

/// Prints one benchmark result on standard output.
#[tauri::command]
fn bench_report(line: String) {
    println!("BENCH {line}");
}

/// Ends an automatic benchmark run.
#[tauri::command]
fn bench_done(app: AppHandle) {
    app.exit(0);
}

pub fn run() {
    let built = tauri::Builder::default()
        // The Open dialog of a restore from any .syx file (Task 23).
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            bench_auto,
            bench_report,
            bench_done,
            commands::connection_options,
            commands::connect,
            commands::disconnect,
            commands::connection_status,
            commands::unplug_emulator,
            commands::set_param,
            commands::set_patch_name,
            commands::choose_patch,
            commands::write_patch,
            commands::user_patch_name,
            commands::patch_info,
            commands::list_backups,
            commands::back_up,
            commands::backup_contents,
            commands::restore,
            commands::open_backups_folder,
            commands::library_list,
            commands::library_import,
            commands::library_export,
            commands::library_rename,
            commands::library_set_tags,
            commands::library_save_current,
            commands::library_read_user_slots,
            commands::library_audition,
            commands::library_send,
            commands::library_delete,
            commands::open_library_folder,
            commands::random_sections,
            commands::random_patch,
            commands::vary_patch,
            commands::morph_begin,
            commands::morph_to,
            commands::morph_end,
            commands::random_undo,
            commands::random_redo,
            commands::random_history,
            commands::pattern_set,
            commands::pattern_tool,
            commands::pattern_undo,
            commands::pattern_redo,
            commands::pattern_history,
            commands::audio_status,
            commands::audio_devices,
            commands::audio_output,
            commands::audio_level,
            commands::audio_input,
            commands::audio_input_level,
            commands::audio_record,
            commands::audio_stop_recording,
            commands::open_recordings_folder,
            commands::param_info,
            commands::block_info,
            commands::patch_values,
            commands::emulator_panel_change,
            commands::emulator_choose_patch,
            commands::emulator_value,
            commands::emulator_ignore_system,
            commands::emulator_user_patch_name,
            commands::emulator_name_user_patch,
            guide::open_guide,
            setup::set_up_usb,
            setup::usb_access,
            setup::undo_usb_setup,
        ])
        .build(tauri::generate_context!());
    let app = match built {
        Ok(app) => app,
        Err(error) => {
            eprintln!("the SH-201 editor could not start: {error}");
            std::process::exit(1);
        }
    };
    // Managed between building and running: the windows open only when the
    // app runs, so no command can come before the connection exists.
    let statuses = app.handle().clone();
    let patches = app.handle().clone();
    let sound = app.handle().clone();
    // Emitting fails only while the app shuts down.
    app.manage(commands::Connection::new(
        move |update| {
            let _ignored = statuses.emit(commands::STATUS_EVENT, update);
        },
        move |update| {
            let _ignored = patches.emit(commands::PATCH_EVENT, update);
        },
        move |update| {
            let _ignored = sound.emit(audio::AUDIO_EVENT, update);
        },
    ));
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            // Ends the sound and any recording neatly.
            app.state::<commands::Connection>().audio().detach();
        }
    });
}
