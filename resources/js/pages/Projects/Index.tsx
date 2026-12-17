import { Head, Link, router, usePage } from '@inertiajs/react';
import { ChevronDown, ChevronRight, FolderPlus, Settings, Star } from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { SharedPageProps } from '@/types/auth';
import type { Organization, ProjectListItem } from '@/types/org';

export default function ProjectsIndex({
    organization,
    projects,
}: {
    organization: Organization;
    projects: ProjectListItem[];
}) {
    const { t } = useTranslation();
    const { canCreateProject, starredProjectIds = [] } = usePage<SharedPageProps>().props;
    const starredSet = new Set(starredProjectIds);
    const [collapsedIds, setCollapsedIds] = useState<Set<number>>(() => new Set());

    const toggleCollapse = (projectId: number) => {
        setCollapsedIds((prev) => {
            const next = new Set(prev);
            if (next.has(projectId)) next.delete(projectId);
            else next.add(projectId);
            return next;
        });
    };

    const treeRows = useMemo(() => {
        const byId = new Map<number, ProjectListItem>();
        const childrenMap = new Map<number | null, ProjectListItem[]>();
        for (const p of projects) {
            byId.set(p.id, p);
        }
        const compareProjects = (a: ProjectListItem, b: ProjectListItem) => {
            const aStar = starredSet.has(a.id) ? 1 : 0;
            const bStar = starredSet.has(b.id) ? 1 : 0;
            if (aStar !== bStar) return bStar - aStar;
            return a.name.localeCompare(b.name);
        };
        for (const p of projects) {
            const parentKey = p.parent_project_id && byId.has(p.parent_project_id) ? p.parent_project_id : null;
            const list = childrenMap.get(parentKey) ?? [];
            list.push(p);
            childrenMap.set(parentKey, list);
        }
        for (const list of childrenMap.values()) {
            list.sort(compareProjects);
        }
        const rows: { project: ProjectListItem; depth: number; childCount: number }[] = [];
        const walk = (parentId: number | null, depth: number) => {
            const children = childrenMap.get(parentId) ?? [];
            for (const child of children) {
                const grandChildren = childrenMap.get(child.id) ?? [];
                rows.push({ project: child, depth, childCount: grandChildren.length });
                if (grandChildren.length > 0 && !collapsedIds.has(child.id)) {
                    walk(child.id, depth + 1);
                }
            }
        };
        walk(null, 0);
        return rows;
    }, [projects, starredProjectIds, collapsedIds]);

    const toggleStar = (projectId: number, isStarred: boolean) => {
        if (isStarred) {
            router.delete(`/projects/${projectId}/favorite`, {
                preserveScroll: true,
                onSuccess: () => toast.success(t('projects.menu.unstarredToast')),
            });
        } else {
            router.post(
                `/projects/${projectId}/favorite`,
                {},
                {
                    preserveScroll: true,
                    onSuccess: () => toast.success(t('projects.menu.starredToast')),
                },
            );
        }
    };

    return (
        <AppShell>
            <Head title={t('projects.title')} />
            <div className="space-y-6">
                <div className="flex items-center justify-between">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight">{t('projects.title')}</h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {t('projects.subtitle', { org: organization.name })}
                        </p>
                    </div>
                    {canCreateProject && (
                        <Button asChild size="sm">
                            <Link href="/projects/create">
                                <FolderPlus className="h-4 w-4" />
                                <span>{t('projects.createProject')}</span>
                            </Link>
                        </Button>
                    )}
                </div>

                {projects.length === 0 ? (
                    <EmptyState
                        variant="projects"
                        actionLabel={t('empty.projects.cta')}
                        actionHref={canCreateProject ? '/projects/create' : undefined}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="sticky top-0 z-10 border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="w-10 px-3 py-3" />
                                        <th className="px-4 py-3">{t('projects.nameLabel')}</th>
                                        <th className="px-4 py-3">{t('projects.keyLabel')}</th>
                                        <th className="px-4 py-3">{t('projects.templateLabel')}</th>
                                        <th className="px-4 py-3">{t('projects.leadLabel')}</th>
                                        <th className="px-4 py-3 text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {treeRows.map(({ project: p, depth, childCount }) => {
                                        const isStarred = starredSet.has(p.id);
                                        const isCollapsed = collapsedIds.has(p.id);
                                        return (
                                            <tr key={p.id} className="hover:bg-[var(--bg-surface)]">
                                                <td
                                                    className="px-3 text-center"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    <button
                                                        type="button"
                                                        onClick={() => toggleStar(p.id, isStarred)}
                                                        aria-label={
                                                            isStarred
                                                                ? t('projects.menu.unstarProject')
                                                                : t('projects.menu.starProject')
                                                        }
                                                        title={
                                                            isStarred
                                                                ? t('projects.menu.unstarProject')
                                                                : t('projects.menu.starProject')
                                                        }
                                                        data-testid={`project-star-btn-${p.id}`}
                                                        className="inline-flex h-7 w-7 items-center justify-center rounded-md text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
                                                    >
                                                        <Star
                                                            className={`h-4 w-4 ${
                                                                isStarred
                                                                    ? 'fill-amber-400 text-amber-400'
                                                                    : 'text-[var(--text-muted)]'
                                                            }`}
                                                        />
                                                    </button>
                                                </td>
                                                <td className="px-4" style={{ paddingBlock: 'var(--density-row-py)' }}>
                                                    <div
                                                        className="flex items-center gap-1.5"
                                                        style={{ paddingLeft: `${depth * 20}px` }}
                                                    >
                                                        {childCount > 0 ? (
                                                            <button
                                                                type="button"
                                                                onClick={() => toggleCollapse(p.id)}
                                                                aria-label={
                                                                    isCollapsed
                                                                        ? t('projectTree.expandSubprojects')
                                                                        : t('projectTree.collapseSubprojects')
                                                                }
                                                                className="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
                                                            >
                                                                {isCollapsed ? (
                                                                    <ChevronRight className="h-3.5 w-3.5" />
                                                                ) : (
                                                                    <ChevronDown className="h-3.5 w-3.5" />
                                                                )}
                                                            </button>
                                                        ) : depth > 0 ? (
                                                            <span className="inline-block w-5 shrink-0 text-center text-[var(--text-muted)]">
                                                                └
                                                            </span>
                                                        ) : null}
                                                        <Link
                                                            href={`/projects/${p.id}/issues`}
                                                            className="flex flex-wrap items-center gap-2 font-medium hover:text-[var(--accent-fg)]"
                                                        >
                                                            <ProjectAvatar
                                                                projectId={p.id}
                                                                projectKey={p.key}
                                                                name={p.name}
                                                                color={p.avatar_color}
                                                                avatarUrl={p.avatar_url}
                                                                size="sm"
                                                            />
                                                            <span>{p.name}</span>
                                                            {childCount > 0 && (
                                                                <Badge variant="outline" className="text-[10px]">
                                                                    {t('projectTree.subprojectCount', {
                                                                        count: childCount,
                                                                    })}
                                                                </Badge>
                                                            )}
                                                            {p.inherit_members && p.parent_project_id && (
                                                                <Badge variant="default" className="text-[10px]">
                                                                    {t('projectTree.inheritsMembers')}
                                                                </Badge>
                                                            )}
                                                            {p.archived_at && (
                                                                <Badge variant="warning" className="text-[10px]">
                                                                    {t('projects.archivedBadge')}
                                                                </Badge>
                                                            )}
                                                        </Link>
                                                    </div>
                                                </td>
                                                <td
                                                    className="px-4 font-mono text-xs"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    {p.key}
                                                </td>
                                                <td className="px-4" style={{ paddingBlock: 'var(--density-row-py)' }}>
                                                    <Badge variant={p.template === 'scrum' ? 'primary' : 'default'}>
                                                        {p.template}
                                                    </Badge>
                                                </td>
                                                <td
                                                    className="px-4 text-xs text-[var(--text-secondary)]"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    {p.lead_name || '—'}
                                                </td>
                                                <td
                                                    className="px-4 text-right"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    <Button asChild size="sm" variant="ghost">
                                                        <Link href={`/projects/${p.id}/settings`}>
                                                            <Settings className="h-4 w-4" />
                                                        </Link>
                                                    </Button>
                                                </td>
                                            </tr>
                                        );
                                    })}
                                </tbody>
                            </table>
                        </div>
                    </Card>
                )}
            </div>
        </AppShell>
    );
}
