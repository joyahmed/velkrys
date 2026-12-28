// A launch that names a FILE (`velkrys.exe C:\x\a.zip`), first launch and second alike. The
// fake below answers as the Rust side does: `read_dir` refuses a file, and a watched path that
// is no folder comes back as `gone` within a second. That pair is what sent the tab to the
// parent folder with a false "a.zip was moved or deleted".
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { notices } from '$lib/state/notices.svelte';
import { selection } from '$lib/state/selection.svelte';
import { settings } from '$lib/state/settings.svelte';
import { tabs } from '$lib/state/tabs.svelte';
import { watcher } from '$lib/state/watcher.svelte';
import { archiveLocation } from '$lib/utils/archive-location';
import { pathLocation } from '$lib/utils/location';
import { applyLaunch } from './use-shell.svelte';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => null) }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async () => () => {}),
  emit: vi.fn(async () => {}),
}));

const DIR = 'C:\\t';
let files: string[] = [];
let broken: string[] = [];
let opened: string[] = [];

const row = (path: string) => ({
  name: path.slice(path.lastIndexOf('\\') + 1),
  path,
  isDir: false,
  size: 1,
  modifiedMs: null,
  createdMs: null,
  ext: null,
  isHidden: false,
  iconKey: 'ext/zip',
  typeName: 'File',
});

const rust = async (cmd: string, args: Record<string, string>) => {
  const isFile = files.includes(args?.path);
  const isDir = args?.path === DIR || args?.path === `${DIR}\\real.zip`;
  switch (cmd) {
    case 'path_kind':
      return isFile ? 'file' : isDir ? 'dir' : 'missing';
    case 'read_dir':
      if (isDir) return { path: args.path, entries: args.path === DIR ? files.map(row) : [] };
      throw isFile ? 'The directory name is invalid.' : `${args.path} is not there`;
    case 'read_archive_dir':
      if (broken.includes(args.archive)) throw 'Not a zip file';
      return { path: args.archive, entries: [] };
    case 'open_path':
      opened.push(args.path);
      return null;
    default:
      return null;
  }
};

/** The launch as each way in runs it, then the watcher's effect and its existence check. */
const launch = async (way: 'first' | 'second', path: string) => {
  const l = { path, select: null, hidden: false };
  if (way === 'first') await applyLaunch(l);
  else await applyLaunch(l, tabs.openForLaunch(path) ?? tabs.active);
  watcher.sync(tabs.list.map((t) => t.path));
  for (const w of [...watcher.watched]) if (files.includes(w)) watcher.gone(w);
  await new Promise((r) => setTimeout(r, 0));
};
const messages = () => notices.list.map((n) => n.message);

// one name per test: a file handed to its app is remembered for a few seconds
let n = 0;
const file = (name: string) => {
  const path = `${DIR}\\${++n} ${name}`;
  files.push(path);
  return path;
};

beforeEach(() => {
  vi.mocked(invoke).mockImplementation(rust as never);
  files = [];
  broken = [];
  opened = [];
  while (tabs.close() === 'closed');
  tabs.active.location = pathLocation('');
  watcher.sync([]);
  notices.clear();
  selection.clear();
  settings.restoreTabs = false;
  settings.archivesOpenInside = true;
});

describe.each(['first', 'second'] as const)('a %s launch on a file', (way) => {
  it.each([
    'website-backup.zip',
    'আমার ছবি (২).zip',
    'a.7z',
    'a.tar',
    'a.tar.gz',
    'a.TGZ',
    'a.txz',
  ])('opens %s like a folder, with no message', async (name) => {
    const zip = file(name);
    await launch(way, zip);
    expect(tabs.active.location).toEqual(archiveLocation(zip));
    expect(tabs.active.error).toBeNull();
    expect(messages()).toEqual([]);
    expect(opened).toEqual([]);
  });

  it('setting off: shows the zip selected in its folder and opens it with its app', async () => {
    settings.archivesOpenInside = false;
    const zip = file('a.zip');
    await launch(way, zip);
    expect(tabs.active.location).toEqual(pathLocation(DIR));
    expect([...selection.paths]).toEqual([zip]);
    expect(opened).toEqual([zip]);
    expect(messages()).toEqual([]);
  });

  it('any other file is selected in its folder and never started', async () => {
    const exe = file('setup.exe');
    await launch(way, exe);
    expect(tabs.active.location).toEqual(pathLocation(DIR));
    expect([...selection.paths]).toEqual([exe]);
    expect(opened).toEqual([]);
    expect(messages()).toEqual([]);
  });

  it('a zip that cannot be read says why and shows its folder', async () => {
    const zip = file('bad.zip');
    broken.push(zip);
    await launch(way, zip);
    expect(tabs.active.location).toEqual(pathLocation(DIR));
    expect([...selection.paths]).toEqual([zip]);
    expect(messages()).toEqual(['Not a zip file']);
  });

  it('a zip that is not there says so', async () => {
    const zip = `${DIR}\\none.zip`;
    await launch(way, zip);
    expect(tabs.active.location).toEqual(pathLocation(zip));
    expect(tabs.active.error).toBe(`${zip} is not there`);
  });

  it('a real folder named like a zip is still a folder', async () => {
    await launch(way, `${DIR}\\real.zip`);
    expect(tabs.active.location).toEqual(pathLocation(`${DIR}\\real.zip`));
    expect(messages()).toEqual([]);
  });
});

describe('setting off and Velkrys itself is the default app for zip', () => {
  /** Windows starts Velkrys again for every file handed out, `delay` ms later, up to 50 times. */
  const bounce = async (zips: string[], delay: number) => {
    vi.useFakeTimers({ toFake: ['Date'] });
    try {
      settings.archivesOpenInside = false;
      for (const zip of zips) await launch('second', zip);
      for (let back = 0; back < opened.length && back < 50; back++) {
        vi.setSystemTime(Date.now() + delay);
        await launch('second', opened[back]);
      }
    } finally {
      vi.useRealTimers();
    }
  };

  it('one zip is handed over once', async () => {
    const zip = file('loop.zip');
    await bounce([zip], 1_000);
    expect(opened).toEqual([zip]);
    expect([...selection.paths]).toEqual([zip]);
  });

  it('several zips opened together are handed over once each', async () => {
    const zips = [file('one.zip'), file('two.zip'), file('three.zip')];
    await bounce(zips, 1_000);
    expect(opened).toEqual(zips);
  });

  it.each([11_000, 60_000, 300_000])('a slow PC (%i ms per start) still stops', async (delay) => {
    await bounce([file('slow.zip')], delay);
    expect(opened.length).toBeLessThanOrEqual(6);
  });
});

it('the same zip opened again: shown again after 3 seconds, started again after 15', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  try {
    settings.archivesOpenInside = false;
    const zip = file('again.zip');
    await launch('second', zip);
    selection.clear();
    vi.setSystemTime(Date.now() + 3_000);
    await launch('second', zip);
    expect(tabs.active.location).toEqual(pathLocation(DIR));
    expect([...selection.paths]).toEqual([zip]);
    expect(opened).toEqual([zip]);
    expect(messages()).toEqual([]);
    vi.setSystemTime(Date.now() + 12_000);
    await launch('second', zip);
    expect(opened).toEqual([zip, zip]);
  } finally {
    vi.useRealTimers();
  }
});
