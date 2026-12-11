import { invoke } from "@tauri-apps/api/core";

/** Builds the text block users copy into bug reports (no repository paths). */
export const diagnosticsReport = (locale: string, theme: string, openTabs: number) =>
  invoke<string>("diagnostics_report", { locale, theme, openTabs });

export const openLogFolder = () => invoke<void>("open_log_folder");

export const logFrontendError = (source: string, message: string) =>
  invoke<void>("log_frontend_error", { source, message });
