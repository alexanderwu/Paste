import type { Snippet } from "./api";

export type Action = "focus-search" | "pin" | "clear" | "activate" | "up" | "down";

export function actionFor(e: KeyboardEvent): Action | undefined {
  if (e.isComposing || e.altKey || e.shiftKey) return;
  if (e.ctrlKey) {
    if (e.key === "f") return "focus-search";
    if (e.key === "p") return "pin";
    return;
  }
  switch (e.key) {
    case "Escape":
      return "clear";
    case "ArrowUp":
      return "up";
    case "ArrowDown":
      return "down";
    case "Enter":
      // Let title bar buttons handle their own Enter. Rows follow the selection.
      return (e.target as Element).closest?.(".titlebar button") ? undefined : "activate";
  }
}

/** Keeps the current selection if it is still listed, otherwise picks the first row. */
export function keepSelection(items: Snippet[], id: string | undefined) {
  return items.some((item) => item.id === id) ? id : items[0]?.id;
}

export function moveSelection(
  items: Snippet[],
  id: string | undefined,
  step: 1 | -1,
) {
  const index = items.findIndex((item) => item.id === id) + step;
  return items[Math.max(0, Math.min(items.length - 1, index))]?.id;
}
