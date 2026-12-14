export type RedmineProject = { id: number; name: string; parent_id: number | null };

// The server independently authorizes every destination. This is for the
// plaintext warning and to keep credentials out of the base URL field.
export function redmineProtocol(value: string) {
    try {
        const url = new URL(value);
        if (url.username || url.password || url.search || url.hash) return null;
        return url.protocol === 'https:' || url.protocol === 'http:' ? url.protocol : null;
    } catch {
        return null;
    }
}

// Resolve an explicit tree selection against the discovered snapshot only.
// Keep the traversal independent of prior picks: adding a selected parent
// must still pick all its children, even in a malformed cyclic hierarchy.
export function addProjectTree(projects: RedmineProject[], selected: number[], root: number): number[] {
    const children = new Map<number, number[]>();
    for (const { id, parent_id } of projects) {
        if (parent_id === null) continue;
        if (!children.has(parent_id)) children.set(parent_id, []);
        children.get(parent_id)!.push(id);
    }
    const tree = new Set([root]);
    for (const id of tree) {
        for (const child of children.get(id) ?? []) tree.add(child);
    }
    return [...new Set([...selected, ...tree])];
}
