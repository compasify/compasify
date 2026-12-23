import { router, usePage } from '@inertiajs/react';
import {
    Activity,
    BarChart3,
    CalendarDays,
    Check,
    ClipboardList,
    Clock,
    DollarSign,
    FileText,
    Filter,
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
    X,
} from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { isModuleEnabled } from '@/lib/modules';
import type { SharedPageProps } from '@/types/auth';
import type { Project, ProjectCustomFilterDto, ProjectFeatureFlags } from '@/types/org';

interface FeatureViewOption {
    key: string;
    titleKey: string;
    descKey: string;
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
        icon: FileText,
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

    const renderViewRow = (opt: FeatureViewOption) => {
        const Icon = opt.icon;
        const checked = enabledViews.includes(opt.key);
        return (
            <div
                key={opt.key}
                className="flex items-center justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3"
                data-testid={`feature-toggle-${opt.key}`}
            >
                <div className="flex min-w-0 items-start gap-3">
                    <div className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-md bg-[var(--bg-subtle)] text-[var(--accent-fg)]">
                        <Icon className="size-4" />
                    </div>
                    <div className="min-w-0">
                        <p className="text-sm font-medium text-[var(--text-primary)]">{t(opt.titleKey as never)}</p>
                        <p className="text-xs text-[var(--text-muted)]">{t(opt.descKey as never)}</p>
                    </div>
                </div>
                <Switch
                    checked={checked}
                    disabled={!canAdminister || busyKey === opt.key}
                    onCheckedChange={(val) => toggleView(opt.key, val)}
                    aria-label={t(opt.titleKey as never)}
                />
            </div>
        );
    };

    return (
        <div className="space-y-6" data-testid="project-features-section">
            {/* Planning (Jira: Sprints, Estimation, Backlog, Timeline, Calendar, Capacity) */}
            <Card>
                <CardHeader>
                    <CardTitle className="text-base">{t('projects.features.planningTitle')}</CardTitle>
                    <CardDescription>{t('projects.features.planningSubtitle')}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-3">
                    {/* Sprints */}
                    <div
                        className="flex items-center justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3"
                        data-testid="feature-toggle-sprints"
                    >
                        <div className="flex min-w-0 items-start gap-3">
                            <div className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-md bg-[var(--bg-subtle)] text-[var(--accent-fg)]">
                                <Timer className="size-4" />
                            </div>
                            <div className="min-w-0">
                                <div className="flex items-center gap-2">
                                    <p className="text-sm font-medium text-[var(--text-primary)]">
                                        {t('projects.features.sprintsTitle')}
                                    </p>
                                    {!backlogEnabled && (
                                        <Badge variant="outline" className="text-[10px]">
                                            {t('projects.features.requiresBacklog')}
                                        </Badge>
                                    )}
                                </div>
                                <p className="text-xs text-[var(--text-muted)]">{t('projects.features.sprintsDesc')}</p>
                            </div>
                        </div>
                        <Switch
                            checked={sprintsEnabled}
                            disabled={!canAdminister || busyKey === 'sprints'}
                            onCheckedChange={(val) => updateFeatureFlags({ sprints: val }, 'sprints')}
                            aria-label={t('projects.features.sprintsTitle')}
                        />
                    </div>

                    {/* Estimation + unit */}
                    <div
                        className="flex flex-wrap items-center justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3"
                        data-testid="feature-toggle-estimation"
                    >
                        <div className="flex min-w-0 flex-1 items-start gap-3">
                            <div className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-md bg-[var(--bg-subtle)] text-[var(--accent-fg)]">
                                <Clock className="size-4" />
                            </div>
                            <div className="min-w-0">
                                <p className="text-sm font-medium text-[var(--text-primary)]">
                                    {t('projects.features.estimationTitle')}
                                </p>
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('projects.features.estimationDesc')}
                                </p>
                            </div>
                        </div>
                        <div className="flex items-center gap-3">
                            {estimationEnabled && (
                                <Select
                                    disabled={!canAdminister || busyKey === 'estimation_unit'}
                                    value={estimationUnit}
                                    onValueChange={(val: 'story_points' | 'time' | 'tshirt') =>
                                        updateFeatureFlags({ estimation_unit: val }, 'estimation_unit')
                                    }
                                >
                                    <SelectTrigger className="h-8 w-36 text-xs">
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
                            <Switch
                                checked={estimationEnabled}
                                disabled={!canAdminister || busyKey === 'estimation'}
                                onCheckedChange={(val) => updateFeatureFlags({ estimation: val }, 'estimation')}
                                aria-label={t('projects.features.estimationTitle')}
                            />
                        </div>
                    </div>

                    {viewOptions.filter((o) => o.group === 'planning').map(renderViewRow)}
                </CardContent>
            </Card>

            {/* Delivery & Knowledge */}
            <Card>
                <CardHeader>
                    <CardTitle className="text-base">{t('projects.features.deliveryTitle')}</CardTitle>
                    <CardDescription>{t('projects.features.deliverySubtitle')}</CardDescription>
                </CardHeader>
                <CardContent className="grid gap-3 md:grid-cols-2">
                    {viewOptions.filter((o) => o.group === 'delivery').map(renderViewRow)}
                </CardContent>
            </Card>

            {/* More items (Jira: Standups + additional modules) */}
            <Card>
                <CardHeader>
                    <CardTitle className="text-base">{t('projects.features.moreTitle')}</CardTitle>
                    <CardDescription>{t('projects.features.moreSubtitle')}</CardDescription>
                </CardHeader>
                <CardContent className="grid gap-3 md:grid-cols-2">
                    <div
                        className="flex items-center justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3"
                        data-testid="feature-toggle-standups"
                    >
                        <div className="flex min-w-0 items-start gap-3">
                            <div className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-md bg-[var(--bg-subtle)] text-[var(--accent-fg)]">
                                <Users className="size-4" />
                            </div>
                            <div className="min-w-0">
                                <p className="text-sm font-medium text-[var(--text-primary)]">
                                    {t('projects.features.standupsTitle')}
                                </p>
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('projects.features.standupsDesc')}
                                </p>
                            </div>
                        </div>
                        <Switch
                            checked={standupsEnabled}
                            disabled={!canAdminister || busyKey === 'standups'}
                            onCheckedChange={(val) => updateFeatureFlags({ standups: val }, 'standups')}
                            aria-label={t('projects.features.standupsTitle')}
                        />
                    </div>
                    {viewOptions.filter((o) => o.group === 'more').map(renderViewRow)}
                </CardContent>
            </Card>
        </div>
    );
}

