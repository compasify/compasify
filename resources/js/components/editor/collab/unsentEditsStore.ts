const DB_NAME = 'compasify-docs-unsent';
const STORE = 'edits';

/** Edits the server has not accepted yet. Only these are kept on the device, never whole workspaces. */
export interface UnsentEdits {
    key: string;
    userId: number;
    stateEndpoint: string;
    deltaEndpoint: string;
    base: Uint8Array;
    update: Uint8Array;
}

const unsentKeys = new Set<string>();
let signedOut = false;
let dbPromise: Promise<IDBDatabase | null> | null = null;

function openDb(): Promise<IDBDatabase | null> {
    dbPromise ??= new Promise((resolve) => {
        if (typeof indexedDB === 'undefined') {
            resolve(null);
            return;
        }
        try {
            const request = indexedDB.open(DB_NAME, 1);
            request.onupgradeneeded = () => request.result.createObjectStore(STORE, { keyPath: 'key' });
            request.onsuccess = () => resolve(request.result);
            request.onerror = () => resolve(null);
            request.onblocked = () => resolve(null);
        } catch {
            // Some private windows forbid IndexedDB; edits then stay in memory only.
            resolve(null);
        }
    });
    return dbPromise;
}

async function withStore<T>(
    mode: IDBTransactionMode,
    run: (store: IDBObjectStore) => IDBRequest<T> | void,
): Promise<{ ok: boolean; result?: T }> {
    const db = await openDb();
    if (!db) return { ok: false };
    return new Promise((resolve) => {
        try {
            const tx = db.transaction(STORE, mode);
            const request = run(tx.objectStore(STORE));
            tx.oncomplete = () => resolve({ ok: true, result: request ? request.result : undefined });
            tx.onerror = () => resolve({ ok: false });
            tx.onabort = () => resolve({ ok: false });
        } catch {
            resolve({ ok: false });
        }
    });
}

/** Resolves to whether the edits are safely on the device. */
export async function saveUnsentEdits(edits: UnsentEdits): Promise<boolean> {
    if (signedOut) return false;
    return (await withStore('readwrite', (store) => store.put(edits))).ok;
}

export async function removeUnsentEdits(keys: Iterable<string>): Promise<void> {
    const list = [...keys];
    if (list.length === 0) return;
    await withStore('readwrite', (store) => {
        for (const key of list) store.delete(key);
    });
}

export async function loadUnsentEdits(userId: number): Promise<UnsentEdits[]> {
    const { result } = await withStore<UnsentEdits[]>(
        'readonly',
        (store) => store.getAll() as IDBRequest<UnsentEdits[]>,
    );
    return (result ?? []).filter((edits) => edits.userId === userId);
}

export function markUnsent(key: string, unsent: boolean): void {
    if (unsent) unsentKeys.add(key);
    else unsentKeys.delete(key);
}

export function hasUnsentEdits(): boolean {
    return unsentKeys.size > 0;
}

/** Signing in again lets this tab keep edits on the device. */
export function allowUnsentEdits(): void {
    signedOut = false;
}

/** Leaves nothing of the signed-out person's pages on a shared device. */
export async function clearUnsentEdits(): Promise<void> {
    signedOut = true;
    unsentKeys.clear();
    await withStore('readwrite', (store) => store.clear());
}
