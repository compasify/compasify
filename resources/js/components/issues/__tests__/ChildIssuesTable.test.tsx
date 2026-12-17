import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import type { UserSummary } from '@/types/auth';
import type { IssueMetadata, IssuePermissions, IssueSummaryDto } from '@/types/issue';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children, ...rest }: { href: string; children?: React.ReactNode }) => (
        <a href={href} {...rest}>
            {children}
        </a>
    ),
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({
        t: (key: string, params?: Record<string, string | number>) =>
            params ? `${key}:${JSON.stringify(params)}` : key,
        locale: 'en',
    }),
}));

import {
    ChildIssuesTable,
    DEFAULT_CHILD_COLUMNS,
    formatDurationMinutes,
    MAX_CHILD_COLUMNS,
    normalizeChildColumns,
    toggleChildColumn,
} from '../ChildIssuesTable';

const user: UserSummary = {
    id: 1,
    name: 'Ada Lovelace',
    email: 'ada@example.com',
    avatar_url: null,
    job_title: null,
    department: null,
    timezone: 'UTC',
    locale: 'en',
    theme: 'light',
    email_verified_at: null,
    active_organization_id: 1,
    has_password: true,
    provider: null,
};

const metadata: IssueMetadata = {
    issueTypes: [
        {
            id: 2,
            organization_id: 1,
            name: 'Sub-task',
            slug: 'sub-task',
            description: null,
            icon: 'subtask',
            color: '#4BADE8',
            hierarchy_level: 0,
            is_subtask: true,
            is_system: true,
        },
    ],
    statuses: [
        {
            id: 1,
            organization_id: 1,
            name: 'In Progress',
            slug: 'in-progress',
            category: 'in_progress',
            description: null,
            is_system: true,
        },
    ],
    priorities: [
        {
            id: 1,
            organization_id: 1,
            name: 'High',
            slug: 'high',
            rank: 1,
            color: '#E5493A',
            icon: 'high',
            is_default: false,
        },
    ],
    resolutions: [],
    labels: [],
    components: [],
    versions: [],
    users: [user],
    teams: [],
    epics: [],
    projects: [],
    sprints: [],
    customFields: [],
    securityLevels: [],
};

const permissions: IssuePermissions = {
    canEdit: true,
    canDelete: true,
    canAssign: true,
    canTransition: true,
    canComment: true,
    canWork: true,
    canManageWatchers: true,
    canLink: true,
};

const childRow: IssueSummaryDto = {
    id: 101,
    key: 'ACME-479',
    summary: 'Fix GPS tracking interval',
    issue_type: metadata.issueTypes[0],
    status: metadata.statuses[0],
    priority: metadata.priorities[0],
    assignee: user,
    story_points: 3,
    parent_id: 10,
    epic_id: null,
    updated_at: '2026-12-17T00:00:00Z',
    reporter: user,
    description_excerpt: 'Device reports stale coordinates',
    is_flagged: true,
    due_date: '2026-12-30',
    created_at: '2026-12-10T00:00:00Z',
    sigma_original_estimate_minutes: 480,
    sigma_remaining_estimate_minutes: 120,
    sigma_time_spent_minutes: 360,
    sigma_progress_pct: 75,
    comments_count: 4,
    confluence_count: 2,
    dev_links_count: 3,
    linked_issues_count: 1,
    agent_sessions_count: 2,
    components: [{ id: 1, project_id: 3, name: 'Mobile', description: null, lead_id: null }],
    fix_versions: [{ id: 1, project_id: 3, name: 'v2.1', description: null, status: 'unreleased' }],
    labels: [{ id: 1, organization_id: 1, name: 'gps', color: null }],
};

describe('ChildIssuesTable column selection & formatting', () => {
    it('enforces max 7 columns and minimum 1 column', () => {
        expect(DEFAULT_CHILD_COLUMNS).toHaveLength(6);
        const seven = toggleChildColumn(DEFAULT_CHILD_COLUMNS, 'sigma_progress');
        expect(seven).toHaveLength(MAX_CHILD_COLUMNS);
        expect(seven).toContain('sigma_progress');

        // Attempting to add an 8th column is blocked
        const stillSeven = toggleChildColumn(seven, 'sigma_remaining');
        expect(stillSeven).toHaveLength(MAX_CHILD_COLUMNS);
        expect(stillSeven).not.toContain('sigma_remaining');

        // Removing down to 1 works, but removing the last column is blocked
        const single = toggleChildColumn(['summary'], 'summary');
        expect(single).toEqual(['summary']);
    });

    it('normalizes invalid, duplicate, and oversized saved column arrays', () => {
        const normalized = normalizeChildColumns([
            'summary',
            'unknown_col',
            'summary',
            'sigma_progress',
            'sigma_remaining',
            'sigma_original',
            'sigma_time_spent',
            'comments',
            'components',
            'confluence',
            'created',
        ]);
        expect(normalized).toHaveLength(MAX_CHILD_COLUMNS);
        expect(normalized).not.toContain('unknown_col');
        expect(normalizeChildColumns([])).toEqual(DEFAULT_CHILD_COLUMNS);
    });

    it('formats durations cleanly in Jira d/h/m units', () => {
        expect(formatDurationMinutes(null)).toBe('—');
        expect(formatDurationMinutes(0)).toBe('—');
        expect(formatDurationMinutes(90)).toBe('1h 30m');
        expect(formatDurationMinutes(540)).toBe('1d 1h');
    });

    it('renders default and Σ rollup columns in the table', () => {
        const html = renderToStaticMarkup(
            <ChildIssuesTable
                items={[childRow]}
                visibleColumns={[
                    'key',
                    'summary',
                    'sigma_progress',
                    'sigma_remaining',
                    'sigma_original',
                    'sigma_time_spent',
                    'agent_sessions',
                ]}
                showAll={false}
                onToggleShowAll={() => {}}
                isEpic={false}
                metadata={metadata}
                permissions={permissions}
                updatingChildId={null}
                onSelectChild={() => {}}
                onPatchChild={() => {}}
            />,
        );

        expect(html).toContain('data-testid="child-issues-table"');
        expect(html).toContain('ACME-479');
        expect(html).toContain('75%');
        expect(html).toContain('2h');
        expect(html).toContain('1d');
        expect(html).toContain('6h');
        expect(html).toContain('data-testid="child-col-header-sigma_progress"');
        expect(html).toContain('data-testid="child-col-header-agent_sessions"');
    });
});
