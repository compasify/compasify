import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it, vi } from 'vite-plus/test';
import { RegistrationCard } from '@/components/integrations/ManagedApps';
import { TestCasesRetention } from '@/components/integrations/TestCasesRetention';
import { SystemCard, type SystemProduct } from '@/pages/Admin/SystemApps';
import type { AppVersion, ManagedApp, Registration } from '@/types/integrations';
import { tenantHttpAvailable } from '../appHttp';
import { credentialChanges, fieldValue, tenantPayload } from '../managedApps';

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
    const required = card({
        binding: { ...b, enabled: true, required: true, policy: 2 },
        current: v,
        required: true,
    });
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
    expect(html).not.toContain('Request schema deletion');
    const supported = { ...product, product: { ...product.product, app: 'test-cases' } };
    expect(renderToStaticMarkup(<SystemCard item={supported} vi={false} />)).toMatch(
        /<button[^>]*\sdisabled=""[^>]*>Request schema deletion/,
    );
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

it('offers retention operations only when the host can finish them', () => {
    const regions = [
        {
            id: 8,
            records: 4,
            revision: 2,
            schema_version: 1,
            kv_version: 1,
            state: 'retained',
            status: null,
            operation: null,
        },
    ];
    const sync = card({ regions });
    expect(sync).not.toContain('Request export');
    expect(sync).not.toContain('Request purge');
    expect(sync).toContain('Restore disabled');
    const cases = card({ app: 'test-cases', regions });
    expect(cases).toContain('Request export');
    expect(cases).toContain('Request purge');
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

const endpoint = { key: 'endpoint', kind: 'https_origin', required: true } as const;
const outbound: AppVersion = {
    ...v,
    runtime: 'wasm',
    http_supported: true,
    config: [endpoint],
    grants: ['http:outbound'],
    outbound: [{ destination: { config: { key: 'endpoint' } }, secret_ref: 'token' }],
};

it('reviews HTTPS destinations before installing and distinguishes offered and inherited releases', () => {
    const offered = {
        ...outbound,
        version: '2.0.0',
        outbound: [{ destination: { https: { host: 'api.example.com', port: 8443 } }, secret_ref: null }],
    };
    const app = {
        app: 'http-probe',
        offered,
        current: outbound,
        binding: { ...b, config: { endpoint: 'https://org.example.com' } },
        inherited: true,
    };
    const html = card(app);
    expect(html).toContain('Per-installation HTTPS origin');
    expect(html).toContain('https://api.example.com:8443');
    expect(html).toContain('No credential');
    expect(html).toContain('Host credential key');
    expect(html.indexOf('https://api.example.com:8443')).toBeLessThan(html.indexOf('Install disabled'));
    expect(html).not.toContain('org.example.com');
    expect(html).not.toContain('name="secret:token"');
    expect(card(app, true)).toContain('Địa chỉ HTTPS theo bản cài');
});

it('requires explicit support, valid scopes and matching field declarations; disable and uninstall remain possible', () => {
    const disabled: AppVersion[] = [
        { ...outbound, http_supported: undefined },
        { ...outbound, http_supported: false },
        { ...outbound, outbound: [] },
        { ...outbound, outbound: undefined },
        { ...outbound, grants: [] },
        { ...outbound, config: [] },
        { ...outbound, secrets: [] },
        { ...outbound, outbound: [...(outbound.outbound ?? []), ...(outbound.outbound ?? [])] },
    ];
    for (const version of disabled) {
        expect(tenantHttpAvailable(version)).toBe(false);
        expect(card({ app: 'http-probe', offered: version })).toMatch(
            /<button[^>]*\sdisabled=""[^>]*>Install disabled/,
        );
        const app = { app: 'http-probe', offered: null, current: version, binding: b, complete: true };
        expect(card(app)).toMatch(/<button[^>]*\sdisabled=""[^>]*>Enable/);
        const html = card({ ...app, binding: { ...b, enabled: true } });
        expect(html).toContain('>Disable<');
        expect(html).toContain('>Uninstall<');
        expect(html).not.toContain('name="secret:token"');
    }
    expect(tenantHttpAvailable(outbound)).toBe(true);
    expect(tenantHttpAvailable(v)).toBe(true);
});

it('shows only credential presence, approved origin and re-entry guidance to the owning installation', () => {
    const app = {
        app: 'http-probe',
        current: outbound,
        offered: null,
        binding: {
            ...b,
            config: { endpoint: 'https://docs.example.com', token: 'omitted-metadata' },
            secrets: ['token'],
        },
    };
    const html = card(app);
    expect(html).toContain('https://docs.example.com');
    expect(html).toContain('Leave blank to keep');
    expect(html).toContain('token * · Set');
    expect(html).toMatch(/<input[^>]*type="password"[^>]*autoComplete="new-password"/i);
    expect(html).not.toMatch(/<input[^>]*type="password"[^>]*value=/);
    expect(html).not.toContain('omitted-metadata');
    expect(card(app, true)).toContain('Để trống để giữ');
    expect(card(app, true)).toContain('Đã đặt');
});

it('distinguishes keeping, clearing and replacing a declared credential', () => {
    const form = new FormData();
    form.set('secret:token', '');
    form.set('secret:unrelated', 'ignored');
    expect(credentialChanges(outbound.secrets, form)).toEqual({});
    form.set('clear:token', 'on');
    expect(credentialChanges(outbound.secrets, form)).toEqual({ token: null });
    form.set('secret:token', 'placeholder');
    expect(() => credentialChanges(outbound.secrets, form)).toThrow('conflicting-secret');
    form.delete('clear:token');
    expect(Object.keys(credentialChanges(outbound.secrets, form))).toEqual(['token']);
});

it('only confirms canonical tenant origins; optional omission stays distinct from a URL', () => {
    expect(fieldValue(endpoint, '')).toBeUndefined();
    for (const value of ['https://api.example.com', 'https://api.example.com:8443'])
        expect(fieldValue(endpoint, value)).toBe(value);
    for (const value of [
        'https://api.example.com:443',
        'https://api.example.com/',
        'https://api.example.com/path',
        'http://api.example.com',
        'https://api.example.com?view=full',
    ]) {
        expect(() => fieldValue(endpoint, value)).toThrow('invalid-origin');
    }
});

it('blocks distribution without host verification and never auto-consents to network grants', () => {
    const product: SystemProduct = {
        product: {
            app: 'http-probe',
            publisher: 'compasify',
            revision: 2,
            offered: 42,
            target_org: null,
            distributing: true,
            dropping: false,
        },
        releases: [
            {
                id: 42,
                digest: '1'.repeat(64),
                runtime: 'wasm',
                origin: 'package',
                state: 'ready',
                reconciled: true,
                approved_by: 5,
                manifest: { version: '1.0.0', capabilities: outbound.grants, outbound: outbound.outbound },
            },
        ],
        policy: null,
        progress: [],
        installed: [],
        drop_ready: false,
        regions: 0,
    };
    const blocked = renderToStaticMarkup(<SystemCard item={product} vi={false} />);
    expect(blocked).toMatch(/<button[^>]*\sdisabled=""[^>]*>Offer for new installs/);
    expect(blocked).not.toContain('Apply to every organization');
    expect(blocked).toContain('Close new installs');
    product.releases[0].http_supported = true;
    const approved = renderToStaticMarkup(<SystemCard item={product} vi={false} />);
    expect(approved).toContain('Apply to every organization');
    expect(approved).toMatch(/<input[^>]*type="checkbox"[^>]*disabled=""[^>]*\/> Approve requested rights/);
});

it('offers exact self-build approval without attesting the publisher or offering missing binaries', () => {
    const digest = 'a'.repeat(64);
    const fixture: SystemProduct = {
        product: {
            app: 'test-cases',
            publisher: 'compasify',
            revision: 1,
            offered: null,
            target_org: null,
            distributing: false,
            dropping: false,
            native_build: {
                digest,
                origin: 'self_build',
                verified: false,
                version: '1.0.0',
                capabilities: ['database:read'],
                supported: true,
            },
        },
        releases: [],
        policy: null,
        progress: [],
        installed: [],
        regions: 0,
        drop_ready: false,
    };
    const render = (vi = false) => renderToStaticMarkup(<SystemCard item={fixture} vi={vi} />);
    expect(render()).toContain('Approve this build');
    expect(render(true)).toContain('chưa xác minh nhà phát hành');
    expect(render()).toContain(digest);
    fixture.releases.push({
        digest,
        id: 7,
        runtime: 'native',
        state: 'ready',
        origin: 'self',
        in_binary: false,
        manifest: { version: '1.0.0', capabilities: ['database:read'] },
        approved_by: 9,
        reconciled: true,
    });
    expect(render()).not.toContain('Approve this build');
    expect(render()).toMatch(/<button[^>]*disabled=""[^>]*>Offer for new installs/);
    expect(render(true)).toContain('Dữ liệu vẫn được giữ');
});

it('renders TestCasesRetention actions for valid requests in EN and VI and hides invalid requests', () => {
    expect(renderToStaticMarkup(<TestCasesRetention request={0} operation="export" label="Org" vi={false} />)).toBe('');
    expect(renderToStaticMarkup(<TestCasesRetention request={-1} operation="purge" label="Org" vi={false} />)).toBe('');
    expect(
        renderToStaticMarkup(<TestCasesRetention request={7} operation="export" label="Org" vi={false} />),
    ).toContain('Download region JSON');
    expect(renderToStaticMarkup(<TestCasesRetention request={7} operation="export" label="Org" vi={true} />)).toContain(
        'Tải JSON vùng dữ liệu',
    );
    expect(renderToStaticMarkup(<TestCasesRetention request={7} operation="purge" label="Org" vi={false} />)).toContain(
        'Erase this region',
    );
    expect(
        renderToStaticMarkup(<TestCasesRetention request={7} operation="drop_schema" label="Org" vi={true} />),
    ).toContain('Xóa toàn bộ lược đồ dùng chung');
});
