<script lang="ts">
  import { onMount, tick } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    activate,
    chooseRoot,
    copyPath,
    libraryStatus,
    openInEditor,
    openRoot,
    openSettings,
    preview,
    resetLibrary,
    retry,
    reveal,
    search,
    setPinned,
    showAppMenu,
    showSnippetMenu,
    type LibraryStatus,
    type Results,
    type Snippet,
    type Status,
  } from "./api";
  import Properties from "./Properties.svelte";
  import TitleBar from "./TitleBar.svelte";
  import { type Action, actionFor, keepSelection, moveSelection } from "./shortcuts";
  import { toggleTag } from "./tags";

  let query = $state("");
  let results = $state.raw<Results>();
  let library = $state.raw<LibraryStatus>();
  let revision = $state(0);
  let wantedId = $state<string>();
  let pinned = $state(false);
  let opacity = $state(Number(localStorage.getItem("opacity")) || 100);
  let status = $state.raw<Status>({ text: "" });
  let input: HTMLInputElement;
  let list = $state<HTMLUListElement>();

  let rankedQuery: string | undefined;
  let searching = Promise.resolve();

  const items = $derived(results?.snippets);
  const selectedId = $derived(keepSelection(items ?? [], wantedId));

  let hoveredId = $state<string>();
  let previewText = $state<string | null>(null);
  let propertiesId = $state<string>();
  /** The menu keeps acting on this row, even if the list changes under it. */
  let menuItem: Snippet | undefined;

  const previewed = $derived(
    items?.find((item) => item.id === hoveredId) ??
      items?.find((item) => item.id === selectedId),
  );
  /** Read the file again only when it changes, not after every search. */
  const previewKey = $derived(
    previewed?.kind === "text" ? `${previewed.id}?${previewed.modified}` : "",
  );

  $effect(() => {
    const [id] = previewKey.split("?");
    if (!id) {
      previewText = null;
      return;
    }
    let stale = false;
    preview(id).then(
      (text) => {
        if (!stale) previewText = text;
      },
      () => {
        // The list is about to refresh. Copying reports the error.
        if (!stale) previewText = null;
      },
    );
    return () => (stale = true);
  });

  $effect(() => {
    void revision; // Search again when the library changes.
    let stale = false;
    const rerank = query !== rankedQuery;
    if (rerank) wantedId = hoveredId = undefined; // Select the best match.
    rankedQuery = query;
    searching = search(query, rerank).then(
      (found) => {
        if (!stale) results = found;
      },
      (e) => {
        if (!stale) showError(e);
      },
    );
    return () => (stale = true);
  });

  /**
   * Moves recently used snippets up when the user leaves, so that rows never
   * move under the pointer.
   */
  function onblur() {
    const kept = wantedId;
    search(query, true).then(() => {
      wantedId = kept;
      revision++;
    }, showError);
  }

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
    await listen<Action>("menu-action", (e) => perform(e.payload, menuItem));
    await refresh();
  }

  async function refresh() {
    library = await libraryStatus();
    revision++;
  }

  async function changeRoot() {
    await run(chooseRoot);
    await refresh();
  }

  async function run(action: () => Promise<void>, done = "") {
    try {
      status = { text: "" };
      await action();
      status = { text: done };
    } catch (e) {
      showError(e);
    }
  }

  async function open(item: Snippet) {
    wantedId = item.id;
    const done = item.kind === "other" ? "Showing" : "Copied";
    await run(() => activate(item.id), `${done} “${item.title}”`);
  }

  /** Waits for the current search, so that a quick Enter uses its results. */
  async function selected() {
    await searching;
    return items?.find((item) => item.id === selectedId);
  }

  async function select(step: number) {
    hoveredId = undefined;
    wantedId = moveSelection(items ?? [], selectedId, step);
    await tick();
    list
      ?.querySelector('[aria-current="true"]')
      ?.scrollIntoView({ block: "nearest" });
  }

  function page() {
    const row = list?.querySelector("li");
    if (!list || !row) return 1;
    return Math.max(1, Math.floor(list.clientHeight / row.offsetHeight) - 1);
  }

  function toggle(tag: string) {
    query = toggleTag(query, tag);
    input.focus();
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

  function oncontextmenu(e: MouseEvent) {
    const target = e.target as Element;
    if (propertiesId) return; // Text fields have their own menu.
    const byMouse = e.button === 2;
    if (byMouse && target.matches("input")) return;
    e.preventDefault();
    const row = byMouse
      ? target.closest<HTMLElement>(".row")
      : list?.querySelector<HTMLElement>('.row[aria-current="true"]');
    const item = items?.find((item) => item.id === row?.dataset.id);
    if (!row || !item) return;
    wantedId = item.id;
    menuItem = item;
    const { left, bottom } = row.getBoundingClientRect();
    const [x, y] = byMouse ? [e.clientX, e.clientY] : [left + 10, bottom];
    showSnippetMenu(item.kind === "text", x, y).catch(showError);
  }

  function onkeydown(e: KeyboardEvent) {
    if (propertiesId) return;
    const action = actionFor(e);
    if (!action) return;
    // The key still goes to the search box once it has focus.
    if (action === "type") return input.focus();
    e.preventDefault();
    perform(action);
  }

  async function perform(action: Action, chosen?: Snippet) {
    switch (action) {
      case "focus-search":
        return input.select();
      case "pin":
        return togglePin();
      case "clear":
        query = "";
        return;
      case "up":
        return select(-1);
      case "down":
        return select(1);
      case "page-up":
        return select(-page());
      case "page-down":
        return select(page());
      case "settings":
        return run(openSettings);
      case "choose-root":
        return changeRoot();
      case "open-root":
        return run(openRoot);
    }

    const item = chosen ?? (await selected());
    if (!item) return;
    switch (action) {
      case "activate":
        return open(item);
      case "copy-path":
        return run(
          () => copyPath(item.id),
          `Copied the path of “${item.title}”`,
        );
      case "reveal":
        return run(() => reveal(item.id), `Showing “${item.title}”`);
      case "edit":
        return run(() => openInEditor(item.id), `Editing “${item.title}”`);
      case "properties":
        propertiesId = item.id;
    }
  }
</script>

<svelte:window {onkeydown} {onblur} {oncontextmenu} />

<main style:opacity={opacity / 100}>
  <TitleBar
    {pinned}
    bind:opacity
    onpin={togglePin}
    onmenu={(x, y) => showAppMenu(x, y).catch(showError)}
    onerror={showError}
  />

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
      <button onclick={changeRoot}>Choose folder</button>
    </section>
  {:else if library?.state === "unavailable"}
    <section>
      <p>{library.message}</p>
      <button onclick={() => run(retry)}>Retry</button>
      <button onclick={changeRoot}>Choose folder</button>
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
    {#if results?.chips.length}
      <div class="chips" role="group" aria-label="Tags">
        {#each results.chips as chip (chip.tag)}
          <button aria-pressed={chip.active} onclick={() => toggle(chip.tag)}>
            {chip.tag}
          </button>
        {/each}
      </div>
    {/if}
    <ul
      aria-label="Snippets"
      bind:this={list}
      onpointerleave={() => (hoveredId = undefined)}
    >
      {#each items as item (item.id)}
        <li>
          <button
            class="row"
            tabindex="-1"
            aria-current={item.id === selectedId}
            title={item.path}
            data-id={item.id}
            onpointermove={() => (hoveredId = item.id)}
            onclick={() => open(item)}
          >
            {#if item.kind === "image"}
              <img
                src="http://thumb.localhost/{item.id}?{item.modified}"
                alt=""
                loading="lazy"
              />
            {/if}
            <span class="title">{item.title}</span>
            <span class="detail">
              {item.folder === null
                ? item.tags.join(" · ")
                : item.folder || "top folder"}
            </span>
            <span class="kind">{item.kind === "other" ? "reveal" : item.kind}</span>
          </button>
        </li>
      {:else}
        {#if library?.state === "scanning"}
          <li class="empty">Scanning…</li>
        {:else if items && query.trim()}
          <li class="empty">
            <p>No matches</p>
            <button
              onclick={() => {
                query = "";
                input.focus();
              }}>Clear search</button
            >
          </li>
        {:else if items}
          <li class="empty">
            <p>This folder has no snippets yet.</p>
            <button onclick={() => run(openRoot)}>Open folder</button>
          </li>
        {/if}
      {/each}
      {#if results && results.total > results.snippets.length}
        <li class="empty">
          {results.snippets.length} of {results.total.toLocaleString()}. Keep typing
          to narrow the list.
        </li>
      {/if}
    </ul>
    {#if previewed}
      <pre aria-label="Preview">{previewed.kind === "text"
          ? previewText === "" ? "Empty file" : previewText
          : previewed.path}</pre>
    {/if}
  {/if}

  <p class={["status", { error: status.error }]} role="status">
    {status.text || (library?.state === "ready" ? library.message : "")}
  </p>

  {#if propertiesId}
    <Properties id={propertiesId} onclose={() => (propertiesId = undefined)} />
  {/if}
</main>