const JQL_SNIPPETS = [
    { label: 'My issues', jql: 'assignee = currentUser()' },
    { label: 'High priority', jql: 'priority in (High, Highest)' },
    { label: 'Recently updated', jql: 'updated >= -7d' },
    { label: 'Unassigned', jql: 'assignee is EMPTY' },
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
    const [submitting, setSubmitting] = useState(false);

    const resetForm = () => {
        setName('');
        setDescription('');
        setJql('');
        setEditingId(null);
    };

    const startEdit = (filter: ProjectCustomFilterDto) => {
        setEditingId(filter.id);
        setName(filter.name);
        setDescription(filter.description ?? '');
        setJql(filter.jql ?? '');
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
            onSuccess: () => resetForm(),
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
            onSuccess: () => {
                if (editingId === id) resetForm();
            },
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
            },
        });
    };

    return (
        <div className="space-y-6" data-testid="project-custom-filters-section">
            {canAdminister && (
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Filter className="size-4 text-[var(--accent-fg)]" />
                            <span>
                                {editingId
                                    ? t('projects.customFilters.editTitle')
                                    : t('projects.customFilters.createTitle')}
                            </span>
                        </CardTitle>
                        <CardDescription>{t('projects.customFilters.formSubtitle')}</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <form onSubmit={handleSubmit} className="space-y-4">
                            <div className="grid gap-4 sm:grid-cols-2">
                                <div className="space-y-1.5">
                                    <Label htmlFor="cf-name" className="text-xs">
                                        {t('projects.customFilters.nameLabel')} *
                                    </Label>
                                    <Input
                                        id="cf-name"
                                        data-testid="custom-filter-name-input"
                                        value={name}
                                        onChange={(e) => setName(e.target.value)}
                                        placeholder={t('projects.customFilters.namePlaceholder')}
                                        required
                                    />
                                </div>
                                <div className="space-y-1.5">
                                    <Label htmlFor="cf-desc" className="text-xs">
                                        {t('projects.customFilters.descriptionLabel')}
                                    </Label>
                                    <Input
                                        id="cf-desc"
                                        data-testid="custom-filter-desc-input"
                                        value={description}
                                        onChange={(e) => setDescription(e.target.value)}
                                        placeholder={t('projects.customFilters.descriptionPlaceholder')}
                                    />
                                </div>
                            </div>

                            <div className="space-y-1.5">
                                <Label htmlFor="cf-jql" className="text-xs">
                                    {t('projects.customFilters.queryLabel')} *
                                </Label>
                                <Textarea
                                    id="cf-jql"
                                    data-testid="custom-filter-jql-input"
                                    value={jql}
                                    onChange={(e) => setJql(e.target.value)}
                                    placeholder={t('projects.customFilters.queryPlaceholder')}
                                    rows={2}
                                    className="font-mono text-xs"
                                    required
                                />
                                <div className="flex flex-wrap items-center gap-1.5 pt-1">
                                    <span className="text-[11px] text-[var(--text-muted)]">
                                        {t('projects.customFilters.examples')}:
                                    </span>
                                    {JQL_SNIPPETS.map((snippet) => (
                                        <button
                                            key={snippet.jql}
                                            type="button"
                                            onClick={() => setJql(snippet.jql)}
                                            className="cursor-pointer rounded border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                        >
                                            {snippet.label}
                                        </button>
                                    ))}
                                </div>
                            </div>

                            <div className="flex items-center justify-end gap-2">
                                {(editingId || name || description || jql) && (
                                    <Button type="button" variant="ghost" size="sm" onClick={resetForm}>
                                        <X className="mr-1 size-3.5" />
                                        {t('common.cancel')}
                                    </Button>
                                )}
                                <Button
                                    type="submit"
                                    size="sm"
                                    disabled={submitting || !name.trim() || !jql.trim()}
                                    data-testid="custom-filter-submit-btn"
                                >
                                    {editingId ? (
                                        <>
                                            <Check className="mr-1 size-3.5" />
                                            {t('common.save')}
                                        </>
                                    ) : (
                                        <>
                                            <Plus className="mr-1 size-3.5" />
                                            {t('common.create')}
                                        </>
                                    )}
                                </Button>
                            </div>
                        </form>
                    </CardContent>
                </Card>
            )}

            <Card>
                <CardHeader>
                    <CardTitle className="text-base">{t('projects.customFilters.listTitle')}</CardTitle>
                    <CardDescription>{t('projects.customFilters.listSubtitle')}</CardDescription>
                </CardHeader>
                <CardContent>
                    {customFilters.length === 0 ? (
                        <p className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] py-8 text-center text-sm text-[var(--text-muted)]">
                            {t('projects.customFilters.empty')}
                        </p>
                    ) : (
                        <div className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-subtle)]">
                            {customFilters.map((filter) => (
                                <div
                                    key={filter.id}
                                    data-testid={`custom-filter-row-${filter.id}`}
                                    className="flex flex-wrap items-start justify-between gap-3 px-4 py-3"
                                >
                                    <div className="min-w-0 flex-1 space-y-1">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="text-sm font-medium text-[var(--text-primary)]">
                                                {filter.name}
                                            </span>
                                            {!filter.jql && (
                                                <Badge variant="outline" className="text-[10px]">
                                                    {t('projects.customFilters.presetBadge')}
                                                </Badge>
                                            )}
                                        </div>
                                        {filter.description && (
                                            <p className="text-xs text-[var(--text-muted)]">{filter.description}</p>
                                        )}
                                        {filter.jql && (
                                            <code className="block truncate rounded bg-[var(--bg-subtle)] px-2 py-1 font-mono text-[11px] text-[var(--text-secondary)]">
                                                {filter.jql}
                                            </code>
                                        )}
                                    </div>
                                    {canAdminister && (
                                        <div className="flex shrink-0 items-center gap-1">
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('common.edit')}
                                                onClick={() => startEdit(filter)}
                                            >
                                                <Pencil className="size-3.5" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('common.delete')}
                                                onClick={() => removeFilter(filter.id)}
                                                className="text-[var(--danger-fg)]"
                                            >
                                                <Trash2 className="size-3.5" />
                                            </Button>
                                        </div>
                                    )}
                                </div>
                            ))}
                        </div>
                    )}
                </CardContent>
            </Card>
        </div>
    );
}
