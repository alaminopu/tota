mod pi_rpc;

use pi_rpc::{HarnessStatus, PiRpcManager, StartRunRequest};
use tauri::{AppHandle, State};

#[tauri::command]
async fn harness_status(manager: State<'_, PiRpcManager>) -> Result<HarnessStatus, String> {
    Ok(manager.status().await)
}

#[tauri::command]
async fn start_run(
    app: AppHandle,
    manager: State<'_, PiRpcManager>,
    req: StartRunRequest,
) -> Result<(), String> {
    manager.start_run(app, req).await
}

#[tauri::command]
async fn send_followup(
    manager: State<'_, PiRpcManager>,
    run_id: String,
    message: String,
) -> Result<(), String> {
    manager.send_followup(&run_id, &message).await
}

#[tauri::command]
async fn stop_run(manager: State<'_, PiRpcManager>, run_id: String) -> Result<(), String> {
    manager.stop_run(&run_id).await;
    Ok(())
}

#[tauri::command]
async fn stop_all_runs(manager: State<'_, PiRpcManager>) -> Result<(), String> {
    manager.stop_all().await;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(PiRpcManager::default())
        .invoke_handler(tauri::generate_handler![
            harness_status,
            start_run,
            send_followup,
            stop_run,
            stop_all_runs
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tota");
}
