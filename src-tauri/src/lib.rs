//! The SH-201 editor app. For now it hosts the frontend prototypes of Task 18
//! and the commands their benchmark uses.

use tauri::AppHandle;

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
    let result = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            bench_auto,
            bench_report,
            bench_done
        ])
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("the SH-201 editor stopped with an error: {error}");
        std::process::exit(1);
    }
}
