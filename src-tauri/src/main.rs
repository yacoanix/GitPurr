// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Git spawns this executable as GIT_ASKPASS to fetch an account's credentials.
    if gitpurr_lib::askpass_requested() {
        return;
    }
    gitpurr_lib::run()
}
