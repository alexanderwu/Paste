import { invoke } from "@tauri-apps/api/core";

export interface Snippet {
  id: string;
  title: string;
  path: string;
  kind: "text" | "image" | "other";
  tags: string[];
  /** Set when another snippet has the same title. Empty for the top folder. */
  folder: string | null;
  thumbnail: string | null;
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
export const libraryStatus = () => invoke<LibraryStatus>("status");
export const chooseRoot = () => invoke<void>("choose_root");
export const openRoot = () => invoke<void>("open_root");
export const retry = () => invoke<void>("retry");
export const resetLibrary = () => invoke<void>("reset_library");
export const setPinned = (pinned: boolean) =>
  invoke<void>("set_pinned", { pinned });
