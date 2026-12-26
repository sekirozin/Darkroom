export function plain(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
}

/** Primeiro os nomes que começam com a busca, depois os que têm uma palavra assim, depois o resto. */
export function search<T extends { name: string }>(items: T[], query: string): T[] {
  const wanted = plain(query.trim());
  if (!wanted) return items;
  const rank = (name: string) => {
    if (name.startsWith(wanted)) return 0;
    if (name.includes(` ${wanted}`)) return 1;
    return name.includes(wanted) ? 2 : 3;
  };
  return items
    .map((item) => ({ item, order: rank(plain(item.name)) }))
    .filter(({ order }) => order < 3)
    .sort((a, b) => a.order - b.order)
    .map(({ item }) => item);
}
