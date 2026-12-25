import { router, usePage } from '@inertiajs/react';
import {
    Activity,
    BarChart3,
    CalendarDays,
    ClipboardList,
    Clock,
    DollarSign,
    Filter,
    FolderKanban,
    GitBranch,
    Inbox,
    LayoutDashboard,
    Lightbulb,
    Link2,
    ListTodo,
    Package,
    Pencil,
    PenTool,
    Plus,
    Rocket,
    ShieldCheck,
    Sparkles,
    Tag,
    Target,
    Timer,
    Trash2,
    Users,
    UsersRound,
} from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    SettingsCard,
    SettingsField,
    SettingsRow,
    SettingsRows,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { type TranslationKey, useTranslation } from '@/i18n';
import { isModuleEnabled } from '@/lib/modules';
import type { SharedPageProps } from '@/types/auth';
import type { Project, ProjectCustomFilterDto, ProjectFeatureFlags } from '@/types/org';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

interface FeatureViewOption {
    key: string;
    titleKey: TranslationKey;
    descKey: TranslationKey;
    icon: typeof ListTodo;
    group: 'planning' | 'delivery' | 'more';
}

const FEATURE_VIEW_OPTIONS: FeatureViewOption[] = [
    {
        key: 'backlog',
        titleKey: 'projects.views.backlog',
        descKey: 'projects.features.backlogDesc',
        icon: ListTodo,
        group: 'planning',
    },
    {
        key: 'timeline',
        titleKey: 'projects.views.timeline',
        descKey: 'projects.features.timelineDesc',
        icon: GitBranch,
        group: 'planning',
    },
    {
        key: 'calendar',
        titleKey: 'projects.views.calendar',
        descKey: 'projects.features.calendarDesc',
        icon: CalendarDays,
        group: 'planning',
    },
    {
        key: 'plans',
        titleKey: 'planning.portfolio',
        descKey: 'projectUi.descriptions.plans',
        icon: FolderKanban,
        group: 'planning',
    },
    {
        key: 'capacity',
        titleKey: 'projects.views.capacity',
        descKey: 'projects.features.capacityDesc',
        icon: UsersRound,
        group: 'planning',
    },
    {
        key: 'releases',
        titleKey: 'projects.views.releases',
        descKey: 'projects.features.releasesDesc',
        icon: Tag,
        group: 'delivery',
    },
    {
        key: 'components',
        titleKey: 'projects.views.components',
        descKey: 'projects.features.componentsDesc',
        icon: Package,
        group: 'delivery',
    },
    {
        key: 'reports',
        titleKey: 'projects.views.reports',
        descKey: 'projects.features.reportsDesc',
        icon: BarChart3,
        group: 'delivery',
    },
    {
        key: 'docs',
        titleKey: 'projects.views.docs',
        descKey: 'projects.features.docsDesc',
        icon: DocsLineIcon,
        group: 'delivery',
    },
    {
        key: 'forms',
        titleKey: 'projects.views.forms',
        descKey: 'projects.features.formsDesc',
        icon: ClipboardList,
        group: 'delivery',
    },
    {
        key: 'goals',
        titleKey: 'projects.views.goals',
        descKey: 'projects.features.goalsDesc',
        icon: Target,
        group: 'delivery',
    },
    {
        key: 'deployments',
        titleKey: 'projects.views.deployments',
        descKey: 'projects.features.deploymentsDesc',
        icon: Rocket,
        group: 'delivery',
    },
    {
        key: 'development',
        titleKey: 'projects.views.development',
        descKey: 'projects.features.developmentDesc',
        icon: GitBranch,
        group: 'delivery',
    },
    {
        key: 'summary',
        titleKey: 'projects.views.summary',
        descKey: 'projects.features.summaryDesc',
        icon: LayoutDashboard,
        group: 'more',
    },
    {
        key: 'inbox',
        titleKey: 'projects.views.inbox',
        descKey: 'projects.features.inboxDesc',
        icon: Inbox,
        group: 'more',
    },
    {
        key: 'discovery',
        titleKey: 'projects.views.discovery',
        descKey: 'projects.features.discoveryDesc',
        icon: Lightbulb,
        group: 'more',
    },
    {
        key: 'whiteboard',
        titleKey: 'projects.views.whiteboard',
        descKey: 'projects.features.whiteboardDesc',
        icon: PenTool,
        group: 'more',
    },
    {
        key: 'health',
        titleKey: 'projects.views.health',
        descKey: 'projects.features.healthDesc',
        icon: Activity,
        group: 'more',
    },
    {
        key: 'financials',
        titleKey: 'projects.views.financials',
        descKey: 'projects.features.financialsDesc',
        icon: DollarSign,
        group: 'more',
    },
    {
        key: 'governance',
        titleKey: 'projects.views.governance',
        descKey: 'projects.features.governanceDesc',
        icon: ShieldCheck,
        group: 'more',
    },
    {
        key: 'memory',
        titleKey: 'projects.views.memory',
        descKey: 'projects.features.memoryDesc',
        icon: Sparkles,
        group: 'more',
    },
    {
        key: 'shortcuts',
        titleKey: 'projects.views.shortcuts',
        descKey: 'projects.features.shortcutsDesc',
        icon: Link2,
        group: 'more',
    },
];

