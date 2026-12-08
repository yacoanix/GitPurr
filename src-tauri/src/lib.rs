mod commands;
mod error;
mod git;
mod recent;
mod watcher;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(git::graph::GraphCache::default())
        .manage(watcher::Watchers::default())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::app::app_info,
            commands::repo::open_repository,
            commands::repo::get_recent_repos,
            commands::repo::remove_recent_repo,
            commands::repo::list_refs,
            commands::graph::load_graph,
            commands::graph::get_graph_rows,
            commands::graph::find_commit_row,
            commands::graph::unload_graph,
            commands::diff::get_commit_detail,
            commands::diff::get_file_diff,
            commands::diff::search_commits,
            commands::status::get_status,
            commands::status::get_working_diff,
            commands::status::stage_files,
            commands::status::unstage_files,
            commands::status::stage_all,
            commands::status::unstage_all,
            commands::status::discard_files,
            commands::status::apply_patch_selection,
            commands::commit::commit,
            commands::commit::get_last_commit_message,
            commands::commit::get_commit_template_info,
            commands::watch::watch_repo,
            commands::watch::unwatch_repo,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
