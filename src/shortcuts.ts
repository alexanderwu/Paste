import type { Snippet } from "./api";

export type Action =
  | "focus-search"
  | "type"
  | "pin"
  | "clear"
  | "activate"
  | "copy-path"
  | "reveal"
  | "edit"
  | "properties"
  | "settings"
  | "choose-root"
  | "open-root"
  | "up"
  | "down"
  | "page-up"
  | "page-down";

export function actionFor(e: KeyboardEvent): Action | undefined {
  if (e.isComposing || e.metaKey) return;
  if (e.altKey) {
    const plain = !e.ctrlKey && !e.shiftKey && !e.repeat;
    return plain && e.key === "Enter" ? "properties" : undefined;
  }
  if (e.ctrlKey) {
    if (e.repeat) return;
    const key = e.key.toLowerCase();
    if (e.shiftKey) {
      if (key === "c") return "copy-path";
      if (key === "o") return "reveal";
      return;
    }
    if (key === "f") return "focus-search";
    if (key === "p") return "pin";
    if (key === "e") return "edit";
    if (key === ",") return "settings";
    return;
  }

  const target = e.target as Element;
  // Other buttons handle their own Enter and Space. Rows follow the selection.
  const onButton = !!target.closest?.("button:not(.row)");
  if (e.key.length === 1) {
    if (target.matches?.('input[type="search"]')) return;
    return e.key === " " && onButton ? undefined : "type";
  }
  if (e.shiftKey) return;
  switch (e.key) {
    case "Escape":
      return "clear";
    case "ArrowUp":
      return "up";
    case "ArrowDown":
      return "down";
    case "PageUp":
      return "page-up";
    case "PageDown":
      return "page-down";
    case "Enter":
      // Holding the key must not copy, and count, again and again.
      return onButton || e.repeat ? undefined : "activate";
  }
}

/** Keeps the current selection if it is still listed, otherwise picks the first row. */
export function keepSelection(items: Snippet[], id: string | undefined) {
  return items.some((item) => item.id === id) ? id : items[0]?.id;
}

export function moveSelection(
  items: Snippet[],
  id: string | undefined,
  step: number,
) {
  const index = items.findIndex((item) => item.id === id) + step;
  return items[Math.max(0, Math.min(items.length - 1, index))]?.id;
}
