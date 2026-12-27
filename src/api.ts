import { invoke } from "@tauri-apps/api/core";

export interface Snippet {
  id: string;
  title: string;
  path: string;
  kind: "text" | "image" | "other";
  tags: string[];
  /** Set when another snippet has the same title. Empty for the top folder. */
  folder: string | null;
  /** Changes when the file does. */
  modified: string;
}

export interface Properties {
  title: string;
  fileTitle: string;
  tags: string[];
  folderTags: string[];
  path: string;
  kind: Snippet["kind"];
  size: number;
  /** Seconds since 1970, UTC. */
  modified: number | null;
  uses: number;
  lastUsed: number | null;
}

export interface Chip {
  tag: string;
  active: boolean;
}

export interface Results {
  snippets: Snippet[];
  total: number;
  chips: Chip[];
}

export interface LibraryStatus {
  state:
    | "scanning"
    | "ready"
    | "no-root"
    | "unavailable"
    | "corrupt"
    | "error";
  message: string;
}

export interface Status {
  text: string;
  error?: boolean;
}

/** Without `rerank`, new usage does not change the order. */
export const search = (query: string, rerank: boolean) =>
  invoke<Results>("search", { query, rerank });
export const activate = (id: string) => invoke<void>("activate", { id });
export const copyPath = (id: string) => invoke<void>("copy_path", { id });
export const reveal = (id: string) => invoke<void>("reveal", { id });
/** The first lines of a text file, or null for other kinds. */
export const preview = (id: string) =>
  invoke<string | null>("preview", { id });
export const getProperties = (id: string) =>
  invoke<Properties>("get_properties", { id });
export const setMetadata = (id: string, title: string, tags: string[]) =>
  invoke<void>("set_metadata", { id, title, tags });
export const openInEditor = (id: string) =>
  invoke<void>("open_in_editor", { id });
export const openSettings = () => invoke<void>("open_settings");
/** The menus report the choice in a `menu-action` event. */
export const showSnippetMenu = (text: boolean, x: number, y: number) =>
  invoke<void>("show_snippet_menu", { text, x, y });
export const showAppMenu = (x: number, y: number) =>
  invoke<void>("show_app_menu", { x, y });
export const libraryStatus = () => invoke<LibraryStatus>("status");
export const chooseRoot = () => invoke<void>("choose_root");
export const openRoot = () => invoke<void>("open_root");
export const retry = () => invoke<void>("retry");
export const resetLibrary = () => invoke<void>("reset_library");
export const setPinned = (pinned: boolean) =>
  invoke<void>("set_pinned", { pinned });
