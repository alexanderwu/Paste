<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";

  interface Props {
    pinned: boolean;
    opacity: number;
    onpin: () => void;
    onmenu: (x: number, y: number) => void;
    onerror: (error: unknown) => void;
  }

  let { pinned, opacity = $bindable(), onpin, onmenu, onerror }: Props = $props();

  const appWindow = getCurrentWindow();
  let maximized = $state(false);

  function updateMaximized() {
    appWindow.isMaximized().then((value) => (maximized = value), onerror);
  }

  onMount(updateMaximized);

  function openMenu(e: MouseEvent & { currentTarget: HTMLElement }) {
    const { left, bottom } = e.currentTarget.getBoundingClientRect();
    onmenu(left, bottom);
  }
</script>

<svelte:window onresize={updateMaximized} />

{#snippet icon(path: string)}
  <svg viewBox="0 0 16 16" aria-hidden="true"><path d={path} /></svg>
{/snippet}

<div class="titlebar" data-tauri-drag-region>
  <button
    class="menu"
    aria-label="Menu"
    aria-haspopup="menu"
    title="Menu"
    onclick={openMenu}
  >
    {@render icon("M4 8h.01M8 8h.01M12 8h.01")}
  </button>
  <!-- The minimum keeps the window visible enough to find again. -->
  <input
    type="range"
    min="20"
    max="100"
    aria-label="Window opacity"
    title="Opacity: {opacity}%"
    bind:value={opacity}
  />
  <button
    class="pin"
    aria-label="Always on top"
    aria-pressed={pinned}
    title="Always on top (Ctrl+P)"
    onclick={onpin}
  >
    {@render icon("M5 2.5h6M6 2.5v5L4 10h8l-2-2.5v-5M8 10v4")}
  </button>
  <button
    aria-label="Minimize"
    title="Minimize"
    onclick={() => appWindow.minimize().catch(onerror)}
  >
    {@render icon("M4 11.5h8")}
  </button>
  <button
    aria-label={maximized ? "Restore" : "Maximize"}
    title={maximized ? "Restore" : "Maximize"}
    onclick={() => appWindow.toggleMaximize().catch(onerror)}
  >
    {@render icon(
      maximized
        ? "M3.5 5.5h7v7h-7zM5.5 5.5v-2h7v7h-2"
        : "M4 4h8v8H4z",
    )}
  </button>
  <button
    class="close"
    aria-label="Close"
    title="Close"
    onclick={() => appWindow.close().catch(onerror)}
  >
    {@render icon("M4 4l8 8M12 4l-8 8")}
  </button>
</div>
