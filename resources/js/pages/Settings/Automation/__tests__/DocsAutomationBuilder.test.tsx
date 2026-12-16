import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import {
    DOCS_ACTION_TYPES,
    DOCS_CONDITION_TYPES,
    DOCS_TRIGGER_TYPES,
    DocsActionFields,
    DocsConditionFields,
    DocsTriggerFields,
    defaultDocsAction,
    defaultDocsCondition,
} from '@/components/automation/DocsAutomationFields';
import { en } from '@/i18n/en';
import { vi as viLocale } from '@/i18n/vi';
import AutomationBuilder from '../Builder';

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
    router: { post: vi.fn(), patch: vi.fn(), visit: vi.fn() },
    usePage: () => ({ props: { auth: { user: { id: 1, name: 'Owner' } } } }),
}));

vi.mock('@/layouts/OrgAdminLayout', () => ({
    OrgAdminLayout: ({ children }: { children: ReactNode }) => <main>{children}</main>,
}));

vi.mock('@/layouts/ProjectLayout', () => ({
    ProjectLayout: ({ children }: { children: ReactNode }) => <main>{children}</main>,
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        locale: 'en',
        t: (key: string) => key,
    }),
}));

vi.mock('@/components/ui/select', () => ({
    Select: ({ value, children }: { value?: string; children: ReactNode }) => (
        <div data-select-value={value}>{children}</div>
    ),
    SelectTrigger: ({ children, ...rest }: { children: ReactNode } & Record<string, unknown>) => (
        <button type="button" {...rest}>
            {children}
        </button>
    ),
    SelectValue: ({ placeholder }: { placeholder?: string }) => <span>{placeholder ?? 'value'}</span>,
    SelectContent: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    SelectItem: ({ value, children }: { value: string; children: ReactNode }) => (
        <div data-select-item={value}>{children}</div>
    ),
}));

const sampleMetadata = {
    statuses: [{ id: 1, name: 'Done', slug: 'done', category: 'done' }],
    priorities: [{ id: 1, name: 'High', slug: 'high', color: '#ff0000' }],
    groups: [],
    roles: [],
    users: [{ id: 1, name: 'Owner', email: 'owner@example.com' }],
    spaces: [{ id: 10, key: 'ENG', name: 'Engineering', kind: 'workspace', project_id: null }],
    pageLabels: [{ id: 20, name: 'stale', color: '#D93F0B' }],
    pageTemplates: [{ id: 30, name: 'Retro Template', slug: 'retro-tpl', category: 'retro', space_id: 10 }],
} as never;

describe('DocsAutomationBuilder', () => {
    it('renders Docs triggers, conditions, and actions in AutomationBuilder without raw <select>', () => {
        const html = renderToStaticMarkup(
            <AutomationBuilder
                project={null}
                rule={{
                    id: 5,
                    organization_id: 1,
                    project_id: null,
                    name: 'Mark Stale Docs',
                    description: 'Flag docs > 180 days',
                    is_enabled: true,
                    trigger_type: 'page.stale',
                    trigger_config: { space_id: 10, days: 180, cooldown_days: 7 },
                    rule_tree: {
                        conditions: [{ type: 'days_since_updated', operator: 'gte', days: 180 }],
                        branches: [],
                        actions: [{ type: 'attach_label', label_id: 20, label_name: '' }],
                    },
                    actor_user_id: 1,
                    condition_count: 0,
                    branch_count: 0,
                    action_count: 2,
                    webhook_token: null,
                    last_triggered_at: null,
                    created_at: '2026-12-16T00:00:00Z',
                    updated_at: '2026-12-16T00:00:00Z',
                }}
                metadata={sampleMetadata}
            />,
        );

        expect(html).toContain('data-testid="automation-builder"');
        expect(html).toContain('data-testid="docs-trigger-fields"');
        expect(html).toContain('data-testid="docs-trigger-stale-days"');
        expect(html).toContain('data-testid="docs-cond-days-stale"');
        expect(html).toContain('data-testid="docs-act-attach-label"');
        expect(html).not.toMatch(/<select[\s>]/i);

        for (const trig of DOCS_TRIGGER_TYPES) {
            expect(html).toContain(`data-select-item="${trig}"`);
        }
        expect(html).toContain('data-select-item="release.published"');
        for (const cond of DOCS_CONDITION_TYPES) {
            expect(html).toContain(`data-select-item="${cond}"`);
        }
        for (const act of DOCS_ACTION_TYPES) {
            expect(html).toContain(`data-select-item="${act}"`);
        }
    });

    it('renders all Docs condition and action builders with defaults', () => {
        const docsMeta = {
            users: [{ id: 1, name: 'Owner', email: 'owner@example.com' }] as never,
            spaces: [{ id: 10, key: 'ENG', name: 'Engineering', kind: 'workspace', project_id: null }],
            pageLabels: [{ id: 20, name: 'retro', color: '#0C66E4' }],
            pageTemplates: [{ id: 30, name: 'Retro Template', slug: 'retro-tpl', category: 'retro', space_id: 10 }],
        };

        for (const condType of DOCS_CONDITION_TYPES) {
            const cond = defaultDocsCondition(condType, docsMeta);
            const html = renderToStaticMarkup(
                <DocsConditionFields cond={cond} metadata={docsMeta} onChange={vi.fn()} />,
            );
            expect(html).toBeTruthy();
        }

        for (const actionType of DOCS_ACTION_TYPES) {
            const act = defaultDocsAction(actionType, docsMeta);
            const html = renderToStaticMarkup(<DocsActionFields act={act} metadata={docsMeta} onChange={vi.fn()} />);
            expect(html).toBeTruthy();
        }

        const trigHtml = renderToStaticMarkup(
            <DocsTriggerFields
                triggerType="page.stale"
                spaceId="10"
                onSpaceIdChange={vi.fn()}
                staleDays="180"
                onStaleDaysChange={vi.fn()}
                cooldownDays="7"
                onCooldownDaysChange={vi.fn()}
                spaces={docsMeta.spaces}
            />,
        );
        expect(trigHtml).toContain('data-testid="docs-trigger-cooldown-days"');
    });

    it('keeps EN and VI i18n parity for docsAutomation keys', () => {
        const enKeys = Object.keys(en.docsAutomation).sort();
        const viKeys = Object.keys(viLocale.docsAutomation).sort();
        expect(viKeys).toEqual(enKeys);
    });
});
