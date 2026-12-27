mod backlot;
mod pi_config;
mod pi_rpc;
mod workspace;

use backlot::{BacklotPr, BacklotSnapshot};
use pi_config::{PiConfig, PiTestResult};
use pi_rpc::{HarnessStatus, PiRpcManager, StartRunRequest};
use tauri::{AppHandle, State};
use workspace::{TotaState, WorkspaceSnapshot};

#[tauri::command]
async fn harness_status(manager: State<'_, PiRpcManager>) -> Result<HarnessStatus, String> {
    Ok(manager.status().await)
}

#[tauri::command]
async fn get_pi_config() -> Result<PiConfig, String> {
    Ok(pi_config::get_pi_config().await)
}

#[tauri::command]
async fn save_pi_settings(
    provider: String,
    model: String,
    thinking_level: String,
) -> Result<(), String> {
    pi_config::save_pi_settings(&provider, &model, &thinking_level)
}

#[tauri::command]
async fn save_pi_api_key(provider: String, api_key: String) -> Result<(), String> {
    pi_config::save_pi_api_key(&provider, &api_key)
}

#[tauri::command]
async fn test_pi_connection(
    cwd: String,
    provider: Option<String>,
    model: Option<String>,
    thinking_level: Option<String>,
) -> Result<PiTestResult, String> {
    Ok(pi_config::test_pi_connection(
        &cwd,
        provider.as_deref(),
        model.as_deref(),
        thinking_level.as_deref(),
    )
    .await)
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

#[tauri::command]
async fn load_app_state() -> Result<TotaState, String> {
    Ok(workspace::load_state())
}

#[tauri::command]
async fn save_app_state(state: TotaState) -> Result<(), String> {
    workspace::save_state(&state)
}

#[tauri::command]
async fn inspect_workspace(cwd: String) -> Result<WorkspaceSnapshot, String> {
    Ok(workspace::inspect_workspace(&cwd).await)
}

#[tauri::command]
async fn pick_workspace_folder() -> Result<Option<String>, String> {
    Ok(workspace::pick_folder_macos().await)
}

#[tauri::command]
async fn save_agents_md(cwd: String, content: String) -> Result<(), String> {
    workspace::write_agents_md(&cwd, &content)
}

#[tauri::command]
async fn create_github_pr(
    cwd: String,
    title: String,
    body: String,
    draft: bool,
) -> Result<String, String> {
    workspace::create_github_pr(&cwd, &title, &body, draft).await
}

#[tauri::command]
async fn fetch_backlot_snapshot(
    base_url: String,
    token: String,
) -> Result<BacklotSnapshot, String> {
    Ok(backlot::fetch_snapshot(&base_url, &token).await)
}

#[tauri::command]
async fn post_backlot_slack(
    base_url: String,
    token: String,
    channel: String,
    text: String,
    thread_ts: Option<String>,
) -> Result<String, String> {
    backlot::post_slack_message(&base_url, &token, &channel, &text, thread_ts.as_deref()).await
}

#[tauri::command]
async fn create_backlot_pr(
    base_url: String,
    token: String,
    repo_full_name: String,
    title: String,
    body: String,
    head: String,
    base_branch: String,
) -> Result<BacklotPr, String> {
    backlot::create_backlot_pr(
        &base_url,
        &token,
        &repo_full_name,
        &title,
        &body,
        &head,
        &base_branch,
    )
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(PiRpcManager::default())
        .invoke_handler(tauri::generate_handler![
            harness_status,
            get_pi_config,
            save_pi_settings,
            save_pi_api_key,
            test_pi_connection,
            start_run,
            send_followup,
            stop_run,
            stop_all_runs,
            load_app_state,
            save_app_state,
            inspect_workspace,
            pick_workspace_folder,
            save_agents_md,
            create_github_pr,
            fetch_backlot_snapshot,
            post_backlot_slack,
            create_backlot_pr
        ])
        .run(tauri::generate_context!())
        .expect("error while running Tota");
}
