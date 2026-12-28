// Renaming a drive in place (plan 23.7): one box at a time, in the sidebar or on a This PC tile
// (`target` names which), or from the file list through `commitFor`. Same keys as a file: an empty
// or unchanged name makes no call, except that an emptied network drive gets its share's name back. No undo entry (see the plan's Inverses): the label is one
// Rename away, and Ctrl+Z replaying a UAC or password prompt would be a surprise.
import { renameDrive } from '$lib/api/drive';
import { notices } from '$lib/state/notices.svelte';
import { places } from '$lib/state/places.svelte';
import { settings } from '$lib/state/settings.svelte';
import { tabs } from '$lib/state/tabs.svelte';
import type { DriveInfo } from '$lib/types/shell';
import { samePath } from '$lib/utils/path';

export type RenameSurface = 'sidebar' | 'tile';

/** Its name lives on this PC only, and taking it away brings the share's own back. */
const isNetwork = (drive: DriveInfo) => drive.driveType === 'network';

class DriveRenameState {
  /**
   * The drive whose name is being edited, and where its box is drawn. ⚠️ `row` is the key of the
   * one row or tile: a mapped drive is listed under Drives and Network (and can be pinned), and two
   * boxes at once would take the focus from each other, the blur closing both.
   */
  target = $state<{
    path: string;
    surface: RenameSurface;
    row: string;
    network: boolean;
  } | null>(null);
  draft = $state('');
  #label = '';

  /** Whether the open box is the one on this row or tile (`row` is its key). */
  isTarget(row: string, surface: RenameSurface) {
    const t = this.target;
    return t !== null && t.surface === surface && t.row === row;
  }

  start = (drive: DriveInfo, surface: RenameSurface | 'list', row = drive.path) => {
    // the file list edits in its own row box (`actions.startRename`), not here
    if (surface === 'list') return;
    this.target = { path: drive.path, surface, row, network: isNetwork(drive) };
    this.draft = drive.label;
    this.#label = drive.label;
  };

  cancel = () => {
    this.target = null;
  };

  /** Enter or blur in the box. */
  commit = async () => {
    const t = this.target;
    const name = this.draft.trim();
    // cleared first: Enter and the blur it causes must not send the name twice
    this.target = null;
    if (!t || name === this.#label || (name === '' && !t.network)) return;
    await this.#rename(t.path, name);
  };

  /** The file list's rename of a drive row: the name already typed, no box of ours. */
  commitFor = async (drive: DriveInfo, name: string) => {
    const typed = name.trim();
    if (typed === drive.label || (typed === '' && !isNetwork(drive))) return;
    await this.#rename(drive.path, typed);
  };

  #rename = async (path: string, label: string) => {
    try {
      const renamed = await renameDrive(path, label);
      // the mount point can change with the label (macOS): what pointed into the old one follows
      if (!samePath(renamed.path, path)) {
        tabs.retargetPrefix(path, renamed.path);
        settings.retargetPrefix(path, renamed.path);
      }
      await places.retryDrives();
    } catch (e) {
      notices.push({ kind: 'error', message: String(e) });
    }
  };
}

export const driveRename = new DriveRenameState();
