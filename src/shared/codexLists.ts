export interface CodexList {
  id: string;
  name: string;
  itemIds: number[];
  createdAt?: number;
}

const CHANGE_EVENT = "lf-codex-lists-changed";

export function codexListsStorageKey(flavor: string): string {
  // Preserve backwards-compatibility with existing user watchlists saved under lf_market_lists_v1
  return `lf_market_lists_v1:${flavor || "forever"}`;
}

export function makeCodexListId(): string {
  return `list-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
}

export function loadCodexLists(flavor: string): CodexList[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(codexListsStorageKey(flavor));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        (x): x is CodexList =>
          Boolean(x) &&
          typeof x.id === "string" &&
          typeof x.name === "string" &&
          Array.isArray(x.itemIds),
      )
      .map((x) => ({
        id: x.id,
        name: x.name.trim().slice(0, 48) || "Untitled List",
        itemIds: Array.from(
          new Set(
            x.itemIds.filter(
              (id): id is number =>
                typeof id === "number" && Number.isFinite(id) && id > 0,
            ),
          ),
        ),
        ...(typeof x.createdAt === "number" ? { createdAt: x.createdAt } : {}),
      }));
  } catch {
    return [];
  }
}

export function saveCodexLists(flavor: string, lists: CodexList[]): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(
      codexListsStorageKey(flavor),
      JSON.stringify(lists),
    );
    window.dispatchEvent(
      new CustomEvent(CHANGE_EVENT, { detail: { flavor: flavor || "forever" } }),
    );
  } catch {
    // Ignore storage quota errors
  }
}

export function subscribeCodexLists(
  flavor: string,
  onChange: (lists: CodexList[]) => void,
): () => void {
  if (typeof window === "undefined") return () => {};
  const target = flavor || "forever";
  const handleCustom = (ev: Event) => {
    const detail = (ev as CustomEvent<{ flavor?: string }>).detail;
    if (!detail?.flavor || detail.flavor === target) {
      onChange(loadCodexLists(target));
    }
  };
  const handleStorage = (ev: StorageEvent) => {
    if (!ev.key || ev.key === codexListsStorageKey(target)) {
      onChange(loadCodexLists(target));
    }
  };
  window.addEventListener(CHANGE_EVENT, handleCustom);
  window.addEventListener("storage", handleStorage);
  return () => {
    window.removeEventListener(CHANGE_EVENT, handleCustom);
    window.removeEventListener("storage", handleStorage);
  };
}

export function createCodexList(
  flavor: string,
  name: string,
  initialItemIds: number[] = [],
): { list: CodexList; lists: CodexList[] } {
  const current = loadCodexLists(flavor);
  const cleanName = name.trim().slice(0, 48) || "Untitled List";
  const list: CodexList = {
    id: makeCodexListId(),
    name: cleanName,
    itemIds: Array.from(
      new Set(initialItemIds.filter((id) => Number.isFinite(id) && id > 0)),
    ),
    createdAt: Date.now(),
  };
  const next = [list, ...current];
  saveCodexLists(flavor, next);
  return { list, lists: next };
}

export function deleteCodexList(flavor: string, listId: string): CodexList[] {
  const next = loadCodexLists(flavor).filter((l) => l.id !== listId);
  saveCodexLists(flavor, next);
  return next;
}

export function addItemToCodexList(
  flavor: string,
  listId: string,
  itemId: number,
): CodexList[] {
  const next = loadCodexLists(flavor).map((l) =>
    l.id === listId && !l.itemIds.includes(itemId)
      ? { ...l, itemIds: [itemId, ...l.itemIds] }
      : l,
  );
  saveCodexLists(flavor, next);
  return next;
}

export function removeItemFromCodexList(
  flavor: string,
  listId: string,
  itemId: number,
): CodexList[] {
  const next = loadCodexLists(flavor).map((l) =>
    l.id === listId
      ? { ...l, itemIds: l.itemIds.filter((id) => id !== itemId) }
      : l,
  );
  saveCodexLists(flavor, next);
  return next;
}

export function toggleItemInCodexList(
  flavor: string,
  listId: string,
  itemId: number,
): { added: boolean; lists: CodexList[] } {
  let added = false;
  const next = loadCodexLists(flavor).map((l) => {
    if (l.id !== listId) return l;
    if (l.itemIds.includes(itemId)) {
      added = false;
      return { ...l, itemIds: l.itemIds.filter((id) => id !== itemId) };
    }
    added = true;
    return { ...l, itemIds: [itemId, ...l.itemIds] };
  });
  saveCodexLists(flavor, next);
  return { added, lists: next };
}
