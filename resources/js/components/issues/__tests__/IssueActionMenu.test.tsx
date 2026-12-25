import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { childIssueTypeId } from '@/lib/project-issue-types';
import type { IssueTypeDto } from '@/types/issue';
import {
    IssueActionMenu,
    type IssueMenuIssue,
    type IssueMenuPermissions,
    type IssueMenuTarget,
} from '../IssueActionMenu';
import { readApiError } from '../issueRequest';
import { editPayload } from '../useIssueActionMenu';

vi.mock('@/i18n', () => ({ useTranslation: () => ({ locale: 'en', t: (key: string) => key }) }));
vi.mock('@/layouts/AppShell', () => ({ openIssueCreate: vi.fn() }));
vi.mock('@/components/boards/TransitionScreenModal', () => ({ TransitionScreenModal: () => null }));
vi.mock('@/components/ui/dropdown-menu', () => {
    const Box = ({ children }: { children?: ReactNode }) => <div>{children}</div>;
    const Item = ({ children, disabled }: { children?: ReactNode; disabled?: boolean }) => (
        <div data-disabled={disabled || undefined}>{children}</div>
    );
    return {
        DropdownMenu: Box,
        DropdownMenuTrigger: () => null,
        DropdownMenuContent: Box,
        DropdownMenuItem: Item,
        DropdownMenuCheckboxItem: Item,
        DropdownMenuRadioGroup: Box,
        DropdownMenuRadioItem: Item,
        DropdownMenuSeparator: () => null,
        DropdownMenuSub: Box,
        DropdownMenuSubContent: Box,
        DropdownMenuSubTrigger: Box,
    };
});

const type = (id: number, hierarchy_level: number, is_subtask = false) =>
    ({ id, slug: `type-${id}`, name: `Type ${id}`, hierarchy_level, is_subtask }) as IssueTypeDto;
const story = type(1, 1);
const epic = type(2, 2);
const subtask = type(3, 0, true);

const issue = {
    id: 7,
    key: 'KAN-7',
    summary: 'Ship it',
    issue_type: story,
    status_id: 1,
    priority_id: 2,
    assignee_id: null,
    epic_id: null,
    sprint_id: 4,
    labels: [{ id: 1, name: 'ui' }],
    is_flagged: false,
    available_transitions: [],
} as unknown as IssueMenuIssue;

const viewer: IssueMenuPermissions = {
    canCreate: false,
    canEdit: false,
    canTransition: false,
    canAssign: false,
    canManageSprints: false,
};
const everything: IssueMenuPermissions = {
    canCreate: true,
    canEdit: true,
    canTransition: true,
    canAssign: true,
    canDelete: true,
    canLink: true,
    canComment: true,
    canWork: true,
    canManageSprints: true,
};

function render(permissions: IssueMenuPermissions, target: Partial<IssueMenuTarget<IssueMenuIssue>> = {}) {
    return renderToStaticMarkup(
        <IssueActionMenu
            target={{ issue, x: 0, y: 0, moves: { top: false, up: false, down: true, bottom: true }, ...target }}
            permissions={permissions}
            options={{
                users: [],
                priorities: [],
                epics: [{ id: 9, key: 'KAN-9', summary: 'Launch' }],
                labels: [],
                sprints: [{ id: 4, name: 'Sprint 4' }] as never,
            }}
            currentUserId={1}
            onAction={() => {}}
            onClose={() => {}}
            onRestoreFocus={() => {}}
        />,
    );
}

describe('issue action menu', () => {
    it('offers a viewer only actions that change nothing', () => {
        const html = render(viewer);
        expect(html).toContain('agile.board.openIssue');
        expect(html).toContain('agile.board.copyKey');
        for (const hidden of [
            'issueMenu.move',
            'agile.board.changeStatus',
            'agile.board.assignee',
            'issues.labels',
            'issues.cloneIssue',
            'issues.archive',
            'agile.board.deleteIssue',
        ]) {
            expect(html).not.toContain(hidden);
        }
    });

    it('offers every action to someone who may do them all', () => {
        const html = render(everything);
        for (const shown of [
            'issueMenu.toTop',
            'Sprint 4',
            'agile.board.changeStatus',
            'Launch',
            'issues.labels',
            'issues.addLink',
            'issues.archive',
            'agile.board.deleteIssue',
        ]) {
            expect(html).toContain(shown);
        }
    });

    it('hides moves a surface cannot make and disables those with nowhere to go', () => {
        const html = render(everything, { moves: { top: false, bottom: true } });
        expect(html).not.toContain('issueMenu.up');
        expect(html).toMatch(/data-disabled="true">(?:(?!<\/div>).)*issueMenu\.toTop/);
    });

    it('does not offer an Epic or a sprint for an Epic', () => {
        const html = render(everything, { issue: { ...issue, issue_type: epic } });
        expect(html).not.toContain('issueMenu.epic');
        expect(html).not.toContain('Sprint 4');
    });
});

describe('issue menu edits', () => {
    it('sends nothing when the current value is chosen again', () => {
        expect(editPayload({ type: 'assign', userId: null }, issue)).toBeNull();
        expect(editPayload({ type: 'priority', priorityId: 2 }, issue)).toBeNull();
        expect(editPayload({ type: 'sprint', sprintId: 4 }, issue)).toBeNull();
    });

    it('sends the new value, including a cleared one', () => {
        expect(editPayload({ type: 'sprint', sprintId: null }, issue)).toEqual({ sprint_id: null });
        expect(editPayload({ type: 'epic', epicId: 9 }, issue)).toEqual({ epic_id: 9 });
        expect(editPayload({ type: 'labels', names: ['ui', 'api'] }, issue)).toEqual({ labels: ['ui', 'api'] });
    });

    it('prefers the field error over the general message', () => {
        expect(readApiError({ message: 'Invalid', errors: { epic_id: ['Pick another Epic'] } }, 'x')).toBe(
            'Pick another Epic',
        );
        expect(readApiError(null, 'fallback')).toBe('fallback');
    });
});

describe('child issue type', () => {
    const types = [story, epic, subtask];
    it('follows the parent level', () => {
        expect(childIssueTypeId(types, epic)).toBe(story.id);
        expect(childIssueTypeId(types, story)).toBe(subtask.id);
        expect(childIssueTypeId(types, subtask)).toBeUndefined();
    });
});
