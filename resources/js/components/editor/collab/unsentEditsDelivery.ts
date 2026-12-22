import { base64ToBytes, bytesToBase64 } from '@/lib/base64';
import { docsRequest } from '@/lib/docsApi';
import { rebaseUnsent, unsentText } from './mergeUnsentEdits';
import {
    allowUnsentEdits,
    hasUnsentEdits,
    loadUnsentEdits,
    markUnsent,
    removeUnsentEdits,
    saveUnsentEdits,
    type UnsentEdits,
} from './unsentEditsStore';

export type UnsentDroppedHandler = (text: string) => void;

const MAX_RETRY_DELAY_MS = 10000;

export const retryDelay = (attempt: number) => Math.min(MAX_RETRY_DELAY_MS, 400 * 2 ** Math.min(attempt - 1, 5));

/** Failures that can succeed later with the same update, so the edits must be kept. */
export function isTransientFailure(res: { status: number; networkError: boolean }): boolean {
    return res.networkError || res.status === 0 || res.status >= 500 || [401, 408, 419, 429].includes(res.status);
}

/** The server replaced the page history, so the update has to be merged onto the new state first. */
export function needsRebase(res: { status: number; data: { resync_required?: boolean } | null }): boolean {
    return res.status === 409 && res.data?.resync_required === true;
}

// Edits of closed pages, delivered in the background while this tab stays open.
const closed = new Map<string, UnsentEdits>();
const delivering = new Set<string>();
/** Entries that belong to an open editor in this tab, which sends them itself. */
const owned = new Set<string>();

if (typeof window !== 'undefined') {
    window.addEventListener('beforeunload', (event) => {
        if (closed.size > 0 && hasUnsentEdits()) event.preventDefault();
    });
}

function waitForRetry(delay: number): Promise<void> {
    return new Promise((resolve) => {
        const done = () => {
            clearTimeout(timer);
            if (typeof window !== 'undefined') window.removeEventListener('online', done);
            resolve();
        };
        const timer = setTimeout(done, delay);
        if (typeof window !== 'undefined') window.addEventListener('online', done);
    });
}

function forget(key: string): void {
    closed.delete(key);
    markUnsent(key, false);
    void removeUnsentEdits([key]);
}

async function deliver(key: string, onDropped?: UnsentDroppedHandler): Promise<void> {
    if (delivering.has(key)) return;
    delivering.add(key);
    try {
        let attempts = 0;
        for (let edits = closed.get(key); edits; edits = closed.get(key)) {
            const res = await docsRequest<{ resync_required?: boolean }>('POST', edits.deltaEndpoint, {
                update_b64: bytesToBase64(edits.update),
            });
            if (closed.get(key) !== edits) continue;
            if (res.ok) {
                forget(key);
                return;
            }
            // Another account may sign in next. The device copy waits for this person to come back.
            if (res.status === 401) {
                if (await saveUnsentEdits(edits)) closed.delete(key);
                return;
            }
            if (needsRebase(res)) {
                const state = await docsRequest<{ state_b64?: string }>('GET', edits.stateEndpoint);
                if (closed.get(key) !== edits) continue;
                if (state.ok && state.data?.state_b64) {
                    const base = base64ToBytes(state.data.state_b64);
                    const rebased = { ...edits, base, update: rebaseUnsent(edits, base) };
                    closed.set(key, rebased);
                    void saveUnsentEdits(rebased);
                }
            } else if (!isTransientFailure(res)) {
                forget(key);
                onDropped?.(unsentText(edits));
                return;
            }
            attempts += 1;
            await waitForRetry(retryDelay(attempts));
        }
    } finally {
        delivering.delete(key);
    }
}

/** Takes over the unsent edits of an editor that is closing. */
export function keepUnsentEdits(edits: UnsentEdits, onDropped?: UnsentDroppedHandler): void {
    owned.delete(edits.key);
    closed.set(edits.key, edits);
    markUnsent(edits.key, true);
    void saveUnsentEdits(edits);
    void deliver(edits.key, onDropped);
}

/** Hands the kept edits of a page to an editor that is opening it. */
export async function takeUnsentEdits(userId: number, deltaEndpoint: string): Promise<UnsentEdits[]> {
    const stored = await loadUnsentEdits(userId);
    const byKey = new Map(stored.map((edits) => [edits.key, edits]));
    for (const edits of closed.values()) byKey.set(edits.key, edits);
    const mine = [...byKey.values()].filter(
        (edits) => edits.userId === userId && edits.deltaEndpoint === deltaEndpoint && !owned.has(edits.key),
    );
    for (const { key } of mine) {
        closed.delete(key);
        markUnsent(key, false);
        owned.add(key);
    }
    return mine;
}

export function ownUnsentEdits(key: string): void {
    allowUnsentEdits();
    owned.add(key);
}

/** Removes entries once their edits are saved, or are part of a newer entry. */
export function releaseUnsentEdits(keys: Iterable<string>): void {
    const list = [...keys];
    for (const key of list) owned.delete(key);
    void removeUnsentEdits(list);
}

/** Sends edits left on this device by an earlier visit, except those of `openPageEndpoint`. */
export async function resumeUnsentEdits(
    userId: number,
    openPageEndpoint: string | null,
    onDropped: UnsentDroppedHandler,
): Promise<void> {
    allowUnsentEdits();
    for (const edits of await loadUnsentEdits(userId)) {
        if (owned.has(edits.key) || closed.has(edits.key) || edits.deltaEndpoint === openPageEndpoint) continue;
        closed.set(edits.key, edits);
        markUnsent(edits.key, true);
        void deliver(edits.key, onDropped);
    }
}
