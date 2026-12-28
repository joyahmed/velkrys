<!-- The inline name box: the one text input behind every rename in place (files, drives). It owns the
     look and stops clicks reaching the row; what Enter, Escape and blur do is the caller's hook. -->
<script lang="ts">
  import type { Action } from 'svelte/action';

  interface Props {
    draft: string;
    /** grow with the text instead of filling the row — the horizontal list view's items are narrow */
    wide?: boolean;
    /** under an icon (the tile views): the text is centred, as Explorer's is */
    centered?: boolean;
    /** columns of a box that grows with the text (`wide` only) */
    size?: number;
    /** the field's name for a screen reader */
    label?: string;
    /** a short line floated under the box: the rows it sits in have a fixed height */
    note?: string;
    /** what an empty box means */
    placeholder?: string;
    onkeydown: (e: KeyboardEvent) => void;
    onblur: () => void;
    /** `use:` action run on mount: focus, select, scroll into view */
    focus: Action<HTMLInputElement>;
  }
  let {
    draft = $bindable(),
    wide = false,
    centered = false,
    size = undefined,
    label = undefined,
    note = undefined,
    placeholder = undefined,
    onkeydown,
    onblur,
    focus,
  }: Props = $props();

  const noteId = $props.id();
</script>

<!-- clicks inside the field must not reach the row's select handler; the input owns the keyboard -->
<span class={wide ? 'shrink-0' : 'flex-1'}>
  <input
    class="rounded-control border-accent bg-field h-6 border px-1 text-xs outline-none {wide
      ? ''
      : 'w-full'} {centered ? 'text-center' : ''}"
    type="text"
    autocorrect="off"
    autocapitalize="off"
    autocomplete="off"
    spellcheck="false"
    size={wide ? size : undefined}
    aria-label={label}
    aria-describedby={note ? noteId : undefined}
    {placeholder}
    bind:value={draft}
    onclick={(e) => e.stopPropagation()}
    ondblclick={(e) => e.stopPropagation()}
    {onkeydown}
    {onblur}
    use:focus
  />
  {#if note}
    <!-- hangs under the nearest `relative` parent (the sidebar row, a tile's name line), not under
         the box: in a narrow sidebar the box can be 22px wide. It starts at `--note-left` and moves
         left when 9rem would not fit, so it never pushes the sidebar sideways. The last row's note
         is below the fold until it is scrolled to. -->
    <span
      id={noteId}
      class="rounded-control border-divider bg-flyout text-text-secondary shadow-flyout z-infotip pointer-events-none absolute top-full left-[min(var(--note-left,0px),100%-9rem)] w-max max-w-[max(100%,9rem)] border px-2 py-1 text-left text-xs leading-4"
      {@attach (el) => el.scrollIntoView({ block: 'nearest', inline: 'nearest' })}>{note}</span
    >
  {/if}
</span>
