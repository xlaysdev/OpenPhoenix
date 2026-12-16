import type { Message } from "../api";

export type ChannelCache = {
  items: Message[];
  /** Virtuoso's index of items[0]; decreases as older history is prepended. */
  firstIndex: number;
  hasMore: boolean;
  loading: boolean;
  error: string | null;
};

export const START_INDEX = 1_000_000;

export const emptyCache = (): ChannelCache => ({ items: [], firstIndex: START_INDEX, hasMore: true, loading: true, error: null });

/** Snowflakes exceed Number.MAX_SAFE_INTEGER, so they are compared as decimal strings. */
export function compareIds(a: string, b: string): number {
  return a.length - b.length || (a < b ? -1 : a > b ? 1 : 0);
}

export function merge(cache: ChannelCache, incoming: Message[]): ChannelCache {
  if (incoming.length === 0) return cache;
  const byId = new Map(cache.items.map((m) => [m.id, m]));
  for (const m of incoming) byId.set(m.id, m);
  const items = [...byId.values()].sort((a, b) => compareIds(a.id, b.id));
  let prepended = 0;
  if (cache.items.length > 0) {
    const first = cache.items[0].id;
    while (compareIds(items[prepended].id, first) < 0) prepended++;
  }
  return { ...cache, items, firstIndex: cache.firstIndex - prepended };
}

export function remove(cache: ChannelCache, ids: string[]): ChannelCache {
  const gone = new Set(ids);
  return { ...cache, items: cache.items.filter((m) => !gone.has(m.id)) };
}

/** Keeps the most recently used channels only, to bound memory. */
export function touch(caches: Map<string, ChannelCache>, id: string, limit = 8): Map<string, ChannelCache> {
  const next = new Map(caches);
  const current = next.get(id) ?? emptyCache();
  next.delete(id);
  next.set(id, current);
  while (next.size > limit) next.delete(next.keys().next().value!);
  return next;
}
