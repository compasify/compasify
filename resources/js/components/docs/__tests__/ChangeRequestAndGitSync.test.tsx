import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { ChangeRequestPanel } from '@/components/docs/ChangeRequestPanel';
import { GitSyncSettingsTab } from '@/components/docs/GitSyncSettingsTab';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, className }: { href: string; children: ReactNode; className?: string }) => (
        <a href={href} className={className}>
            {children}
        </a>
    ),
}));

vi.mock('@laravel/echo-react', () => ({
    echoIsConfigured: () => false,
    useEcho: vi.fn(),
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        locale: 'en',
        t: (key: string, params?: Record<string, unknown>) => (params ? `${key}:${JSON.stringify(params)}` : key),
    }),
}));

vi.mock('@/components/ui/sheet', () => ({
    Sheet: ({ open, children }: { open: boolean; children: ReactNode }) => (open ? <div>{children}</div> : null),
    SheetContent: ({ children }: { children: ReactNode }) => <div data-testid="cr-sheet-content">{children}</div>,
    SheetHeader: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    SheetTitle: ({ children }: { children: ReactNode }) => <h2>{children}</h2>,
    SheetDescription: ({ children }: { children: ReactNode }) => <p>{children}</p>,
}));

vi.mock('@/components/editor/TipTapEditor', () => ({
    TipTapEditor: () => <div data-testid="mock-tiptap-editor" />,
}));

describe('ChangeRequestPanel and GitSyncSettingsTab', () => {
    it('renders ChangeRequestPanel with list view, create button for editors, and hides create for viewers', () => {
        const editorHtml = renderToStaticMarkup(
            <ChangeRequestPanel
                open={true}
                onOpenChange={vi.fn()}
                page={{
                    id: 15,
                    title: 'Production Architecture',
                    content_version: 3,
                    can: { edit: true, approve: true },
                }}
                canEdit={true}
                canApproveOrMerge={true}
            />,
        );
        expect(editorHtml).toContain('data-testid="cr-sheet-content"');
        expect(editorHtml).toContain('docs.changeRequests.title');
        expect(editorHtml).toContain('docs.changeRequests.newButton');

        const viewerHtml = renderToStaticMarkup(
            <ChangeRequestPanel
                open={true}
                onOpenChange={vi.fn()}
                page={{
                    id: 15,
                    title: 'Production Architecture',
                    content_version: 3,
                    can: { edit: false, approve: false },
                }}
                canEdit={false}
                canApproveOrMerge={false}
            />,
        );
        expect(viewerHtml).toContain('data-testid="cr-sheet-content"');
        expect(viewerHtml).not.toContain('docs.changeRequests.newButton');

        const closedHtml = renderToStaticMarkup(
            <ChangeRequestPanel
                open={false}
                onOpenChange={vi.fn()}
                page={{ id: 15, title: 'Production Architecture' }}
            />,
        );
        expect(closedHtml).toBe('');
    });

    it('renders GitSyncSettingsTab safely without exposing secrets', () => {
        const html = renderToStaticMarkup(
            <GitSyncSettingsTab
                space={{
                    id: 8,
                    key: 'ENG',
                    name: 'Engineering',
                    archived_at: null,
                }}
                canManage={true}
            />,
        );
        expect(html).toBeTruthy();
        expect(html).not.toContain('access_token_ciphertext');
        expect(html).not.toContain('webhook_secret_ciphertext');
    });

    it('hides ChangeRequestPanel create action when page is archived', () => {
        const html = renderToStaticMarkup(
            <ChangeRequestPanel
                open={true}
                onOpenChange={() => {}}
                page={{
                    id: 12,
                    title: 'Runbook',
                    content_version: 3,
                    is_locked: false,
                    is_archived: true,
                    locked_at: null,
                    archived_at: '2026-01-01T00:00:00Z',
                    content_json: { type: 'doc', content: [] },
                    can: { edit: true, approve: true, merge_change_requests: true },
                }}
                canEdit={true}
                canApproveOrMerge={true}
                isGuest={false}
                currentUserId={1}
            />,
        );
        expect(html).toContain('data-testid="cr-sheet-content"');
        expect(html).not.toContain('docs.changeRequests.newButton');
    });
});
