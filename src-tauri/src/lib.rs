mod commands;
mod error;
mod git;
mod recent;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(git::graph::GraphCache::default())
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
