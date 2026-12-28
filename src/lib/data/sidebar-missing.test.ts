// A known folder that does not exist (Linux): its row in Pinned and its right-click menu.
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$lib/api/shell', () => ({
  drives: vi.fn(async () => []),
  knownFolders: vi.fn(async () => []),
  oneDriveRoot: vi.fn(async () => null),
}));
vi.mock('$lib/api/wsl', () => ({ wslDistros: vi.fn(async () => []) }));
vi.mock('$lib/api/window', () => ({ openWindow: vi.fn(async () => {}) }));

import { sidebarMenuFor } from './sidebar-menu';
import { QUICK_ACCESS_KEY, sidebarSections } from './sidebar-sections';
import { places } from '$lib/state/places.svelte';
import { settings } from '$lib/state/settings.svelte';
import type { KnownFolder, KnownFolderKey } from '$lib/types/shell';

const folder = (key: KnownFolderKey): KnownFolder => ({
  key,
  label: key,
  path: `/home/alex/${key}`,
});
const pinned = () => sidebarSections.find((s) => s.key === QUICK_ACCESS_KEY)!.items();
const keys = () => pinned().map((i) => i.key);

describe('a known folder that does not exist', () => {
  beforeEach(() => {
    places.knownFolders = [folder('downloads'), folder('pictures')];
    places.missingFolders = [folder('desktop'), folder('documents'), folder('videos')];
    settings.pins = ['/srv/work'];
    settings.hiddenKnownFolders = [];
    settings.hiddenSidebarKeys = [];
  });

  it('takes its usual place among the others, before the person’s own pins', () => {
    expect(keys()).toEqual([
      'home',
      'desktop',
      'downloads',
      'documents',
      'pictures',
      'videos',
      'pin:/srv/work',
    ]);
  });

  it('carries the folder and no location, so it cannot be opened, lit or dropped on', () => {
    const row = pinned().find((i) => i.key === 'documents')!;
    expect(row.missing).toEqual(folder('documents'));
    expect(row.location).toBeUndefined();
    expect(row).toMatchObject({ pinned: true, knownKey: 'documents', glyph: 'documents' });
    expect(pinned().find((i) => i.key === 'downloads')!.missing).toBeUndefined();
  });

  it('is never drawn twice while the two lists disagree: the real folder wins', () => {
    places.missingFolders = [folder('downloads')];
    expect(keys().filter((k) => k === 'downloads')).toHaveLength(1);
    expect(pinned().find((i) => i.key === 'downloads')!.missing).toBeUndefined();
  });

  it('its menu is Unpin alone, and Unpin hides the row', () => {
    const menu = sidebarMenuFor(
      pinned().find((i) => i.key === 'videos')!,
      {
        openTerminal: vi.fn(),
      },
    );
    const shown = menu.filter((m) => m.visible?.() ?? true);
    expect(shown.map((m) => m.key)).toEqual(['unpin']);
    const [unpin] = shown;
    if (unpin.kind === 'item') void unpin.run();
    expect(settings.hiddenKnownFolders).toEqual(['videos']);
    expect(keys()).not.toContain('videos');
  });
});
