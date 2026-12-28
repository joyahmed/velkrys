// Where a launch's path lands (`velkrys.exe <path>`). A folder is listed; a FILE never is: put in
// a tab as if it were a folder, it fails to list, and the watcher then finds "no folder there"
// and reports it as moved or deleted.
import { openPath, pathKind } from '$lib/api/fs';
import { settings } from '$lib/state/settings.svelte';
import type { Location } from '$lib/types/location';
import { archiveLocation, isBrowsableArchive } from '$lib/utils/archive-location';
import { parentLocation, parseLocation, pathLocation } from '$lib/utils/location';

export interface LaunchPlace {
  to: Location;
  /** the file to select once `to` is listed */
  select: string | null;
  /** the file goes to its default app as well */
  openWithApp: boolean;
}

/** A file shown the way "Show in folder" shows it: its folder, with the file selected. */
export const besideFile = (path: string, openWithApp = false): LaunchPlace => ({
  to: parentLocation(pathLocation(path)) ?? pathLocation(path),
  select: path,
  openWithApp,
});

/**
 * An archive does what a double-click on it does: with "Open archives inside Velkrys" on it opens
 * like a folder, off it goes to its app. Any other file is only shown, never started: a launch
 * argument is not a click on that file. A missing path stays as it is, so its tab says so.
 */
export const launchPlace = async (path: string): Promise<LaunchPlace> => {
  const to = parseLocation(path);
  const asIs: LaunchPlace = { to, select: null, openWithApp: false };
  if (to.kind !== 'path' || !to.path) return asIs;
  if ((await pathKind(to.path).catch(() => 'dir' as const)) !== 'file') return asIs;
  if (!isBrowsableArchive(to.path)) return besideFile(to.path);
  return settings.archivesOpenInside
    ? { ...asIs, to: archiveLocation(to.path) }
    : besideFile(to.path, true);
};

/** The same file coming back this soon after it was handed out is our own hand-over. */
const HANDED_OVER_MS = 10_000;
/** Not handed out for this long: the next launch of it is a fresh one. */
const FRESH_AFTER_MS = 600_000;
const handedOver = new Map<string, { at: number; wait: number }>();

/**
 * Hand a launched file to its default app. ⛔ That app can be Velkrys itself ("Open with >
 * Always"): Windows then launches us with the same file again, and without this check each launch
 * would start the next one, for ever. Kept per file, since several can be opened at once, and the
 * wait doubles each time, so a PC slower than the first wait still stops after a few starts.
 */
export const openLaunchedFile = async (path: string): Promise<void> => {
  const now = Date.now();
  const last = handedOver.get(path);
  const gap = last ? now - last.at : Infinity;
  if (last && gap < last.wait) return;
  const wait = last && gap < FRESH_AFTER_MS ? last.wait * 2 : HANDED_OVER_MS;
  handedOver.set(path, { at: now, wait });
  await openPath(path);
};
