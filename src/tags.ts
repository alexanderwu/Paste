/** Splits a query the same way as `parse` in `src-tauri/src/search.rs`. */
const TOKEN = /#"[^"]*"?|\S+/g;

const tagOf = (token: string) =>
  /^#"?([^"]*)/.exec(token)?.[1].trim().toLowerCase();

/** Removes the tag from the query, or puts it first if it is not there. */
export function toggleTag(query: string, tag: string) {
  const tokens = query.match(TOKEN) ?? [];
  const others = tokens.filter((token) => tagOf(token) !== tag);
  if (others.length === tokens.length) {
    others.unshift(/\s/.test(tag) ? `#"${tag}"` : `#${tag}`);
  }
  return others.join(" ");
}
