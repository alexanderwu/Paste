import { invoke } from "@tauri-apps/api/core";

export interface Snippet {
  id: string;
  title: string;
  kind: "text" | "image";
}

export interface Status {
  text: string;
  error?: boolean;
}

export const search = (query: string) => invoke<Snippet[]>("search", { query });
export const activate = (id: string) => invoke<void>("activate", { id });
export const setPinned = (pinned: boolean) =>
  invoke<void>("set_pinned", { pinned });
