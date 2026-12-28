<!-- One folder in Home or This PC: coloured glyph, name beside it. -->
<script lang="ts">
  import type { PlaceTile } from '$lib/data/place-tiles';
  import DriveRenameBox from '$lib/components/ui/DriveRenameBox.svelte';
  import Glyph from '$lib/components/ui/Glyph.svelte';
  import { driveRename } from '$lib/state/drive-rename.svelte';

  interface Props {
    tile: Extract<PlaceTile, { kind: 'folder' }>;
    /** 0 for the view's one Tab stop, -1 for the rest (the arrow keys reach them) */
    tabindex: number;
    onopen: () => void;
    /** the sidebar's place menu (`place-tile-menu`) */
    oncontextmenu?: (e: MouseEvent) => void;
  }
  let { tile, tabindex, onopen, oncontextmenu }: Props = $props();

  // a drive pinned to Home is a folder tile, and its menu has Rename too
  const renaming = $derived(driveRename.isTarget(tile.key, 'tile'));
</script>

<div
  class="rounded-card hover:bg-subtle-hover active:bg-subtle-pressed flex w-[200px] items-center gap-3 px-2 py-2"
  role="button"
  {tabindex}
  data-place-tile={tile.key}
  title={tile.path}
  ondblclick={onopen}
  {oncontextmenu}
  onkeydown={(e) => e.key === 'Enter' && onopen()}
>
  <Glyph name={tile.glyph} size={40} color={tile.color} class="h-12 w-12" />
  {#if renaming}<span class="relative flex min-w-0 flex-1"><DriveRenameBox /></span>{:else}<span
      class="min-w-0 flex-1 truncate text-sm leading-4"
      title={tile.label}>{tile.label}</span
    >{/if}
</div>
