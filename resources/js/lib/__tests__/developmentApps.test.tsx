import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it, vi } from 'vite-plus/test';
import { DevelopmentApps, PreviewFrame } from '@/components/integrations/DevelopmentApps';
import { DevelopmentSetting } from '@/pages/Admin/SystemSettings';
import type { AppCatalog, DevelopmentApp } from '@/types/integrations';
import { developmentCommand, developmentFor, developmentPreview } from '../developmentApps';

vi.mock('@inertiajs/react', () => ({ router: {}, usePage: () => ({ props: { locale: 'en' } }) }));
vi.mock('@/layouts/AppShell', () => ({ AppShell: () => null }));
vi.mock('../http', () => ({ buildJsonHeaders: () => ({}) }));

const item: DevelopmentApp = {
    app: 'timesheet',
    version: '1.0.0-dev.2',
    digest: 'b'.repeat(64),
    revision: 2,
    organization_id: 12,
    installed: false,
    has_panel: true,
};
const catalog: AppCatalog = { organization_id: 12, project_id: null, apps: [], runs: [], development: [item] };
const parent = 'https://app.example.test';
const origin = 'https://panel.example.test';
const panel = origin + '/apps/development/frame/' + '1'.repeat(64);

function render(change: Partial<DevelopmentApp>, vn = false) {
    const data = { ...catalog, development: [{ ...item, ...change }] };
    return renderToStaticMarkup(
        <DevelopmentApps data={data} org={12} project={null} sync={false} vi={vn} reload={() => {}} />,
    );
}

it('keeps the system setting off by default and unavailable without an explicit local host signal', () => {
    const off = renderToStaticMarkup(<DevelopmentSetting vi={false} />);
    expect(off).toContain('Allow unsigned development packages');
    expect(off).toMatch(/<button[^>]+aria-checked="false"[^>]+disabled=""/);
    const available = renderToStaticMarkup(<DevelopmentSetting vi available enabled />);
    expect(available).toContain('Cho phép gói phát triển chưa ký');
    expect(available).toContain('aria-checked="true"');
    expect(available).not.toMatch(/<button[^>]+disabled=""/);
    const revoke = renderToStaticMarkup(<DevelopmentSetting vi={false} enabled />);
    expect(revoke).toContain('aria-checked="true"');
    expect(revoke).not.toMatch(/<button[^>]+disabled=""/);
});

it('only displays targeted organization builds in the private apps tab', () => {
    expect(developmentFor(catalog, 12, null, false)).toEqual([item]);
    expect(developmentFor(catalog, 21, null, false)).toEqual([]);
    expect(developmentFor(catalog, 12, 5, false)).toEqual([]);
    expect(developmentFor({ ...catalog, project_id: 5 }, 12, null, false)).toEqual([]);
    expect(developmentFor(catalog, 12, null, true)).toEqual([]);
    expect(render({ organization_id: 21 })).toBe('');
});

it('omits malformed, signed-release and stale scope metadata from development actions', () => {
    for (const change of [
        { version: '1.0.0' },
        { revision: 0 },
        { revision: 1.1 },
        { revision: Number.MAX_SAFE_INTEGER + 1 },
        { digest: 'missing' },
        { app: '' },
        { app: 'not canonical' },
    ]) {
        expect(render(change)).toBe('');
    }
});

it('labels the unsigned build in both languages without consent, distribution or promotion actions', () => {
    const html = render({});
    expect(html).toContain('DEV');
    expect(html).toContain('1.0.0-dev.2');
    expect(html).toContain(item.digest);
    expect(html).toContain('Install for testing');
    expect(html).not.toMatch(/<iframe|>Preview<|>Approve|>Distribute|>Publish|>Enable|>Promote/);
    expect(render({}, true)).toContain('Cài để thử');
    const installed = render({ installed: true });
    expect(installed).toContain('Remove test install');
    expect(installed).toContain('Preview');
    expect(installed).not.toContain('<iframe');
});

it('allows message-only previews without an isolated origin, but locks panel previews until configured', () => {
    const disabled = /<button[^>]*disabled=""[^>]*>Preview<\/button>/;
    expect(render({ installed: true, has_panel: true })).toMatch(disabled);
    const plain = render({ installed: true, has_panel: false });
    expect(plain).not.toMatch(disabled);
    expect(plain).toContain('>Preview</button>');
});

it('sends only the immutable org, app, expected revision and requested action', () => {
    const scope = { app: 'timesheet', organization_id: 12, revision: 2 };
    expect(developmentCommand(item, 'install')).toEqual({ ...scope, install: true });
    expect(developmentCommand({ ...item, installed: true }, 'remove')).toEqual({ ...scope, install: false });
    expect(developmentCommand({ ...item, installed: true }, 'preview')).toEqual(scope);
    expect(() => developmentCommand(item, 'preview')).toThrow();
    expect(() => developmentCommand(item, 'remove')).toThrow();
});

it('allows exactly the configured isolated frame with a bounded token and plain text message', () => {
    expect(developmentPreview({ message: 'OK', panel }, origin, parent)).toEqual({ message: 'OK', panel });
    expect(developmentPreview({ message: 'OK', panel: null }, null, parent)).toEqual({ message: 'OK', panel: null });
    const html = renderToStaticMarkup(<PreviewFrame panel={panel} label="Timesheet" />);
    expect(html).toContain('sandbox="allow-scripts"');
    expect(html).toContain('referrerPolicy="no-referrer"');
    expect(html).not.toMatch(/allow-same-origin|srcDoc|allow-popups|allow-forms/);
});

it('does not render an unapproved origin, a parent-host frame, extra URL parts or non-text output', () => {
    for (const [source, allowed] of [
        [panel, null],
        [panel, parent],
        [panel, 'https://other.example.test'],
        [panel.replace(origin, parent), parent],
        [panel.replace(origin, parent + ':8443'), parent + ':8443'],
        [panel.replace('https:', 'http:'), origin.replace('https:', 'http:')],
        [panel + '?test', origin],
        [panel + '#section', origin],
        [panel.slice(0, -1), origin],
        [panel.replace('/development/', '/example/'), origin],
    ] as const) {
        expect(() => developmentPreview({ message: 'OK', panel: source }, allowed, parent)).toThrow();
    }
    expect(() => developmentPreview({ message: 1, panel }, origin, parent)).toThrow();
    expect(() => developmentPreview({ message: 'X'.repeat(4097), panel }, origin, parent)).toThrow();
});