export function FeaturesSettingsSection({ project, canAdminister }: { project: Project; canAdminister: boolean }) {
    const { t } = useTranslation();
    const { enabledModules } = usePage<SharedPageProps>().props;
    const viewOptions = FEATURE_VIEW_OPTIONS.filter(({ key }) => isModuleEnabled(enabledModules, key));
    const [busyKey, setBusyKey] = useState<string | null>(null);

    const enabledViews = Array.isArray(project.enabled_views)
        ? project.enabled_views
        : ['board', 'issues', 'releases', 'components', 'reports'];
    const flags: ProjectFeatureFlags = project.feature_flags ?? {};

    const sprintsEnabled = flags.sprints ?? project.template === 'scrum';
    const estimationEnabled = flags.estimation ?? project.template === 'scrum';
    const estimationUnit = (flags.estimation_unit as 'story_points' | 'time' | 'tshirt') ?? 'story_points';
    const standupsEnabled = flags.standups ?? true;
    const backlogEnabled = enabledViews.includes('backlog');

    const updateFeatureFlags = (patch: Partial<ProjectFeatureFlags>, key: string) => {
        if (!canAdminister || busyKey) return;
        setBusyKey(key);
        router.patch(
            `/projects/${project.id}/settings`,
            { feature_flags: patch as never },
            {
                preserveScroll: true,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
                onFinish: () => setBusyKey(null),
            },
        );
    };

    const toggleView = (viewKey: string, nextChecked: boolean) => {
        if (!canAdminister || busyKey) return;
        const nextViews = nextChecked
            ? Array.from(new Set([...enabledViews, viewKey]))
            : enabledViews.filter((v) => v !== viewKey);
        if (nextViews.length === 0) {
            toast.error(t('projects.features.keepOneView'));
            return;
        }
        setBusyKey(viewKey);
        router.patch(
            `/projects/${project.id}/views`,
            { enabled_views: nextViews },
            {
                preserveScroll: true,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
                onFinish: () => setBusyKey(null),
            },
        );
    };

    const renderViewRow = (opt: FeatureViewOption) => (
        <div key={opt.key} data-testid={`feature-toggle-${opt.key}`}>
            <SettingsToggle
                id={`feature-${opt.key}`}
                icon={opt.icon}
                label={t(opt.titleKey)}
                description={t(opt.descKey)}
                checked={enabledViews.includes(opt.key)}
                disabled={!canAdminister || busyKey === opt.key}
                onCheckedChange={(val) => toggleView(opt.key, val)}
            />
        </div>
    );

    return (
        <div className="space-y-6" data-testid="project-features-section">
            <SettingsCard title={t('projects.features.planningTitle')}>
                <div data-testid="feature-toggle-sprints">
                    <SettingsToggle
                        id="feature-sprints"
                        icon={Timer}
                        label={t('projects.features.sprintsTitle')}
                        badges={
                            !backlogEnabled && <Badge variant="warning">{t('projects.features.requiresBacklog')}</Badge>
                        }
                        description={t('projects.features.sprintsDesc')}
                        checked={sprintsEnabled}
                        disabled={!canAdminister || busyKey === 'sprints'}
                        onCheckedChange={(val) => updateFeatureFlags({ sprints: val }, 'sprints')}
                    />
                </div>

                <div data-testid="feature-toggle-estimation">
                    <SettingsToggle
                        id="feature-estimation"
                        icon={Clock}
                        label={t('projects.features.estimationTitle')}
                        description={t('projects.features.estimationDesc')}
                        checked={estimationEnabled}
                        disabled={!canAdminister || busyKey === 'estimation'}
                        onCheckedChange={(val) => updateFeatureFlags({ estimation: val }, 'estimation')}
                    >
                        {estimationEnabled && (
                            <Select
                                disabled={!canAdminister || busyKey === 'estimation_unit'}
                                value={estimationUnit}
                                onValueChange={(val: 'story_points' | 'time' | 'tshirt') =>
                                    updateFeatureFlags({ estimation_unit: val }, 'estimation_unit')
                                }
                            >
                                <SelectTrigger
                                    className="ml-12 w-44"
                                    aria-label={t('projects.features.estimationTitle')}
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="story_points">
                                        {t('projects.features.unitStoryPoints')}
                                    </SelectItem>
                                    <SelectItem value="time">{t('projects.features.unitTime')}</SelectItem>
                                    <SelectItem value="tshirt">{t('projects.features.unitTshirt')}</SelectItem>
                                </SelectContent>
                            </Select>
                        )}
                    </SettingsToggle>
                </div>

                {viewOptions.filter((o) => o.group === 'planning').map(renderViewRow)}
            </SettingsCard>

            <SettingsCard title={t('projects.features.deliveryTitle')}>
                {viewOptions.filter((o) => o.group === 'delivery').map(renderViewRow)}
            </SettingsCard>

            <SettingsCard title={t('projects.features.moreTitle')}>
                <div data-testid="feature-toggle-standups">
                    <SettingsToggle
                        id="feature-standups"
                        icon={Users}
                        label={t('projects.features.standupsTitle')}
                        description={t('projects.features.standupsDesc')}
                        checked={standupsEnabled}
                        disabled={!canAdminister || busyKey === 'standups'}
                        onCheckedChange={(val) => updateFeatureFlags({ standups: val }, 'standups')}
                    />
                </div>
                {viewOptions.filter((o) => o.group === 'more').map(renderViewRow)}
            </SettingsCard>
        </div>
    );
}

