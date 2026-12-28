// What a row for a folder that does not exist renders as: reachable, said aloud, never a drop
// target, and faded no further than still reads.
import { readFileSync } from 'node:fs';
import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import type { SidebarItem as Item } from '$lib/data/sidebar-sections';
import { pathLocation } from '$lib/utils/location';
import SidebarItem from './sidebar-parts/SidebarItem.svelte';

vi.mock('$lib/api/shell', () => ({}));

const music = { key: 'music' as const, label: 'Music', path: '/home/alex/Musique' };
const base: Item = { key: 'music', label: 'Music', glyph: 'music', color: '#ff7eb6' };
const html = (item: Item) =>
  render(SidebarItem, {
    props: {
      item,
      active: false,
      dragover: false,
      expanded: false,
      onselect: () => {},
      ontoggle: () => {},
      oncontextmenu: () => {},
    },
  }).body;
const button = (body: string) => /<button[^>]*>/.exec(body)![0];

describe('the row of a folder that does not exist', () => {
  const missing = html({ ...base, missing: music });
  const real = html({ ...base, location: pathLocation(music.path) });

  it('is a live button in the tab order', () => {
    expect(button(missing)).not.toMatch(/\sdisabled/);
    expect(button(missing)).not.toContain('tabindex');
  });

  it('says it does not exist yet, to the eye and to a screen reader', () => {
    expect(button(missing)).toContain('title="Music — does not exist yet, click to create it"');
    expect(missing).toMatch(/class="sr-only"[^>]*>, does not exist yet</);
    expect(real).not.toContain('does not exist yet');
  });

  it('is not a drop target; the real folder is', () => {
    expect(missing).not.toMatch(/data-drop=/);
    expect(real).toContain('data-drop="/home/alex/Musique"');
  });

  it('is marked and faded; the real folder is not', () => {
    expect(button(missing)).toContain('data-missing="true"');
    expect(missing).toContain('opacity-70');
    expect(real).not.toMatch(/data-missing|opacity-70/);
  });

  it('the faded label keeps 4.5:1 on the sidebar in both themes', () => {
    const css = readFileSync('src/app.css', 'utf8');
    const all = (name: string) =>
      [...css.matchAll(new RegExp(`--color-${name}: #([0-9a-f]{6});`, 'g'))].map((m) =>
        [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16)),
      );
    const luminance = (rgb: number[]) => {
      const [r, g, b] = rgb.map((v) => {
        const c = v / 255;
        return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const texts = all('text');
    const layers = all('layer');
    expect(texts).toHaveLength(2); // light, dark
    expect(layers).toHaveLength(2);
    texts.forEach((text, i) => {
      const faded = text.map((v, c) => v * 0.7 + layers[i][c] * 0.3);
      const [lo, hi] = [luminance(faded), luminance(layers[i])].sort((a, b) => a - b);
      expect((hi + 0.05) / (lo + 0.05)).toBeGreaterThan(4.5);
    });
  });
});

describe('the lines between the sidebar sections', () => {
  it('do not shrink to nothing when the sidebar scrolls', () => {
    const bar = readFileSync('src/lib/components/sidebar/Sidebar.svelte', 'utf8');
    expect(/class="([^"]*)" data-mac="sidebar-sep"/.exec(bar)?.[1]).toContain('shrink-0');
  });
});
