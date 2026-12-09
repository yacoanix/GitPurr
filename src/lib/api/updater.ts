import { check, type DownloadEvent, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

/** An update found on the feed, ready to download. */
export interface AvailableUpdate {
  version: string;
  notes: string | null;
  /** Downloads and installs it, reporting `{ downloaded, total }` bytes (total may be unknown). */
  install(onProgress: (downloaded: number, total: number | null) => void): Promise<void>;
}

function wrap(update: Update): AvailableUpdate {
  return {
    version: update.version,
    notes: update.body ?? null,
    async install(onProgress) {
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
  return update ? wrap(update) : null;
}

export function relaunchApp(): Promise<void> {
  return relaunch();
}
