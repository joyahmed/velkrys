// Clicking a known folder that does not exist (Linux) asks first, then creates and opens it.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { actions } from '$lib/state/actions.svelte';
import { confirm } from '$lib/state/confirm.svelte';
import { places } from '$lib/state/places.svelte';
import { tabs } from '$lib/state/tabs.svelte';
import type { KnownFolder } from '$lib/types/shell';
import { HOME, pathLocation } from '$lib/utils/location';
import { useSidebar } from './use-sidebar.svelte';

const api = vi.hoisted(() => ({
  drives: vi.fn(async () => []),
  knownFolders: vi.fn(async () => []),
  missingKnownFolders: vi.fn(async () => []),
  createKnownFolder: vi.fn(),
  userProfile: vi.fn(async () => '/home/alex'),
  oneDriveRoot: vi.fn(async () => null),
  openTerminal: vi.fn(async () => undefined),
}));
vi.mock('$lib/api/shell', () => api);
vi.mock('$lib/api/fs', () => ({
  readDir: vi.fn(async (path: string) => ({ path, entries: [] })),
  pathKind: vi.fn(async () => 'dir'),
  openPath: vi.fn(async () => undefined),
}));

const music: KnownFolder = { key: 'music', label: 'Music', path: '/home/alex/Musique' };
const row = {
  key: 'music',
  label: 'Music',
  glyph: 'music' as const,
  color: '',
  missing: music,
};

const click = () => {
  const stop = $effect.root(() => useSidebar().select(row));
  stop();
};

describe('useSidebar: a click on a folder that does not exist', () => {
  beforeEach(async () => {
    vi.clearAllMocks();
    api.createKnownFolder.mockResolvedValue(music.path);
    places.missingFolders = [music];
    await tabs.active.navigate(HOME, { replace: true });
  });

  it('asks, naming the folder and its real path, before anything is made', () => {
    click();
    expect(confirm.pending).toMatchObject({
      title: 'Create the Music folder?',
      okLabel: 'Create folder',
      danger: false,
    });
    expect(confirm.pending?.message).toContain('/home/alex/Musique');
    expect(api.createKnownFolder).not.toHaveBeenCalled();
    confirm.answer(false);
  });

  it('No creates nothing and stays where it was', async () => {
    click();
    confirm.answer(false);
    await new Promise((r) => setTimeout(r));
    expect(api.createKnownFolder).not.toHaveBeenCalled();
    expect(tabs.active.location).toEqual(HOME);
  });

  it('Yes creates it and opens it', async () => {
    click();
    confirm.answer(true);
    await vi.waitFor(() => expect(tabs.active.location).toEqual(pathLocation(music.path)));
    expect(api.createKnownFolder).toHaveBeenCalledExactlyOnceWith('music');
  });

  it('a refused create is said, and nothing opens', async () => {
    const notify = vi.spyOn(actions, 'notify');
    api.createKnownFolder.mockRejectedValue('the disk is not mounted');
    click();
    confirm.answer(true);
    await vi.waitFor(() => expect(notify).toHaveBeenCalledWith('the disk is not mounted', 'error'));
    expect(tabs.active.location).toEqual(HOME);
  });
});
