import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import type { PendingMessage } from '../types';

const apiRequest = vi.hoisted(() => vi.fn());
vi.mock('@/lib/http', () => ({ apiRequest }));

const written: PendingMessage = {
    client_id: 'one',
    parent_id: null,
    body: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'hello ' }] }] },
    files: [],
    failed: null,
};
/** Lists its keys like the browser's own storage; the tests run without a browser. */
function storage(): Storage {
    const items: Record<string, string> = {};
    return Object.defineProperties(items, {
        getItem: { value: (key: string) => items[key] ?? null },
        setItem: { value: (key: string, value: string) => void (items[key] = value) },
        removeItem: { value: (key: string) => void delete items[key] },
    }) as unknown as Storage;
}
const kept = () => Object.keys(localStorage).filter((key) => key.startsWith('compasify.chat.unsent.'));

beforeEach(() => {
    vi.stubGlobal('localStorage', storage());
    apiRequest.mockReset();
    vi.resetModules();
});

describe('unsent messages', () => {
    it('stay in this browser until the server has them', async () => {
        const { deliver, onDelivered } = await import('../outbox');
        const delivered = vi.fn();
        onDelivered(delivered);
        apiRequest.mockResolvedValueOnce({ ok: false, status: 0, data: null, error: null });
        deliver(1, 7, written);
        expect(kept()).toHaveLength(1);
        await vi.waitFor(() => expect(JSON.parse(localStorage.getItem(kept()[0]) ?? '').failed).toBe(' '));

        const message = { id: 9, client_id: 'one', conversation_id: 7 };
        apiRequest.mockResolvedValueOnce({ ok: true, status: 200, data: { message }, error: null });
        deliver(1, 7, written);
        await vi.waitFor(() => expect(kept()).toHaveLength(0));
        expect(delivered).toHaveBeenCalledWith(message);
        expect(apiRequest.mock.calls[1][1].body).toMatchObject({ client_id: 'one', body_json: written.body });
    });

    it('are dropped only from their own conversation', async () => {
        const { deliver, settle } = await import('../outbox');
        apiRequest.mockResolvedValue({ ok: false, status: 500, data: null, error: 'x' });
        deliver(1, 7, written);
        deliver(1, 8, written);
        await vi.waitFor(() => expect(apiRequest).toHaveBeenCalledTimes(2));
        settle(1, 7, ['one']);
        expect(kept()).toEqual(['compasify.chat.unsent.1.8.one']);
    });
});
