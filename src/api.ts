import { invoke } from "@tauri-apps/api/core";

export interface Snippet {
  id: string;
  title: string;
  path: string;
  kind: "text" | "image" | "other";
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

export const search = (query: string) => invoke<Snippet[]>("search", { query });
export const activate = (id: string) => invoke<void>("activate", { id });
export const libraryStatus = () => invoke<LibraryStatus>("status");
export const chooseRoot = () => invoke<void>("choose_root");
export const openRoot = () => invoke<void>("open_root");
export const retry = () => invoke<void>("retry");
export const resetLibrary = () => invoke<void>("reset_library");
export const setPinned = (pinned: boolean) =>
  invoke<void>("set_pinned", { pinned });
