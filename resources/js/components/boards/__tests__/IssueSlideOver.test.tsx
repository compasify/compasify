import { isValidElement, type ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { BoardIssueDto } from '@/types/board';
import { IssueSlideOver } from '../IssueSlideOver';

let capturedDialogContent: ReactNode = null;

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({ locale: 'en', t: (key: string) => key }),
}));

vi.mock('@/components/ui/dialog', () => ({
    Dialog: ({ open, children }: { open: boolean; children: ReactNode }) => (open ? <div>{children}</div> : null),
    DialogContent: ({ children, ...rest }: { children: ReactNode } & Record<string, unknown>) => {
        capturedDialogContent = children;
        return <div {...rest}>{children}</div>;
    },
    DialogTitle: ({ children }: { children: ReactNode }) => <h2>{children}</h2>,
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
    SelectValue: ({ placeholder }: { placeholder?: string }) => <span>{placeholder ?? 'selected'}</span>,
    SelectContent: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    SelectItem: ({ value, children }: { value: string; children: ReactNode }) => (
        <div data-select-item={value}>{children}</div>
    ),
}));

vi.mock('@/components/editor/TipTapEditor', () => ({
    TipTapEditor: () => <div data-testid="mock-editor" />,
    TipTapRenderer: ({ fallbackText }: { fallbackText?: string | null }) => <div>{fallbackText}</div>,
}));

vi.mock('@/components/issues/IssueChecklistPanel', () => ({
    IssueChecklistPanel: () => <div data-testid="mock-checklist" />,
}));

vi.mock('@/components/issues/IssueActivityPanel', () => ({
    IssueActivityPanel: ({ issueId }: { issueId: number }) => <div data-testid="mock-activity">{issueId}</div>,
}));

vi.mock('../TransitionScreenModal', () => ({
    TransitionScreenModal: () => null,
}));

function findDuplicateSiblingKeys(node: ReactNode, duplicates: string[] = []): string[] {
    if (Array.isArray(node)) {
        const seen = new Set<string>();
        for (const child of node) {
            if (isValidElement(child) && child.key !== null) {
                const key = String(child.key);
                if (seen.has(key)) duplicates.push(key);
                seen.add(key);
            }
            findDuplicateSiblingKeys(child, duplicates);
        }
        return duplicates;
    }
    if (isValidElement<{ children?: ReactNode }>(node) && node.props.children !== undefined) {
        findDuplicateSiblingKeys(node.props.children, duplicates);
    }
    return duplicates;
}

const issueFixture: BoardIssueDto = {
    id: 2160,
    project_id: 3,
    key: 'PRJ-2160',
    summary: 'Preview issue',
    description_text: 'Description',
    issue_type_id: 1,
    status_id: 1,
    priority_id: 1,
    resolution_id: null,
    assignee_id: null,
    team_id: null,
    reporter_id: 1,
    parent_id: null,
    epic_id: null,
    sprint_id: null,
    rank: '0|hzzzzz:',
    story_points: null,
    due_date: null,
    start_date: null,
    updated_at: '2026-12-17T00:00:00Z',
    issue_type: {
        id: 1,
        organization_id: 1,
        name: 'Task',
        slug: 'task',
        icon: 'check-square',
        color: '#2563eb',
        description: null,
        hierarchy_level: 1,
        is_subtask: false,
        is_system: true,
    },
    status: {
        id: 1,
        organization_id: 1,
        name: 'To Do',
        slug: 'to-do',
        category: 'to_do',
        description: null,
        is_system: true,
    },
    priority: {
        id: 1,
        organization_id: 1,
        name: 'Medium',
        slug: 'medium',
        icon: 'equal',
        color: '#f59e0b',
        rank: 2,
        is_default: true,
    },
    assignee: null,
    labels: [],
    components: [],
    fix_versions: [],
    epic: null,
    is_blocked: false,
    is_flagged: false,
    subtask_count: 0,
    available_transitions: [],
};

describe('IssueSlideOver', () => {
    it('renders without duplicate sibling React keys for the issue panels', () => {
        capturedDialogContent = null;
        const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
        try {
            const html = renderToStaticMarkup(
                <IssueSlideOver
                    open
                    issue={issueFixture}
                    description={{ document: null, version: 1 }}
                    metadata={{
                        users: [],
                        priorities: [issueFixture.priority],
                        resolutions: [],
                        teams: [],
                        components: [],
                        versions: [],
                        epics: [],
                        customFields: [],
                    }}
                    permissions={{
                        canEdit: true,
                        canAssign: true,
                        canTransition: true,
                        canManageSprints: true,
                    }}
                    onClose={vi.fn()}
                    onUpdated={vi.fn()}
                />,
            );

            expect(html).toContain('PRJ-2160');
            expect(html).toContain('data-testid="mock-activity"');
            expect(findDuplicateSiblingKeys(capturedDialogContent)).toEqual([]);
            expect(errorSpy).not.toHaveBeenCalled();
        } finally {
            errorSpy.mockRestore();
        }
    });
});
