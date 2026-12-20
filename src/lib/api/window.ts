import { getCurrentWindow } from "@tauri-apps/api/window";

/** Shows the main window (created hidden to avoid a blank frame). No-op outside Tauri. */
export async function showAppWindow(): Promise<void> {
  try {
    await getCurrentWindow().show();
  } catch {
    // Plain browser (mock harness, tests): there is no native window.
  }
}
