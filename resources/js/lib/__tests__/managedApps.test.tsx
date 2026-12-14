import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it, vi } from 'vite-plus/test';
import { RegistrationCard } from '@/components/integrations/ManagedApps';
import { SystemCard, type SystemProduct } from '@/pages/Admin/SystemApps';
import type { AppVersion, ManagedApp, Registration } from '@/types/integrations';
import { fieldValue, tenantPayload } from '../managedApps';

vi.mock('@inertiajs/react', () => ({ usePage: () => ({ props: { locale: 'en' } }) }));
vi.mock('@/layouts/AppShell', () => ({ AppShell: () => null }));
vi.mock('../http', () => ({ buildJsonHeaders: () => ({}) }));

const v: AppVersion = {
    runtime: 'native',
    version: '1.0.0',
    state: 'ready',
    ready: true,
    grants: ['sync:read'],
    config: [],
    secrets: [{ key: 'token', required: true }],
    schema: 0,
    kv: 1,
};
const b: Registration = {
    installation: 11,
    generation: 4,
    enabled: false,
    required: false,
    grants: [],
    secrets: [],
    config: {},
    policy: null,
    approved_by: null,
    records: 0,
};
const a: ManagedApp = {
    app: 'sync-redmine',
    publisher: 'compasify',
    catalog_revision: 13,
    org_revision: 8,
    revision: 9,
    current: null,
    offered: v,
    binding: null,
    inherited: false,
    required: false,
    blocked: false,
    complete: false,
    health: null,
    projects: [],
    regions: [],
};
const card = (changes: Partial<ManagedApp>, vn = false) =>
    renderToStaticMarkup(<RegistrationCard a={{ ...a, ...changes }} send={() => {}} project={5} org={3} vi={vn} />);

it('fresh install does not send deployment input, activation flags or secrets', () => {
    const payload = tenantPayload({ organization_id: 3, project_id: 5, apps: [], runs: [] }, a, {
        action: 'install',
        restore: null,
    });
    expect(payload).toEqual({
        organization_id: 3,
        project_id: 5,
        app: a.app,
        catalog_revision: 13,
        org_revision: 8,
        revision: 9,
        change: { action: 'install', restore: null },
    });
    expect(card({})).toContain('Install disabled');
    expect(card({}, true)).toContain('Cài ở trạng thái tắt');
});
it('disables invalid installs and incomplete enable but permits withdrawn existing registrations', () => {
    expect(card({ offered: { ...v, ready: false, state: 'deploying' } })).toMatch(
        /<button[^>]*\sdisabled=""[^>]*>Install disabled/,
    );
    expect(card({ binding: b, current: v })).toMatch(/<button[^>]*\sdisabled=""[^>]*>Enable/);
    const allowed = card({
        binding: { ...b, grants: v.grants, approved_by: 13, secrets: ['token'] },
        current: v,
        complete: true,
        offered: null,
    });
    expect(allowed).toMatch(/<button[^>]*>Enable<\/button>/);
    expect(allowed).not.toMatch(/<button[^>]*\sdisabled=""[^>]*>Enable/);
    expect(allowed).toContain('No data yet');
});
it('does not offer disable or uninstall for a required app or an inherited project', () => {
    const required = card({ binding: { ...b, enabled: true, required: true, policy: 2 }, current: v, required: true });
    expect(required).not.toContain('>Disable<');
    expect(required).not.toContain('>Uninstall<');
    expect(required).toContain('Configuration and consent');
    const inherited = card({ binding: b, current: v, inherited: true });
    expect(inherited).toContain('Block in this project');
    expect(inherited).not.toContain('>Uninstall<');
    expect(inherited).not.toContain('Configuration and consent');
});
it('refuses a lossy integer', () => {
    expect(() => fieldValue({ key: 'max', kind: 'int64', required: true }, '9007199254740993')).toThrow();
});
it('keeps unready release and schema controls closed for System Admin', () => {
    const product: SystemProduct = {
        product: {
            app: a.app,
            publisher: a.publisher,
            revision: 3,
            offered: null,
            target_org: null,
            distributing: false,
            dropping: false,
        },
        releases: [
            {
                id: 1,
                digest: 'f'.repeat(64),
                runtime: 'wasm',
                origin: 'package',
                state: 'failed',
                reconciled: false,
                approved_by: 1,
                manifest: { version: '1.0.0', capabilities: [] },
            },
        ],
        policy: null,
        progress: [],
        installed: [],
        drop_ready: false,
        regions: 1,
    };
    const html = renderToStaticMarkup(<SystemCard item={product} vi={false} />);
    expect(html).toMatch(/<button[^>]*\sdisabled=""[^>]*>Offer for new installs/);
    expect(html).toMatch(/<button[^>]*\sdisabled=""[^>]*>Request schema deletion/);
    expect(html).not.toContain('Apply to every organization');
});

it('offers Test Cases execution only on pending, identified retention requests', () => {
    const region = {
        id: 41,
        records: 4,
        revision: 3,
        schema_version: 1,
        kv_version: 1,
        state: 'retained',
        status: 'pending',
        operation: 'export',
        request_id: 21,
    };
    const app = { app: 'test-cases', regions: [region] };
    expect(card(app)).toContain('Download region JSON');
    expect(card({ ...app, regions: [{ ...region, operation: 'purge' }] })).toContain('Erase this region');
    expect(card({ ...app, regions: [{ ...region, operation: 'purge' }] }, true)).toContain('Xóa vùng dữ liệu này');
    expect(card({ ...app, app: 'other' })).not.toContain('Download region JSON');
    for (const change of [{ request_id: 0 }, { request_id: null }, { status: 'done' }, { operation: 'detach' }]) {
        expect(card({ ...app, regions: [{ ...region, ...change }] })).not.toContain('Download region JSON');
    }
});

it('allows additive Test Cases restores in both directions without bypassing version or readiness checks', () => {
    function button(app: string, retained: number, schema: number, change: Partial<AppVersion> = {}) {
        const html = card({
            app,
            offered: { ...v, runtime: 'wasm', schema, ...change },
            regions: [
                {
                    id: 8,
                    records: 4,
                    revision: 2,
                    schema_version: retained,
                    kv_version: 1,
                    state: 'retained',
                    status: null,
                    operation: null,
                },
            ],
        });
        const match = html.match(/<button([^>]*)>Restore disabled<\/button>/);
        expect(match).not.toBeNull();
        return match?.[1];
    }
    const disabled = /\sdisabled=""/;
    expect(button('test-cases', 1, 2)).not.toMatch(disabled);
    expect(button('test-cases', 2, 1)).not.toMatch(disabled);
    expect(button('other', 1, 1)).not.toMatch(disabled);
    expect(button('other', 1, 2)).toMatch(disabled);
    expect(button('test-cases', 1, 3)).toMatch(disabled);
    expect(button('test-cases', 3, 2)).toMatch(disabled);
    expect(button('test-cases', 1, 2, { kv: 2 })).toMatch(disabled);
    expect(button('test-cases', 1, 2, { ready: false })).toMatch(disabled);
});
