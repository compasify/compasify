import { buildJsonHeaders } from '@/lib/http';

export interface QueuedOfflineMutation {
    idempotency_key: string;
    operation_kind: 'comment_issue';
    issue_id: number;
    body: string;
    created_at: number;
}

const STORAGE_KEY = 'compasify.offline.mutationQueue.v1';

export function enqueueOfflineMutation(
    mutation: Omit<QueuedOfflineMutation, 'idempotency_key' | 'created_at'>,
): QueuedOfflineMutation {
    const entry: QueuedOfflineMutation = {
        ...mutation,
        idempotency_key: `off-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`,
        created_at: Date.now(),
    };
    const queue = readOfflineQueue();
    queue.push(entry);
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(queue));
    return entry;
}

export function readOfflineQueue(): QueuedOfflineMutation[] {
    try {
        const raw = window.localStorage.getItem(STORAGE_KEY);
        if (!raw) return [];
        const parsed = JSON.parse(raw);
        return Array.isArray(parsed) ? parsed : [];
    } catch {
        return [];
    }
}

export async function flushOfflineQueue(): Promise<number> {
    const queue = readOfflineQueue();
    if (queue.length === 0 || !navigator.onLine) return 0;

    const res = await fetch('/offline/sync', {
        method: 'POST',
        headers: buildJsonHeaders(),
        body: JSON.stringify({
            mutations: queue.map(({ idempotency_key, operation_kind, issue_id, body }) => ({
                idempotency_key,
                operation_kind,
                issue_id,
                body,
            })),
        }),
    });
    if (!res.ok) return 0;

    window.localStorage.removeItem(STORAGE_KEY);
    return queue.length;
}
