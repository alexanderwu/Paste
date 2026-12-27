<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    activate,
    chooseRoot,
    libraryStatus,
    openRoot,
    resetLibrary,
    retry,
    search,
    setPinned,
    type LibraryStatus,
    type Snippet,
    type Status,
  } from "./api";
  import TitleBar from "./TitleBar.svelte";
  import { actionFor, keepSelection, moveSelection } from "./shortcuts";

  let query = $state("");
  let items = $state.raw<Snippet[]>();
  let library = $state.raw<LibraryStatus>();
  let revision = $state(0);
  let wantedId = $state<string>();
  let pinned = $state(false);
  let opacity = $state(Number(localStorage.getItem("opacity")) || 100);
  let status = $state.raw<Status>({ text: "" });
  let input: HTMLInputElement;

  const selectedId = $derived(keepSelection(items ?? [], wantedId));

  $effect(() => {
    void revision; // Search again when the library changes.
    let stale = false;
    search(query).then(
      (results) => {
        if (!stale) items = results;
      },
      (e) => {
        if (!stale) showError(e);
      },
    );
    return () => (stale = true);
  });

  $effect(() => localStorage.setItem("opacity", String(opacity)));

  onMount(() => {
    input.focus();
    connect().catch(showError);
    if (localStorage.getItem("pinned") === "true") togglePin();
  });

  async function connect() {
    // Listen before asking, so that no change is missed in between.
    await listen("library-changed", () => revision++);
    await listen<LibraryStatus>("library-status", (e) => (library = e.payload));
    library = await libraryStatus();
    revision++;
  }

  async function run(action: () => Promise<void>) {
    try {
      status = { text: "" };
      await action();
    } catch (e) {
      showError(e);
    }
  }

  async function open(item: Snippet) {
    wantedId = item.id;
    try {
      await activate(item.id);
      const done = item.kind === "other" ? "Showing" : "Copied";
      status = { text: `${done} “${item.title}”` };
    } catch (e) {
      showError(e);
    }
  }

  function showError(e: unknown) {
    status = { text: String(e), error: true };
  }

  async function togglePin() {
    try {
      await setPinned(!pinned);
      pinned = !pinned;
      localStorage.setItem("pinned", String(pinned));
    } catch (e) {
      showError(e);
    }
  }

  function onkeydown(e: KeyboardEvent) {
    const action = actionFor(e);
    if (!action) return;
    e.preventDefault();
    switch (action) {
      case "focus-search":
        return input.select();
      case "pin":
        return togglePin();
      case "clear":
        query = "";
        return;
      case "up":
        wantedId = moveSelection(items ?? [], selectedId, -1);
        return;
      case "down":
        wantedId = moveSelection(items ?? [], selectedId, 1);
        return;
      case "activate": {
        const item = items?.find((item) => item.id === selectedId);
        if (item) open(item);
      }
    }
  }
</script>

<svelte:window {onkeydown} />

<main style:opacity={opacity / 100}>
  <TitleBar {pinned} bind:opacity onpin={togglePin} onerror={showError} />

  <header>
    <input
      type="search"
      placeholder="Search snippets"
      aria-label="Search snippets"
      bind:this={input}
      bind:value={query}
    />
  </header>

  {#if library?.state === "no-root"}
    <section>
      <p>Choose the folder that holds your snippets.</p>
      <button onclick={() => run(chooseRoot)}>Choose folder</button>
    </section>
  {:else if library?.state === "unavailable"}
    <section>
      <p>{library.message}</p>
      <button onclick={() => run(retry)}>Retry</button>
      <button onclick={() => run(chooseRoot)}>Choose folder</button>
    </section>
  {:else if library?.state === "corrupt"}
    <section>
      <p>{library.message}</p>
      <p>Resetting keeps the damaged files, but starts an empty library.</p>
      <button onclick={() => run(resetLibrary)}>Reset library</button>
    </section>
  {:else if library?.state === "error"}
    <section><p>{library.message}</p></section>
  {:else}
    <ul aria-label="Snippets">
      {#each items as item (item.id)}
        <li>
          <button
            class="row"
            tabindex="-1"
            aria-current={item.id === selectedId}
            title={item.path}
            onclick={() => open(item)}
          >
            <span>{item.title}</span>
            <span class="kind">{item.kind === "other" ? "reveal" : item.kind}</span>
          </button>
        </li>
      {:else}
        {#if library?.state === "scanning"}
          <li class="empty">Scanning…</li>
        {:else if items && query.trim()}
          <li class="empty">No matches</li>
        {:else if items}
          <li class="empty">
            <p>This folder has no snippets yet.</p>
            <button onclick={() => run(openRoot)}>Open folder</button>
          </li>
        {/if}
      {/each}
    </ul>
  {/if}

  <p class={["status", { error: status.error }]} role="status">
    {status.text || (library?.state === "ready" ? library.message : "")}
  </p>
</main>
