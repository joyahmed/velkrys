import { afterEach, describe, expect, it, vi } from 'vitest';
import type { MenuItem } from '$lib/hooks/use-menu.svelte';
import type { ShellMenuItem } from '$lib/types/shell-verbs';
import {
  SHELL_DEADLINE_MS,
  SHELL_SLOT,
  fillSlot,
  lateRow,
  loadingRow,
  shellRows,
  tidyDividers,
  withDeadline,
} from '$lib/data/shell-menu';

const node = (label: string, id: number, extra: Partial<ShellMenuItem> = {}): ShellMenuItem => ({
  id,
  label,
  verb: null,
  enabled: true,
  separator: false,
  children: [],
  iconKey: null,
  ...extra,
});
const sep = (): ShellMenuItem => node('', 0, { separator: true });
const velkrysItem = (label: string): MenuItem => ({
  kind: 'item',
  key: label,
  label,
  run: () => 0,
});
const labels = (items: MenuItem[]) => items.map((i) => (i.kind === 'divider' ? '---' : i.label));

const velkrys: MenuItem[] = [
  velkrysItem('Open'),
  {
    kind: 'submenu',
    key: 'open-with',
    label: 'Open with',
    items: [velkrysItem('Choose another app…')],
  },
  velkrysItem('Open in Terminal'),
  velkrysItem('Open with Code'),
  { kind: 'divider', key: 'd-shell' },
  loadingRow(),
];

describe('shellRows', () => {
  it('drops the verbs Velkrys already does and rows Velkrys already shows', () => {
    const tree = [
      node('Open', 1, { verb: 'open' }),
      node('Open with Code', 2, { verb: '{1c6d}' }),
      node('Edit in Notepad', 3, { iconKey: 'menu/ab' }),
      node('Open with', 0, { children: [node('Notepad', 4)] }),
      sep(),
      node('Cut', 5, { verb: 'cut' }),
      node('Copy', 6, { verb: 'copy' }),
      sep(),
      node('Copy as path', 7, { verb: 'copyaspath' }),
      node('Share', 8, { verb: 'windows.modernshare' }),
      sep(),
      node('Properties', 9, { verb: 'properties' }),
    ];
    const rows = shellRows(tree, velkrys, () => 0);
    expect(labels(rows)).toEqual(['Edit in Notepad', '---', 'Share']);
    const edit = rows[0];
    expect(edit.kind === 'item' && edit.iconSrc).toContain('menu/ab');
  });

  it("drops the shell's Eject: Velkrys's own row runs the drive eject", () => {
    const rows = shellRows(
      [node('Eject', 1, { verb: 'eject' }), node('Share', 2)],
      velkrys,
      () => 0,
    );
    expect(labels(rows)).toEqual(['Share']);
  });

  it("drops the shell's Quick access pin: it pins in File Explorer, not in Velkrys", () => {
    const rows = shellRows(
      [
        node('Pin to Quick access', 1, { verb: 'pintohome' }),
        node('Unpin from Quick access', 2, { verb: 'unpinfromhome' }),
        node('Pin to Start', 3, { verb: 'pintostartscreen' }),
      ],
      [],
      () => undefined,
    );
    expect(rows.map((r) => (r.kind === 'divider' ? '' : r.label))).toEqual(['Pin to Start']);
  });

  it('keeps submenus, maps ids to run, and drops a submenu its filtering emptied', async () => {
    const run = vi.fn();
    const tree = [
      node('Send to', 0, {
        children: [node('Desktop (create shortcut)', 30), node('Mail recipient', 34)],
      }),
      node('Pointless', 0, { children: [node('Delete', 18, { verb: 'delete' })] }),
      node('Scan', 40, { enabled: false }),
    ];
    const rows = shellRows(tree, velkrys, run);
    expect(labels(rows)).toEqual(['Send to', 'Scan']);
    const send = rows[0];
    if (send.kind !== 'submenu') throw new Error('Send to is a submenu');
    expect(labels(send.items)).toEqual(['Desktop (create shortcut)', 'Mail recipient']);
    const mail = send.items[1];
    if (mail.kind === 'item') await mail.run();
    expect(run).toHaveBeenCalledWith(34);
    const scan = rows[1];
    expect(scan.kind === 'item' && scan.enabled?.()).toBe(false);
  });

  it('gives every row a key unique across levels', () => {
    const tree = [node('A', 0, { children: [node('x', 1), node('y', 2)] }), node('B', 3)];
    const keys: string[] = [];
    const walk = (items: MenuItem[]) =>
      items.forEach((i) => {
        keys.push(i.key);
        if (i.kind === 'submenu') walk(i.items);
      });
    walk(shellRows(tree, [], () => 0));
    expect(new Set(keys).size).toBe(keys.length);
  });
});

describe('fillSlot', () => {
  it('replaces the Loading row with the rows, in place', () => {
    const filled = fillSlot(velkrys, [velkrysItem('Share'), velkrysItem('Send to')]);
    expect(labels(filled).slice(-3)).toEqual(['---', 'Share', 'Send to']);
    expect(filled.some((i) => i.key === SHELL_SLOT)).toBe(false);
  });

  it('drops the slot and its divider when the shell had nothing new', () => {
    expect(labels(fillSlot(velkrys, [])).at(-1)).toBe('Open with Code');
  });

  it('shows the late note in the same slot', () => {
    expect(labels(fillSlot(velkrys, [lateRow()])).at(-1)).toBe('Windows items took too long');
  });

  it('leaves a menu without a slot alone', () => {
    const plain = [velkrysItem('Refresh')];
    expect(fillSlot(plain, [velkrysItem('Share')])).toBe(plain);
  });
});

describe('tidyDividers', () => {
  it('drops leading, trailing and doubled dividers', () => {
    const d = (key: string): MenuItem => ({ kind: 'divider', key });
    expect(
      labels(tidyDividers([d('a'), velkrysItem('x'), d('b'), d('c'), velkrysItem('y'), d('e')])),
    ).toEqual(['x', '---', 'y']);
  });
});

describe('withDeadline', () => {
  afterEach(() => vi.useRealTimers());

  it('passes an answer that beats the deadline', async () => {
    vi.useFakeTimers();
    const got = withDeadline(Promise.resolve(7), SHELL_DEADLINE_MS);
    await vi.advanceTimersByTimeAsync(0);
    expect(await got).toEqual({ kind: 'ok', value: 7 });
  });

  it('calls a slow answer late and never delivers it', async () => {
    vi.useFakeTimers();
    let resolve: (v: number) => void = () => undefined;
    const slow = new Promise<number>((r) => (resolve = r));
    const got = withDeadline(slow, SHELL_DEADLINE_MS);
    await vi.advanceTimersByTimeAsync(SHELL_DEADLINE_MS);
    resolve(7);
    expect(await got).toEqual({ kind: 'late' });
  });

  it('reports a refusal as an error, not as late', async () => {
    const got = await withDeadline(Promise.reject(new Error('virtual folder')), 1000);
    expect(got.kind).toBe('error');
  });
});
