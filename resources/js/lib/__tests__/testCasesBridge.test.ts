import { afterEach, expect, it, vi } from 'vite-plus/test';
import { isPage, makeGate, panelPost, sessionFor } from '../testCasesBridge';

vi.mock('../http', () => ({ buildJsonHeaders: () => ({ Accept: 'application/json' }) }));
afterEach(() => vi.unstubAllGlobals());

const parent = 'https://pm.example';
const session = {
    issue_id: 4,
    actor: 17,
    installation: 31,
    generation: 2,
    can_edit: true,
    digest: 'f'.repeat(64),
    nonce: '0'.repeat(64),
    expires_at: 1300,
    origin: 'https://apps.example',
};
const valid = (change: Record<string, unknown> = {}) => sessionFor({ ...session, ...change }, 4, 17, parent, 1000);
const child = {} as Window;
const nonce = 'isolated';
const gate = (edit = true) => makeGate(child, session.origin, nonce, edit);
const message = (id: number, command: unknown, extra = {}) =>
    ({
        source: child,
        origin: session.origin,
        data: { type: 'cases/request', id, nonce, command, ...extra },
    }) as MessageEvent;
const list = { kind: 'list' };
const row = { id: 10, title: 'Open the board', status: 'untested' };
const page = { cases: [row], next: 'pin' };
const run = { kind: 'run', id: 10, result: 'passed', note: 'Confirmed' };

it('mounts only for a verified HTTPS origin and current actor, issue and unexpired lease', () => {
    expect(valid()).toEqual(session);
    for (const change of [
        { actor: 18 },
        { issue_id: 7 },
        { generation: 0 },
        { installation: '31' },
        { installation: Number.MAX_SAFE_INTEGER + 1 },
        { can_edit: 1 },
        { digest: session.digest.toUpperCase() },
        { nonce: '' },
        { expires_at: 1000 },
        { expires_at: 1340 },
        { origin: parent },
        { origin: 'https://pm.example:444' },
        { origin: 'http://apps.example' },
        { origin: 'https://apps.example/' },
        { origin: 'https://apps.example/frame' },
        { origin: 'null' },
        { origin: 'unavailable' },
        { extra: true },
    ])
        expect(valid(change)).toBeNull();
    expect(sessionFor(null, 4, 17, parent, 1000)).toBeNull();
});

it('pins the window, origin and private channel; one operation at a time with no replay', () => {
    const channel = gate();
    const request = message(1, list);
    for (const change of [
        { origin: parent },
        { source: {} },
        { source: null },
        { data: { ...request.data, nonce: 'other' } },
        { data: { ...request.data, type: 'generic' } },
        { data: null },
        { data: [] },
    ])
        expect(
            channel.receive(
                { origin: request.origin, source: request.source, data: request.data, ...change } as MessageEvent,
                1,
            ),
        ).toBeNull();
    expect(channel.receive(message(1, list, { actor: 17 }), 1)).toBeNull();
    expect(channel.receive(request, 1)).toEqual(list);
    expect(channel.receive(message(2, list), 2)).toBeNull();
    expect(channel.complete(page)).toEqual({ type: 'cases/page', nonce, id: 1, page });
    expect(channel.receive(request, 3)).toBeNull();
    expect(channel.receive(message(3, list), 4)).toBeNull();
    expect(channel.receive(message(2, run), 4)).toEqual(run);
});

it('limits writes to the current page and to supported typed operations without caller-supplied issue IDs', () => {
    const channel = gate();
    expect(channel.receive(message(1, run), 1)).toBeNull();
    channel.receive(message(1, list), 1);
    channel.complete(page);
    for (const command of [
        { kind: 'delete' },
        { ...list, issue_id: 4 },
        { ...list, cursor: 'elsewhere' },
        { ...run, id: 11 },
        { ...run, result: 'unknown' },
        { ...run, actor: 17 },
        { ...run, note: 'á'.repeat(501) },
        { kind: 'create', title: ' ' },
        { kind: 'create', title: 'á'.repeat(101) },
    ])
        expect(channel.receive(message(2, command), 2)).toBeNull();
    expect(channel.receive(message(2, { kind: 'list', cursor: 'pin' }), 2)).not.toBeNull();
    channel.complete({ cases: [], next: null });
    expect(channel.receive(message(3, run), 3)).toBeNull();
    const create = { kind: 'create', title: 'á'.repeat(100) };
    expect(channel.receive(message(3, create), 3)).toEqual(create);
});

it('does not grant write access to a read-only frame', () => {
    const channel = gate(false);
    channel.receive(message(1, list), 1);
    channel.complete(page);
    expect(channel.receive(message(2, run), 2)).toBeNull();
    expect(channel.receive(message(2, { kind: 'create', title: 'First' }), 2)).toBeNull();
    expect(channel.receive(message(2, list), 2)).toEqual(list);
});

it('limits each channel to 30 operations per minute', () => {
    const channel = gate();
    for (let i = 1; i <= 30; i++) {
        expect(channel.receive(message(i, list), 100_000)).toEqual(list);
        channel.complete(page);
    }
    expect(channel.receive(message(31, list), 159_999)).toBeNull();
    expect(channel.receive(message(31, list), 160_000)).toEqual(list);
});

it('passes only bounded, projected case data back to the frame', () => {
    expect(isPage(page)).toBe(true);
    expect(isPage({ cases: [], next: null })).toBe(true);
    for (const data of [
        { ...page, next: 'x'.repeat(2049) },
        { ...page, cases: [row, row] },
        { ...page, cases: [{ ...row, secret: 'ignored' }] },
        { ...page, cases: [{ ...row, id: -1 }] },
        { ...page, cases: [{ ...row, status: 'not-set' }] },
        { ...page, cases: Array.from({ length: 21 }, (_, id) => ({ ...row, id: id + 1 })) },
        { ...page, actor: 17 },
    ])
        expect(isPage(data)).toBe(false);
});

it('posts only to same-origin API with redirect refusal and bounded JSON responses', async () => {
    const fetcher = vi
        .fn()
        .mockResolvedValueOnce(Response.json(session))
        .mockResolvedValueOnce(Response.json('x'.repeat(65536)))
        .mockResolvedValueOnce(new Response('unavailable', { status: 403 }))
        .mockResolvedValueOnce(new Response('not JSON'));
    vi.stubGlobal('fetch', fetcher);
    const controller = new AbortController();
    const call = () => panelPost('session', { issue_id: 4 }, controller.signal);
    expect(await call()).toEqual(session);
    expect(fetcher).toHaveBeenCalledWith(
        '/apps/test-cases/session',
        expect.objectContaining({
            method: 'POST',
            redirect: 'error',
            cache: 'no-store',
            mode: 'same-origin',
            body: '{"issue_id":4}',
        }),
    );
    for (let i = 0; i < 3; i++) await expect(call()).rejects.toThrow();
});