const JQL_SNIPPETS: { labelKey: TranslationKey; jql: string }[] = [
    { labelKey: 'projects.customFilters.snippets.mine', jql: 'assignee = currentUser()' },
    { labelKey: 'projects.customFilters.snippets.highPriority', jql: 'priority in (High, Highest)' },
    { labelKey: 'projects.customFilters.snippets.recent', jql: 'updated >= -7d' },
    { labelKey: 'projects.customFilters.snippets.unassigned', jql: 'assignee is EMPTY' },
];

export function CustomFiltersSection({
    project,
    customFilters,
    canAdminister,
}: {
    project: Project;
    customFilters: ProjectCustomFilterDto[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const [name, setName] = useState('');
    const [description, setDescription] = useState('');
    const [jql, setJql] = useState('');
    const [editingId, setEditingId] = useState<number | null>(null);
    const [formOpen, setFormOpen] = useState(false);
    const [deleteTarget, setDeleteTarget] = useState<ProjectCustomFilterDto | null>(null);
    const [submitting, setSubmitting] = useState(false);

    const resetForm = () => {
        setName('');
        setDescription('');
        setJql('');
        setEditingId(null);
    };

    const openCreate = () => {
        resetForm();
        setFormOpen(true);
    };

    const startEdit = (filter: ProjectCustomFilterDto) => {
        setEditingId(filter.id);
        setName(filter.name);
        setDescription(filter.description ?? '');
        setJql(filter.jql ?? '');
        setFormOpen(true);
    };

    const handleSubmit = (e: React.FormEvent) => {
        e.preventDefault();
        if (!name.trim() || !jql.trim() || submitting) return;
        setSubmitting(true);
        const payload = {
            name: name.trim(),
            description: description.trim() || null,
            jql: jql.trim(),
        };
        const options = {
            preserveScroll: true,
            onSuccess: () => {
                setFormOpen(false);
                resetForm();
            },
            onError: (errors: Record<string, string>) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
            },
            onFinish: () => setSubmitting(false),
        };
        if (editingId) {
            router.patch(`/projects/${project.id}/custom-filters/${editingId}`, payload, options);
        } else {
            router.post(`/projects/${project.id}/custom-filters`, payload, options);
        }
    };

    const removeFilter = (id: number) => {
        router.delete(`/projects/${project.id}/custom-filters/${id}`, {
            preserveScroll: true,
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
            },
        });
    };

    return (
        <div data-testid="project-custom-filters-section">
            {customFilters.length === 0 ? (
                <EmptyState
                    variant="filters"
                    title={t('projects.customFilters.noneYet')}
                    description={t('projects.customFilters.listSubtitle')}
                    actionLabel={canAdminister ? t('projects.customFilters.createTitle') : undefined}
                    onAction={openCreate}
                />
            ) : (
                <SettingsCard
                    title={t('projects.customFilters.listTitle')}
                    count={customFilters.length}
                    action={
                        canAdminister && (
                            <Button type="button" size="sm" onClick={openCreate}>
                                <Plus className="size-3.5" />
                                {t('projects.customFilters.createTitle')}
                            </Button>
                        )
                    }
                >
                    <SettingsRows>
                        {customFilters.map((filter) => (
                            <SettingsRow
                                key={filter.id}
                                data-testid={`custom-filter-row-${filter.id}`}
                                icon={Filter}
                                title={filter.name}
                                meta={!filter.jql && <Badge>{t('projects.customFilters.presetBadge')}</Badge>}
                                description={
                                    (filter.description || filter.jql) && (
                                        <>
                                            {filter.description && <p>{filter.description}</p>}
                                            {filter.jql && (
                                                <code className="mt-0.5 block font-mono text-[var(--text-secondary)]">
                                                    {filter.jql}
                                                </code>
                                            )}
                                        </>
                                    )
                                }
                                actions={
                                    canAdminister && (
                                        <>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                className="max-sm:size-10"
                                                title={t('common.edit')}
                                                aria-label={`${t('common.edit')}: ${filter.name}`}
                                                onClick={() => startEdit(filter)}
                                            >
                                                <Pencil className="size-4" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                title={t('common.delete')}
                                                aria-label={`${t('common.delete')}: ${filter.name}`}
                                                onClick={() => setDeleteTarget(filter)}
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:size-10"
                                            >
                                                <Trash2 className="size-4" />
                                            </Button>
                                        </>
                                    )
                                }
                            />
                        ))}
                    </SettingsRows>
                </SettingsCard>
            )}

            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editingId
                                    ? t('projects.customFilters.editTitle')
                                    : t('projects.customFilters.createTitle')}
                            </DialogTitle>
                            <DialogDescription>{t('projects.customFilters.formSubtitle')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={handleSubmit} className="space-y-4">
                        <SettingsField id="cf-name" label={`${t('projects.customFilters.nameLabel')} *`}>
                            <Input
                                id="cf-name"
                                data-testid="custom-filter-name-input"
                                value={name}
                                onChange={(e) => setName(e.target.value)}
                                placeholder={t('projects.customFilters.namePlaceholder')}
                                required
                            />
                        </SettingsField>
                        <SettingsField id="cf-desc" label={t('projects.customFilters.descriptionLabel')}>
                            <Input
                                id="cf-desc"
                                data-testid="custom-filter-desc-input"
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                                placeholder={t('projects.customFilters.descriptionPlaceholder')}
                            />
                        </SettingsField>
                        <SettingsField id="cf-jql" label={`${t('projects.customFilters.queryLabel')} *`}>
                            <Textarea
                                id="cf-jql"
                                data-testid="custom-filter-jql-input"
                                value={jql}
                                onChange={(e) => setJql(e.target.value)}
                                placeholder={t('projects.customFilters.queryPlaceholder')}
                                rows={3}
                                className="font-mono text-xs"
                                required
                            />
                            <div className="flex flex-wrap items-center gap-1.5">
                                <span className="text-xs text-[var(--text-muted)]">
                                    {t('projects.customFilters.examples')}:
                                </span>
                                {JQL_SNIPPETS.map((snippet) => (
                                    <Button
                                        key={snippet.jql}
                                        type="button"
                                        size="sm"
                                        variant="secondary"
                                        className="h-7 px-2 max-sm:h-10"
                                        onClick={() => setJql(snippet.jql)}
                                    >
                                        {t(snippet.labelKey)}
                                    </Button>
                                ))}
                            </div>
                        </SettingsField>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                disabled={submitting || !name.trim() || !jql.trim()}
                                data-testid="custom-filter-submit-btn"
                            >
                                {editingId ? t('common.save') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <ConfirmDialog
                open={deleteTarget !== null}
                onOpenChange={(open) => !open && setDeleteTarget(null)}
                title={`${t('common.delete')}: ${deleteTarget?.name ?? ''}`}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => {
                    if (deleteTarget) removeFilter(deleteTarget.id);
                    setDeleteTarget(null);
                }}
            />
        </div>
    );
}
