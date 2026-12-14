import { beforeEach, expect, it, vi } from 'vite-plus/test';
import { redmineSync, strategies, type SyncStatus } from '../redmineSync';
import { request } from '../sync';

vi.mock('../sync', () => ({ request: vi.fn() }));

const api = vi.mocked(request);
const generation = '9007199254740993';
const conflict = {
    id: '9007199254740995',
    issue_key: 'QA-8',
    field: 'subject',
    source: 'Remote text',
    local: 'Local text',
    seal: 'a'.repeat(64),
} as const;
const status: SyncStatus = {
    available: true,
    mode: 'bidirectional',
    strategy: 'queue',
    generation,
    pending: 0,
    uncertain: 0,
    blocked: 2,
    conflicts: [conflict],
};
const resolve = { action: 'resolve', id: conflict.id, choice: 'source' } as const;
beforeEach(() => {
    api.mockReset();
});

it('does not retain a diff or allow resolution without verified access and an active connection', async () => {
    for (const override of [
        { available: false },
        { available: 'false' },
        { mode: 'paused' },
        { mode: 'mirror' },
        { uncertain: 1 },
    ]) {
        api.mockResolvedValueOnce({ ...status, ...override });
        const refresh = await redmineSync(42);
        expect(refresh.status.conflicts).toEqual([]);
        expect(refresh.status.blocked).toBe(2);
        await expect(redmineSync(42, { status: refresh.status, command: resolve })).rejects.toThrow();
        expect(api).toHaveBeenCalledTimes(1);
        api.mockClear();
    }
});

it('rejects ambiguous revisions, invalid seals, duplicated conflicts and unsupported fields', async () => {
    for (const override of [
        { generation: Number(generation) },
        { generation: '' },
        { mode: 'cutover' },
        { strategy: 'override' },
        { conflicts: [conflict, conflict] },
        { conflicts: [{ ...conflict, seal: '' }] },
        { conflicts: [{ ...conflict, id: Number(conflict.id) }] },
        { conflicts: [{ ...conflict, field: 'notes' }] },
    ]) {
        api.mockResolvedValueOnce({ ...status, ...override });
        await expect(redmineSync(42)).rejects.toThrow();
    }
});

it('submits only the selected side and opaque version references, never values or client-supplied permissions', async () => {
    for (const choice of ['source', 'compasify'] as const) {
        api.mockResolvedValueOnce({ ...status, conflicts: [] });
        const result = await redmineSync(42, { status, command: { ...resolve, choice } });
        expect(api).toHaveBeenLastCalledWith('redmine/42/resolve', {
            id: conflict.id,
            seal: conflict.seal,
            generation,
            choice,
        });
        expect(result.status.conflicts).toEqual([]);
        expect(result.stale).toBe(false);
    }
});

it('reloads a stale decision exactly once with GET and never resends it after a conflict or access denial', async () => {
    api.mockRejectedValueOnce(409).mockResolvedValueOnce({ ...status, generation: '17', conflicts: [] });
    const latest = await redmineSync(42, { status, command: resolve });
    expect(latest.stale).toBe(true);
    expect(latest.status.generation).toBe('17');
    expect(api).toHaveBeenCalledTimes(2);
    expect(api).toHaveBeenLastCalledWith('redmine/42/conflicts');

    api.mockRejectedValueOnce(403);
    await expect(redmineSync(42, { status, command: resolve })).rejects.toBe(403);
    expect(api).toHaveBeenCalledTimes(3);
});

it('enables only supported connections and binds every strategy to the current mode generation', async () => {
    const mirror: SyncStatus = { ...status, generation: '0', mode: 'mirror', conflicts: [] };
    for (const strategy of strategies) {
        const command = { action: 'mode', mode: 'bidirectional', strategy } as const;
        api.mockResolvedValueOnce({ ...status, strategy });
        await redmineSync(42, { status: mirror, command });
        expect(api).toHaveBeenLastCalledWith('redmine/42/mode', { mode: 'bidirectional', strategy, generation: '0' });
        api.mockClear();
        for (const override of [{ available: false }, { uncertain: 1 }]) {
            await expect(redmineSync(42, { status: { ...mirror, ...override }, command })).rejects.toThrow();
        }
        expect(api).not.toHaveBeenCalled();
    }
});

it('never runs a cycle on a paused or mirror connection; sends no payload data for active readback', async () => {
    const command = { action: 'cycle' } as const;
    for (const mode of ['paused', 'mirror'] as const) {
        await expect(redmineSync(42, { status: { ...status, mode }, command })).rejects.toThrow();
    }
    api.mockResolvedValueOnce(status);
    await redmineSync(42, { status: { ...status, uncertain: 1 }, command });
    expect(api).toHaveBeenCalledTimes(1);
    expect(api).toHaveBeenCalledWith('redmine/42/cycle', { generation });
});

it('only permits a local return to mirror after a lost registration, never during an unresolved write', async () => {
    const lost = { ...status, available: false };
    const command = { action: 'mode', mode: 'mirror', strategy: 'queue' } as const;
    api.mockResolvedValueOnce({ ...lost, mode: 'mirror' });
    await redmineSync(42, { status: lost, command });
    expect(api).toHaveBeenCalledWith('redmine/42/mode', { mode: 'mirror', strategy: 'queue', generation });
    await expect(redmineSync(42, { status: { ...lost, uncertain: 1 }, command })).rejects.toThrow();
    await expect(redmineSync(42, { status: lost, command: { action: 'cycle' } })).rejects.toThrow();
    expect(api).toHaveBeenCalledTimes(1);
});
