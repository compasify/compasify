import { afterEach, describe, expect, it, vi } from 'vitest';
import { turnOnSyncApp } from '@/lib/managedApps';

const release = {
    runtime: 'native',
    version: '1.0.0',
    state: 'ready',
    ready: true,
    grants: ['sync:read'],
    config: [{ key: 'source_verified', kind: 'boolean', required: true }],
    secrets: [],
    schema: 0,
    kv: null,
};

function server(offered: object = release) {
    const app = {
        sync: true,
        app: 'sync-redmine',
        offered,
        current: null as object | null,
        binding: null as { enabled: boolean } | null,
        complete: false,
        inherited: false,
        blocked: false,
        required: false,
        catalog_revision: 1,
        org_revision: 1,
        revision: 1,
    };
    const actions: string[] = [];
    vi.stubGlobal('fetch', async (_url: string, init: RequestInit) => {
        if (init.method !== 'POST') return Response.json({ organization_id: 7, project_id: null, apps: [app] });
        const body = JSON.parse(init.body as string);
        if (body.revision !== app.revision) return new Response(null, { status: 409 });
        app.revision += 1;
        actions.push(body.change.action);
        if (body.change.action === 'install') Object.assign(app, { binding: { enabled: false }, current: offered });
        if (body.change.action === 'configure') app.complete = body.change.settings.config.source_verified;
        if (body.change.action === 'enable') app.binding = { enabled: true };
        return Response.json({ ok: true });
    });
    return actions;
}

describe('turnOnSyncApp', () => {
    afterEach(() => vi.unstubAllGlobals());

    it('installs, confirms and enables a read-only source with the revision current at each step', async () => {
        const actions = server();
        await turnOnSyncApp('/admin/managed-apps', 7, null, 'sync-redmine');
        expect(actions).toEqual(['install', 'configure', 'enable']);
    });

    it('leaves a source that asks for more than reading to the detailed form', async () => {
        const actions = server({ ...release, grants: ['sync:read', 'sync:write'] });
        await expect(turnOnSyncApp('/admin/managed-apps', 7, null, 'sync-redmine')).rejects.toThrow();
        expect(actions).toEqual([]);
    });
});
