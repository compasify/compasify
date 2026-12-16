import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { DocsAiAssistantDrawer } from '@/components/docs/DocsAiAssistantDrawer';
import { en } from '@/i18n/en';
import { vi as viLocale } from '@/i18n/vi';

vi.mock('@inertiajs/react', () => ({
    router: { visit: vi.fn() },
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        locale: 'en',
        t: (key: string) => key,
    }),
}));

vi.mock('@/components/ui/sheet', () => ({
    Sheet: ({ open, children }: { open: boolean; children: ReactNode }) => (open ? <div>{children}</div> : null),
    SheetContent: ({ children, ...rest }: { children: ReactNode } & Record<string, unknown>) => (
        <div {...rest}>{children}</div>
    ),
    SheetHeader: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    SheetTitle: ({ children }: { children: ReactNode }) => <h2>{children}</h2>,
    SheetDescription: ({ children }: { children: ReactNode }) => <p>{children}</p>,
}));

vi.mock('@/components/ui/tabs', () => ({
    Tabs: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    TabsList: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    TabsTrigger: ({ children, ...rest }: { children: ReactNode } & Record<string, unknown>) => (
        <button type="button" {...rest}>
            {children}
        </button>
    ),
    TabsContent: ({ children }: { children: ReactNode }) => <div>{children}</div>,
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
    SelectValue: () => <span>selected</span>,
    SelectContent: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    SelectItem: ({ value, children }: { value: string; children: ReactNode }) => (
        <div data-select-item={value}>{children}</div>
    ),
}));

describe('DocsAiAssistantDrawer', () => {
    it('renders Ask, Summarize, and Memory tabs when AI is enabled on a project page', () => {
        const html = renderToStaticMarkup(
            <DocsAiAssistantDrawer
                open={true}
                onOpenChange={vi.fn()}
                aiEnabled={true}
                spaceId={5}
                projectId={9}
                page={{ id: 42, title: 'Architecture RFC', project_id: 9, url: '/projects/9/docs/42' }}
                versions={[
                    { id: 1, version_number: 1, reason: 'manual', created_at: '2026-12-15T00:00:00Z' } as never,
                    { id: 2, version_number: 2, reason: 'manual', created_at: '2026-12-16T00:00:00Z' } as never,
                ]}
                canCreateMemory={true}
            />,
        );

        expect(html).toContain('data-testid="docs-ai-assistant-drawer"');
        expect(html).toContain('data-testid="docs-ai-tab-ask"');
        expect(html).toContain('data-testid="docs-ai-tab-summarize"');
        expect(html).toContain('data-testid="docs-ai-tab-memory"');
        expect(html).toContain('data-testid="docs-ai-ask-input"');
        expect(html).toContain('data-testid="docs-ai-summarize-btn"');
        expect(html).toContain('data-testid="docs-ai-summarize-diff-btn"');
        expect(html).toContain('data-testid="docs-ai-add-memory-btn"');
        expect(html).not.toContain('data-testid="docs-ai-disabled-notice"');
        expect(html).not.toMatch(/<select[\s>]/i);
    });

    it('shows disabled notice when AI is disabled and hides nothing when closed', () => {
        const disabledHtml = renderToStaticMarkup(
            <DocsAiAssistantDrawer open={true} onOpenChange={vi.fn()} aiEnabled={false} />,
        );
        expect(disabledHtml).toContain('data-testid="docs-ai-disabled-notice"');
        expect(disabledHtml).not.toContain('data-testid="docs-ai-ask-input"');

        const closedHtml = renderToStaticMarkup(
            <DocsAiAssistantDrawer open={false} onOpenChange={vi.fn()} aiEnabled={true} />,
        );
        expect(closedHtml).toBe('');
    });

    it('keeps EN and VI i18n parity for docs.ai keys', () => {
        const enKeys = Object.keys(en.docs.ai).sort();
        const viKeys = Object.keys(viLocale.docs.ai).sort();
        expect(viKeys).toEqual(enKeys);
    });
});
