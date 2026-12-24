mod ai;
mod commands;
mod diag;
mod error;
mod git;
mod install;
mod integrations;
mod launch;
mod recent;
mod watcher;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Reads only: skip re-hashing every object libgit2 loads (about a fifth of the time of a
    // full history walk). Writes go through the git CLI, which keeps its own checks.
    git2::opts::strict_hash_verification(false);
    diag::install_panic_hook();

    let builder = tauri::Builder::default();

    // A second launch forwards its paths to the running instance and exits.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
        use tauri::{Emitter, Manager};
        let paths = launch::resolve_paths(args.iter().skip(1), std::path::Path::new(&cwd));
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        let _ = app.emit("app://open-paths", paths);
    }));

    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    builder
        .manage(launch::LaunchPaths(std::sync::Mutex::new(
            launch::from_env(),
        )))
        .manage(git::graph::GraphCache::default())
        .manage(watcher::Watchers::default())
        .manage(commands::clone::CloneJobs::default())
        .manage(commands::ai::AiJobs::default())
        .manage(commands::remote::NetJobs::default())
        .manage(integrations::oauth::OAuthSessions::default())
        .setup(|app| {
            use tauri::Manager;
            if let Ok(dir) = app.path().app_log_dir() {
                diag::init(dir);
            }
            if let Ok(dir) = app.path().app_config_dir() {
                git::locate::init(dir.clone());
                integrations::store::init(dir);
            }
            commands::diagnostics::log_startup();
            // The window starts hidden and the frontend shows it once the splash is painted;
            // this makes sure it can never stay invisible if that call never arrives.
            if let Some(window) = app.get_webview_window("main") {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    if !window.is_visible().unwrap_or(true) {
                        let _ = window.show();
                    }
                });
            }
            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::app::app_info,
            commands::diagnostics::diagnostics_report,
            commands::diagnostics::open_log_folder,
            commands::diagnostics::log_frontend_error,
            commands::updater::update_needs_elevation,
            commands::updater::update_uses_backend,
            commands::updater::install_update,
            commands::updater::find_other_installs,
            commands::updater::uninstall_other_install,
            commands::system::git_version,
            commands::system::git_identity,
            commands::system::git_check,
            commands::system::git_recheck,
            commands::system::set_git_path,
            commands::system::git_install_plan,
            commands::system::git_install,
            commands::system::set_git_identity,
            commands::system::set_repo_identity,
            commands::system::clear_repo_identity,
            commands::clone::clone_repository,
            commands::clone::cancel_clone,
            commands::ai::ai_detect_providers,
            commands::ai::ai_generate_commit_message,
            commands::ai::ai_cancel,
            commands::clone::init_repository,
            commands::clone::list_init_templates,
            commands::clone::default_branch_name,
            commands::graph::resolve_commit,
            commands::system::reveal_in_explorer,
            commands::system::open_in_terminal,
            launch::get_launch_paths,
            commands::repo::open_repository,
            commands::repo::get_recent_repos,
            commands::repo::remove_recent_repo,
            commands::repo::list_refs,
            commands::graph::load_graph,
            commands::graph::load_graph_preview,
            commands::graph::get_graph_rows,
            commands::graph::find_commit_row,
            commands::graph::unload_graph,
            commands::diff::get_commit_detail,
            commands::diff::get_file_diff,
            commands::diff::get_compare_detail,
            commands::diff::get_compare_file_diff,
            commands::history::get_file_history,
            commands::history::get_blame,
            commands::history::list_repo_files,
            commands::diff::search_commits,
            commands::status::get_status,
            commands::status::get_working_diff,
            commands::status::stage_files,
            commands::status::unstage_files,
            commands::status::stage_all,
            commands::status::unstage_all,
            commands::status::discard_files,
            commands::status::apply_patch_selection,
            commands::status::remove_index_lock,
            commands::commit::commit,
            commands::commit::get_last_commit_message,
            commands::commit::get_commit_template_info,
            commands::ops::checkout_branch,
            commands::ops::checkout_remote_branch,
            commands::ops::checkout_commit,
            commands::ops::create_branch,
            commands::ops::rename_branch,
            commands::ops::delete_branch,
            commands::ops::list_cleanup_candidates,
            commands::ops::delete_branches,
            commands::ops::delete_remote_branch,
            commands::ops::set_upstream,
            commands::ops::create_tag,
            commands::ops::delete_tag,
            commands::ops::get_tag_details,
            commands::ops::add_to_gitignore,
            commands::remote::push_tag,
            commands::remote::push_all_tags,
            commands::remote::delete_remote_tag,
            commands::stash::get_stash_untracked,
            commands::stash::get_stash_untracked_diff,
            commands::submodule::list_submodules,
            commands::submodule::init_update_submodule,
            commands::submodule::update_submodule,
            commands::submodule::get_submodule_workdir,
            commands::worktree::list_worktrees,
            commands::worktree::add_worktree,
            commands::worktree::remove_worktree,
            commands::worktree::prune_worktrees,
            commands::ops::cherry_pick,
            commands::ops::revert,
            commands::ops::reset,
            commands::ops::merge,
            commands::ops::rebase,
            commands::ops::get_operation_state,
            commands::ops::get_rebase_plan,
            commands::ops::rebase_interactive,
            commands::ops::quick_rewrite,
            commands::ops::get_rewrite_scope,
            commands::ops::get_undo_info,
            commands::ops::undo_last,
            commands::ops::redo_last,
            commands::ops::continue_operation,
            commands::ops::abort_operation,
            commands::ops::skip_operation,
            commands::ops::mark_resolved,
            commands::ops::resolve_with,
            commands::ops::get_conflict_versions,
            commands::ops::save_conflict_resolution,
            commands::ops::validate_branch_name,
            commands::ops::validate_tag_name,
            commands::remote::cancel_operation,
            commands::remote::fetch,
            commands::remote::pull,
            commands::remote::push,
            commands::remote::list_remotes,
            commands::remote::add_remote,
            commands::remote::remove_remote,
            commands::remote::rename_remote,
            commands::remote::set_remote_url,
            commands::stash::stash_save,
            commands::stash::discard_all_changes,
            commands::stash::stash_apply,
            commands::stash::stash_pop,
            commands::stash::stash_drop,
            commands::stash::stash_branch,
            commands::watch::watch_repo,
            commands::watch::unwatch_repo,
            commands::integrations::list_accounts,
            commands::integrations::add_account,
            commands::integrations::remove_account,
            commands::integrations::set_default_account,
            commands::integrations::set_use_for_git,
            commands::identity::account_emails,
            commands::identity::set_account_identity,
            commands::identity::repo_identity_status,
            commands::identity::repo_account,
            commands::identity::set_repo_account,
            commands::identity::fill_missing_identities,
            commands::integrations::list_account_repos,
            commands::integrations::list_account_namespaces,
            commands::integrations::create_account_repo,
            commands::browser::default_clone_folder,
            commands::browser::ensure_directory,
            commands::browser::list_local_clones,
            commands::integrations::account_token_url,
            commands::integrations::oauth_available,
            commands::integrations::oauth_start,
            commands::integrations::oauth_complete,
            commands::integrations::oauth_cancel,
            commands::pullrequest::repo_hosting_info,
            commands::pullrequest::list_pull_requests,
            commands::pullrequest::create_pull_request,
            commands::pullrequest::hosting_default_branch,
            commands::pullrequest::checkout_pull_request,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Runs the askpass mode when git started this executable as `GIT_ASKPASS`; returns whether it did.
pub fn askpass_requested() -> bool {
    integrations::askpass::run_if_requested()
}
