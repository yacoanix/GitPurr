import { check, type DownloadEvent, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { Channel, invoke } from "@tauri-apps/api/core";

/** An update found on the feed, ready to download. */
export interface AvailableUpdate {
  version: string;
  notes: string | null;
  /** Windows install in a folder the user cannot write to: the installer asks for admin rights. */
  needsAdmin: boolean;
  /** Downloads and installs it, reporting `{ downloaded, total }` bytes (total may be unknown). */
  install(onProgress: (downloaded: number, total: number | null) => void): Promise<void>;
}

/** Windows only: the install folder is not writable by the current user. */
const updateNeedsElevation = () => invoke<boolean>("update_needs_elevation");

/** Windows: the backend installs the update over the running copy instead of the plugin. */
const updateUsesBackend = () => invoke<boolean>("update_uses_backend");

/** How an install is registered: per user (HKCU) or per machine (HKLM). */
export type InstallMode = "currentUser" | "allUsers";

/** Another GitPurr install found on this machine. */
export interface OtherInstall {
  path: string;
  version: string | null;
  mode: InstallMode;
}

/** Other GitPurr installs besides the running one (Windows; empty elsewhere). */
export const findOtherInstalls = () => invoke<OtherInstall[]>("find_other_installs");

/** Runs the uninstaller of the other install at `path` (asks for permission if needed). */
export const uninstallOtherInstall = (path: string) =>
  invoke<void>("uninstall_other_install", { path });

interface DownloadProgress {
  downloaded: number;
  total: number | null;
}

function wrap(update: Update, needsAdmin: boolean, viaBackend: boolean): AvailableUpdate {
  return {
    version: update.version,
    notes: update.body ?? null,
    needsAdmin,
    async install(onProgress) {
      if (viaBackend) {
        // Downloads in Rust and runs the installer over the running install (same folder and
        // mode, with a UAC prompt when needed); the app exits on success.
        const channel = new Channel<DownloadProgress>();
        channel.onmessage = (p) => onProgress(p.downloaded, p.total);
        await invoke<void>("install_update", { onProgress: channel });
        return;
      }
      let downloaded = 0;
      let total: number | null = null;
      await update.downloadAndInstall((event: DownloadEvent) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? null;
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          onProgress(downloaded, total);
        }
      });
    },
  };
}

/** Asks the update feed for a newer version; `null` when up to date. */
export async function checkForUpdate(): Promise<AvailableUpdate | null> {
  const update = await check();
  if (!update) return null;
  const needsAdmin = await updateNeedsElevation().catch(() => false);
  const viaBackend = await updateUsesBackend().catch(() => false);
  return wrap(update, needsAdmin, viaBackend);
}

export function relaunchApp(): Promise<void> {
  return relaunch();
}
