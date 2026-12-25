import { Head, Link, router, usePage } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import { useEffect, useRef } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { DynamicTableLens } from '@/components/issues/DynamicTableLens';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { openIssueCreate } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { ProjectIssuesTablePageProps } from '@/types/views';

export default function ProjectIssues({
    project,
    issues,
    totalCount,
    hasMore,
    canCreate,
    canEdit,
    canAssign,
    canTransition,
    canDelete = false,
    canManageSprints = false,
    canLink = false,
    canComment = false,
    canWork = false,
    activeFilterLabel,
    issueTypes,
    statuses,
    priorities,
    resolutions = [],
    users,
    teams,
    sprints,
    labels,
    epics,
    customFields,
    savedTableViews,
}: ProjectIssuesTablePageProps) {
    const { t } = useTranslation();
    const pageUrl = usePage().url;
    const requestQuery = new URLSearchParams(pageUrl.split('?')[1]);
    const tableQuery = new URLSearchParams();
    for (const key of ['component_id', 'fix_version_id', 'q']) {
        const value = requestQuery.get(key);
        if (value) tableQuery.set(key, value);
    }
    const hasLinkedFilter = tableQuery.has('component_id') || tableQuery.has('fix_version_id');
    const handleOpenCreate = () => openIssueCreate({ projectId: project.id, redirect_back: true });

    // A bulk change sends one event per issue; reload once for the whole burst.
    const reloadTimer = useRef<number | undefined>(undefined);
    useEcho(`projects.${project.id}.board`, ['BoardCardMoved', 'SprintUpdated'], () => {
        window.clearTimeout(reloadTimer.current);
        reloadTimer.current = window.setTimeout(() => {
            router.reload({ only: ['issues', 'totalCount', 'hasMore', 'sprints'] });
        }, 300);
    });
    useEffect(() => () => window.clearTimeout(reloadTimer.current), []);

    const hasRows = totalCount > 0 || issues.length > 0;

    return (
        <ProjectLayout project={project} tabs wide fitViewport={hasRows} activeTab="issues">
            <Head title={`${project.key} · ${t('projects.issuesListTitle')}`} />
            <div className={hasRows ? 'flex min-h-0 flex-1 flex-col gap-3' : 'space-y-4'}>
                {hasLinkedFilter && (
                    <div className="flex shrink-0 items-center justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-sm text-[var(--text-secondary)]">
                        <span>
                            {t(tableQuery.has('component_id') ? 'agile.components.title' : 'agile.releases.title')}
                            {activeFilterLabel ? `: ${activeFilterLabel}` : ''}
                        </span>
                        <Button asChild size="sm" variant="outline">
                            <Link href={`/projects/${project.id}/issues`}>{t('agile.clearLinkedFilter')}</Link>
                        </Button>
                    </div>
                )}
                {totalCount === 0 && issues.length === 0 ? (
                    <EmptyState
                        variant="issues"
                        title={t(hasLinkedFilter ? 'common.noResults' : 'projects.noIssuesYet')}
                        description={hasLinkedFilter ? undefined : t('empty.backlog.description')}
                        actionLabel={canCreate && !hasLinkedFilter ? t('projects.createIssue') : undefined}
                        onAction={canCreate && !hasLinkedFilter ? handleOpenCreate : undefined}
                    />
                ) : (
                    <DynamicTableLens
                        project={project}
                        issues={issues}
                        totalCount={totalCount}
                        canManageSprints={canManageSprints}
                        hasMore={hasMore}
                        tableQuery={tableQuery.toString()}
                        canEdit={canEdit}
                        canAssign={canAssign}
                        canTransition={canTransition}
                        canDelete={canDelete}
                        canLink={canLink}
                        canComment={canComment}
                        canWork={canWork}
                        issueTypes={issueTypes}
                        statuses={statuses}
                        priorities={priorities}
                        resolutions={resolutions}
                        users={users}
                        teams={teams}
                        sprints={sprints}
                        labels={labels}
                        epics={epics}
                        customFields={customFields}
                        savedTableViews={savedTableViews}
                        onOpenCreate={canCreate ? handleOpenCreate : undefined}
                    />
                )}
            </div>
        </ProjectLayout>
    );
}
