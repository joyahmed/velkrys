// Linux only: the folders the system names but that do not exist (Pinned shows them faded), and
// making one. Windows and macOS never ask.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { KnownFolder } from '$lib/types/shell';

const api = vi.hoisted(() => ({
  drives: vi.fn(async () => []),
  oneDriveRoot: vi.fn(async () => null),
  knownFolders: vi.fn(),
  missingKnownFolders: vi.fn(),
  createKnownFolder: vi.fn(),
}));
vi.mock('$lib/api/shell', () => api);
vi.mock('$lib/api/log', () => ({ logError: vi.fn() }));

import { places } from './places.svelte';

const music: KnownFolder = { key: 'music', label: 'Music', path: '/home/alex/Musique' };
const videos: KnownFolder = { key: 'videos', label: 'Videos', path: '/home/alex/Videos' };
const runOn = (os: string) =>
  vi.stubGlobal('window', { __VELKRYS_PLATFORM__: { os, thisPcLabel: 'This Computer' } });

describe('places: the known folders that do not exist', () => {
  beforeEach(() => {
    runOn('linux');
    vi.clearAllMocks();
    api.knownFolders.mockResolvedValue([]);
    api.missingKnownFolders.mockResolvedValue([music]);
    api.createKnownFolder.mockResolvedValue(music.path);
    places.missingFolders = [];
    places.knownFolders = [];
    places.loaded = false;
  });
  afterEach(() => vi.unstubAllGlobals());

  it('lists them on Linux, and looking creates nothing', async () => {
    await places.reload();
    expect(places.missingFolders).toEqual([music]);
    expect(api.createKnownFolder).not.toHaveBeenCalled();
  });

  it.each(['windows', 'macos'])('never asks on %s', async (os) => {
    runOn(os);
    await places.reload();
    await places.retryFolders();
    expect(api.missingKnownFolders).not.toHaveBeenCalled();
    expect(places.missingFolders).toEqual([]);
  });

  it('a failed ask lists none and does not touch `loaded` or the folders error', async () => {
    api.missingKnownFolders.mockRejectedValue(new Error('no'));
    await places.reload();
    expect(places.missingFolders).toEqual([]);
    expect(places.loaded).toBe(true);
    expect(places.foldersError).toBeNull();
  });

  it('an older answer does not overwrite a newer one', async () => {
    let late!: (f: KnownFolder[]) => void;
    api.missingKnownFolders.mockReturnValueOnce(new Promise((r) => (late = r)));
    const first = places.reload();
    api.missingKnownFolders.mockResolvedValueOnce([videos]);
    await places.reload();
    late([music]);
    await first;
    expect(places.missingFolders).toEqual([videos]);
  });

  it('creates by key, asks for both lists again and answers the path', async () => {
    places.missingFolders = [music];
    api.knownFolders.mockResolvedValue([music]);
    api.missingKnownFolders.mockResolvedValue([]);
    expect(await places.createFolder(music)).toBe('/home/alex/Musique');
    expect(api.createKnownFolder).toHaveBeenCalledWith('music');
    expect(places.knownFolders).toEqual([music]);
    expect(places.missingFolders).toEqual([]);
  });

  it('a refused create rejects and leaves the row', async () => {
    places.missingFolders = [music];
    api.createKnownFolder.mockRejectedValue(new Error('the disk is not mounted'));
    await expect(places.createFolder(music)).rejects.toThrow('not mounted');
    expect(places.missingFolders).toEqual([music]);
  });
});
