<script lang="ts">
  import { onMount, tick } from "svelte";
  import { getProperties, setMetadata, type Properties } from "./api";

  interface Props {
    id: string;
    onclose: () => void;
  }

  let { id, onclose }: Props = $props();

  let dialog: HTMLDialogElement;
  let titleInput = $state<HTMLInputElement>();
  let properties = $state.raw<Properties>();
  let title = $state("");
  let tags = $state("");
  let error = $state("");

  onMount(async () => {
    dialog.showModal();
    try {
      properties = await getProperties(id);
      title = properties.title;
      tags = properties.tags.join(", ");
      await tick();
      titleInput?.focus();
    } catch (e) {
      error = String(e);
    }
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    try {
      await setMetadata(id, title, tags.split(","));
      dialog.close();
    } catch (e) {
      error = String(e);
    }
  }

  const date = (seconds: number | null) =>
    seconds === null ? "Never" : new Date(seconds * 1000).toLocaleString();

  const size = (bytes: number) =>
    bytes < 1024
      ? `${bytes} bytes`
      : bytes < 1024 ** 2
        ? `${(bytes / 1024).toFixed(1)} KB`
        : `${(bytes / 1024 ** 2).toFixed(1)} MB`;
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="properties">
  <!-- The title bar is out of reach while the dialog is open. -->
  <h2 id="properties" data-tauri-drag-region>Properties</h2>
  <form onsubmit={save}>
    {#if properties}
      <label>
        Title
        <input
          type="text"
          bind:this={titleInput}
          placeholder={properties.fileTitle}
          bind:value={title}
        />
      </label>
      <label>
        Your tags, separated by commas
        <input type="text" bind:value={tags} />
      </label>
      <dl>
        <dt>Folder tags</dt>
        <dd>{properties.folderTags.join(", ") || "None"}</dd>
        <dt>Path</dt>
        <dd>{properties.path}</dd>
        <dt>Kind</dt>
        <dd>{properties.kind}, {size(properties.size)}</dd>
        <dt>Modified</dt>
        <dd>{date(properties.modified)}</dd>
        <dt>Uses</dt>
        <dd>{properties.uses}</dd>
        <dt>Last use</dt>
        <dd>{date(properties.lastUsed)}</dd>
      </dl>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="actions">
      <button type="button" onclick={() => dialog.close()}>Cancel</button>
      <button class="primary" disabled={!properties}>Save</button>
    </div>
  </form>
</dialog>
