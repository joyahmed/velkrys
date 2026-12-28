// Where a drive's rename box is drawn, and what it says for a network drive.
import { render } from 'svelte/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { SidebarItem as Item } from '$lib/data/sidebar-sections';
import type { DriveInfo } from '$lib/types/shell';
import { driveRename } from '$lib/state/drive-rename.svelte';
import { pathLocation } from '$lib/utils/location';
import DriveTile from '$lib/components/places/place-view-parts/DriveTile.svelte';
import FolderTile from '$lib/components/places/place-view-parts/FolderTile.svelte';
import SidebarItem from './sidebar-parts/SidebarItem.svelte';

vi.mock('$lib/api/drive', () => ({ renameDrive: vi.fn() }));
vi.mock('$lib/api/shell', () => ({}));

const V: DriveInfo = {
  path: 'V:\\',
  label: 'Zetta',
  totalBytes: null,
  freeBytes: null,
  driveType: 'network',
  canRename: true,
};
const NOTE = 'Name for this PC only';

const row = (key: string, onunpin?: () => void) => {
  const item: Item = {
    key,
    label: 'Zetta',
    tag: 'V:',
    glyph: 'drive',
    color: '#9aa4b2',
    location: pathLocation('V:\\'),
  };
  const noop = () => {};
  return render(SidebarItem, {
    props: {
      item,
      active: false,
      dragover: false,
      expanded: false,
      onselect: noop,
      ontoggle: noop,
      oncontextmenu: noop,
      onunpin,
    },
  }).body;
};
const tile = (caption: string | null = null) =>
  render(DriveTile, {
    props: {
      tile: {
        kind: 'drive',
        key: 'V:\\',
        label: 'Zetta (V:)',
        path: 'V:\\',
        usedFraction: caption === null ? null : 0.5,
        caption,
        critical: false,
      },
      tabindex: 0,
      onopen: () => {},
    },
  }).body;
const pinnedTile = () =>
  render(FolderTile, {
    props: {
      tile: {
        kind: 'folder',
        key: 'pin:V:\\',
        label: 'V:',
        path: 'V:\\',
        glyph: 'folder',
        color: '#ffcc00',
      },
      tabindex: 0,
      onopen: () => {},
    },
  }).body;

describe('the rename box of a drive', () => {
  beforeEach(() => driveRename.cancel());

  it('opens on the one sidebar row that asked', () => {
    driveRename.start(V, 'sidebar', 'net:V:\\');
    expect(row('net:V:\\')).toContain('<input');
    expect(row('V:\\')).not.toContain('<input');
    expect(row('pin:V:\\')).not.toContain('<input');
    expect(tile()).not.toContain('<input');
  });

  it('opens on the This PC tile, and on a drive pinned to Home', () => {
    driveRename.start(V, 'tile');
    expect(tile()).toContain('<input');
    expect(pinnedTile()).not.toContain('<input');
    driveRename.start(V, 'tile', 'pin:V:\\');
    expect(tile()).not.toContain('<input');
    expect(pinnedTile()).toContain('<input');
  });

  it('a network drive says the name is for this PC only, tied to the field', () => {
    driveRename.start(V, 'sidebar', 'V:\\');
    const body = row('V:\\');
    expect(body).toContain(NOTE);
    const id = /aria-describedby="([^"]+)"/.exec(body)?.[1];
    expect(id).toBeTruthy();
    expect(body).toContain(`id="${id}"`);
    expect(body).toContain('placeholder="Share’s own name"');
    // the placeholder must not become the field's name for a screen reader
    expect(body).toContain('aria-label="Drive name"');
  });

  it('a pinned row gives the box the room of its Unpin button, and has it back after', () => {
    expect(row('pin:V:\\', () => {})).toContain('aria-label="Unpin');
    driveRename.start(V, 'sidebar', 'pin:V:\\');
    const body = row('pin:V:\\', () => {});
    expect(body).toContain('<input');
    expect(body).not.toContain('aria-label="Unpin');
    expect(body).not.toContain('w-5 shrink-0');
  });

  it('a network tile hides its size line under the note; a local one keeps it', () => {
    const SIZE = /class="[^"]*\binvisible\b[^"]*"[^>]*>1 TB free/;
    expect(tile('1 TB free')).not.toMatch(SIZE);
    driveRename.start(V, 'tile');
    expect(tile('1 TB free')).toMatch(SIZE);
    driveRename.start({ ...V, driveType: 'fixed' }, 'tile');
    expect(tile('1 TB free')).toContain('1 TB free');
    expect(tile('1 TB free')).not.toMatch(SIZE);
  });

  it('any other drive has no note and no placeholder', () => {
    driveRename.start({ ...V, driveType: 'fixed' }, 'sidebar', 'V:\\');
    const body = row('V:\\');
    expect(body).toContain('<input');
    expect(body).not.toContain(NOTE);
    expect(body).not.toMatch(/aria-describedby|placeholder/);
  });
});
