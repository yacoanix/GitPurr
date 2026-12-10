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

interface DownloadProgress {
  downloaded: number;
  total: number | null;
}

function wrap(update: Update, needsAdmin: boolean): AvailableUpdate {
  return {
    version: update.version,
    notes: update.body ?? null,
    needsAdmin,
    async install(onProgress) {
      if (needsAdmin) {
        // Downloads in Rust and runs the installer with a UAC prompt; the app exits on success.
        const channel = new Channel<DownloadProgress>();
        channel.onmessage = (p) => onProgress(p.downloaded, p.total);
        await invoke<void>("install_update_elevated", { onProgress: channel });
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
  return wrap(update, needsAdmin);
}

export function relaunchApp(): Promise<void> {
  return relaunch();
}
