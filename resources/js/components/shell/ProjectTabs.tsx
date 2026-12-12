import { Link, router, useForm, usePage } from '@inertiajs/react';
import {
    Archive,
    ArchiveRestore,
    ArrowLeft,
    ArrowRight,
    BookmarkPlus,
    Check,
    Ellipsis,
    EyeOff,
    MoreVertical,
    Palette,
    Pencil,
    Plus,
    Settings,
    Star,
    Trash2,
    UserPlus,
    Users,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation, type TranslationKey } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { SharedPageProps } from '@/types/auth';
import {
    BLUEPRINT_CATEGORIES,
    type Project,
    type ProjectShareData,
    type ProjectTeamsResponse,
    type ProjectViewConfig,
} from '@/types/org';
import { ProjectHeaderActions } from './ProjectHeaderActions';
import {
    ALL_PROJECT_VIEWS,
    buildMaterializedViewsPayload,
    isValidHexColor,
    PROJECT_BACKGROUND_PRESETS,
    type ProjectViewKey,
    resolveProjectTabs,
} from './projectViews';

export function SetBackgroundDialog({
    project,
    open,
    onOpenChange,
}: {
    project: Project;
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const { t } = useTranslation();
    const [customHex, setCustomHex] = useState(
        project.background && project.background.startsWith('#') ? project.background : '#0C66E4',
    );
    const [saving, setSaving] = useState(false);

    useEffect(() => {
        if (open && project.background && project.background.startsWith('#')) {
            setCustomHex(project.background);
        }
    }, [open, project.background]);

    const applyBackground = (background: string | null) => {
        setSaving(true);
        router.patch(
            `/projects/${project.id}/settings`,
            { background },
            {
                preserveScroll: true,
                onSuccess: () => {
                    toast.success(t('projects.background.saved'));
                    onOpenChange(false);
                },
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('projects.background.invalidHex'));
                },
                onFinish: () => setSaving(false),
            },
        );
    };

    const handleCustomSubmit = (e: React.FormEvent) => {
        e.preventDefault();
        if (!isValidHexColor(customHex)) {
            toast.error(t('projects.background.invalidHex'));
            return;
        }
        applyBackground(customHex.trim());
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-md" data-testid="project-background-dialog">
                <DialogHeader>
                    <DialogTitle>{t('projects.background.title')}</DialogTitle>
                    <DialogDescription>{t('projects.background.desc')}</DialogDescription>
                </DialogHeader>
                <div className="space-y-4">
                    <div className="grid grid-cols-4 gap-2">
                        <button
                            type="button"
                            disabled={saving}
                            onClick={() => applyBackground(null)}
                            data-testid="project-bg-preset-none"
                            className={`flex flex-col items-center gap-1.5 rounded-lg border p-2 text-xs transition-colors cursor-pointer ${
                                !project.background
                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                                    : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                            }`}
                        >
                            <span className="h-7 w-full rounded border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)]" />
                            <span className="truncate w-full text-center text-[11px]">
                                {t('projects.background.none')}
                            </span>
                        </button>

                        {PROJECT_BACKGROUND_PRESETS.map((preset) => {
                            const selected = project.background === preset.key;
                            return (
                                <button
                                    key={preset.key}
                                    type="button"
                                    disabled={saving}
                                    onClick={() => applyBackground(preset.key)}
                                    data-testid={`project-bg-preset-${preset.key}`}
                                    className={`flex flex-col items-center gap-1.5 rounded-lg border p-2 text-xs transition-colors cursor-pointer ${
                                        selected
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                                            : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <span
                                        className="relative flex h-7 w-full items-center justify-center rounded border border-black/10"
                                        style={{ background: preset.swatch }}
                                    >
                                        {selected && <Check className="h-3.5 w-3.5 text-white drop-shadow" />}
                                    </span>
                                    <span className="truncate w-full text-center text-[11px]">
                                        {t(preset.labelKey)}
                                    </span>
                                </button>
                            );
                        })}
                    </div>

                    <form
                        onSubmit={handleCustomSubmit}
                        className="space-y-1.5 border-t border-[var(--border-subtle)] pt-3"
                    >
                        <Label htmlFor="project-bg-hex">{t('projects.background.customHex')}</Label>
                        <div className="flex gap-2">
                            <Input
                                id="project-bg-hex"
                                value={customHex}
                                onChange={(e) => setCustomHex(e.target.value)}
                                placeholder={t('projects.background.customHexPlaceholder')}
                                className="font-mono text-xs"
                                data-testid="project-bg-hex-input"
                            />
                            <Button type="submit" size="sm" disabled={saving} data-testid="project-bg-hex-submit">
                                {t('projects.background.applyCustom')}
                            </Button>
                        </div>
                    </form>
                </div>
            </DialogContent>
        </Dialog>
    );
}

export function DeleteProjectDialog({
    project,
    open,
    onOpenChange,
}: {
    project: Project;
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const { t } = useTranslation();
    const [confirmKey, setConfirmKey] = useState('');
    const [deleting, setDeleting] = useState(false);

    useEffect(() => {
        if (!open) setConfirmKey('');
    }, [open]);

    const matches = confirmKey.trim().toUpperCase() === project.key.toUpperCase();

    const handleDelete = (e: React.FormEvent) => {
        e.preventDefault();
        if (!matches) {
            toast.error(t('projects.deleteDialog.confirmMismatch'));
            return;
        }
        setDeleting(true);
        router.delete(`/projects/${project.id}`, {
            data: { confirm_key: confirmKey.trim() },
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('projects.deleteDialog.confirmMismatch'));
            },
            onFinish: () => setDeleting(false),
        });
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-md" data-testid="delete-project-dialog">
                <DialogHeader>
                    <DialogTitle className="text-[var(--danger-fg)]">{t('projects.deleteDialog.title')}</DialogTitle>
                    <DialogDescription>
                        {t('projects.deleteDialog.desc', { name: project.name, key: project.key })}
                    </DialogDescription>
                </DialogHeader>
                <form onSubmit={handleDelete} className="space-y-4">
                    <div className="space-y-1.5">
                        <Label htmlFor="delete-confirm-key">
                            {t('projects.deleteDialog.confirmLabel', { key: project.key })}
                        </Label>
                        <Input
                            id="delete-confirm-key"
                            value={confirmKey}
                            onChange={(e) => setConfirmKey(e.target.value)}
                            placeholder={t('projects.deleteDialog.confirmPlaceholder', { key: project.key })}
                            data-testid="delete-project-confirm-input"
                            autoComplete="off"
                            required
                        />
                    </div>
                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="submit"
                            variant="destructive"
                            disabled={!matches || deleting}
                            data-testid="delete-project-confirm-submit"
                        >
                            {deleting ? t('common.loading') : t('projects.deleteDialog.submit')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

export function ProjectTabs({ project, activeTab }: { project: Project; activeTab?: string }) {
    const { t } = useTranslation();
    const { url, props } = usePage<SharedPageProps>();
    const base = `/projects/${project.id}`;
    const path = url.split('?')[0];

    const projectContext = props.projectContext?.projectId === project.id ? props.projectContext : null;
    const isStarred = projectContext?.isStarred ?? props.starredProjectIds?.includes(project.id) ?? false;
    const canAdminister = projectContext?.canAdminister ?? false;
    const contributingTeams = projectContext?.contributingTeams ?? [];

    const visibleTabs = resolveProjectTabs(project, t);

    const isActive = (tabKey: ProjectViewKey, href: string) => {
        if (activeTab) return tabKey === activeTab;
        return href === `${base}/board` ? path === href : path === href || path.startsWith(`${href}/`);
    };

    // Link Contributing Teams dialog
    const [teamsOpen, setTeamsOpen] = useState(false);
    const [teamsData, setTeamsData] = useState<ProjectTeamsResponse | null>(null);
    const [teamsLoading, setTeamsLoading] = useState(false);

    const loadTeams = useCallback(async () => {
        setTeamsLoading(true);
        try {
            const res = await fetch(`${base}/teams`, {
                credentials: 'same-origin',
                headers: { Accept: 'application/json' },
            });
            if (res.ok) {
                setTeamsData((await res.json()) as ProjectTeamsResponse);
            }
        } finally {
            setTeamsLoading(false);
        }
    }, [base]);

    useEffect(() => {
        if (teamsOpen) {
            void loadTeams();
        }
    }, [teamsOpen, loadTeams]);

    const handleLinkTeam = async (teamId: number, teamName: string) => {
        const res = await fetch(`${base}/teams`, {
            method: 'POST',
            credentials: 'same-origin',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ team_id: teamId }),
        });
        if (!res.ok) {
            toast.error(t('errors.serverErrorTitle'));
            return;
        }
        toast.success(t('projects.header.teamLinked', { name: teamName }));
        await loadTeams();
        router.reload();
    };

    const handleUnlinkTeam = async (teamId: number, teamName: string) => {
        const res = await fetch(`${base}/teams/${teamId}`, {
            method: 'DELETE',
            credentials: 'same-origin',
            headers: buildJsonHeaders(),
        });
        if (!res.ok) {
            toast.error(t('errors.serverErrorTitle'));
            return;
        }
        toast.success(t('projects.header.teamUnlinked', { name: teamName }));
        await loadTeams();
        router.reload();
    };

    // Add People dialog
    const [addPeopleOpen, setAddPeopleOpen] = useState(false);
    const [shareMeta, setShareMeta] = useState<ProjectShareData | null>(null);
    const [personRoleId, setPersonRoleId] = useState('');
    const [personSubjectType, setPersonSubjectType] = useState<'user' | 'group'>('user');
    const [personSubjectId, setPersonSubjectId] = useState('');
    const [addingPerson, setAddingPerson] = useState(false);

    useEffect(() => {
        if (!addPeopleOpen) return;
        let cancelled = false;
        void fetch(`${base}/share`, {
            credentials: 'same-origin',
            headers: { Accept: 'application/json' },
        })
            .then((res) => (res.ok ? res.json() : null))
            .then((data: ProjectShareData | null) => {
                if (cancelled || !data) return;
                setShareMeta(data);
                setPersonRoleId((prev) =>
                    prev && data.roles.some((r) => String(r.id) === prev)
                        ? prev
                        : data.roles[0]?.id
                          ? String(data.roles[0].id)
                          : '',
                );
            });
        return () => {
            cancelled = true;
        };
    }, [addPeopleOpen, base]);

    useEffect(() => {
        if (!shareMeta) return;
        const candidates = personSubjectType === 'user' ? shareMeta.users : shareMeta.groups;
        setPersonSubjectId((prev) => {
            if (prev && candidates.some((item) => String(item.id) === prev)) {
                return prev;
            }
            return candidates[0]?.id ? String(candidates[0].id) : '';
        });
    }, [shareMeta, personSubjectType]);

    const submitAddPeople = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!personRoleId || !personSubjectId || addingPerson) return;
        setAddingPerson(true);
        try {
            const res = await fetch(`${base}/roles`, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    project_role_id: Number(personRoleId),
                    subject_type: personSubjectType,
                    subject_id: Number(personSubjectId),
                }),
            });
            if (!res.ok) {
                toast.error(t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('projects.header.personAdded'));
            setAddPeopleOpen(false);
            router.reload();
        } finally {
            setAddingPerson(false);
        }
    };

    // Save as template dialog
    const [saveTemplateOpen, setSaveTemplateOpen] = useState(false);
    const templateForm = useForm({
        name: t('ui.projectTemplateDefault', { name: project.name }),
        description: project.description ?? '',
        category: 'custom',
    });

    const submitSaveTemplate = (e: React.FormEvent) => {
        e.preventDefault();
        templateForm.post(`${base}/templates`, {
            preserveScroll: true,
            onSuccess: () => setSaveTemplateOpen(false),
        });
    };

    // Background, Archive, Delete dialogs
    const [backgroundOpen, setBackgroundOpen] = useState(false);
    const [archiveConfirmOpen, setArchiveConfirmOpen] = useState(false);
    const [deleteOpen, setDeleteOpen] = useState(false);

    const toggleStar = () => {
        if (isStarred) {
            router.delete(`${base}/favorite`, {
                preserveScroll: true,
                onSuccess: () => toast.success(t('projects.menu.unstarredToast')),
            });
        } else {
            router.post(
                `${base}/favorite`,
                {},
                {
                    preserveScroll: true,
                    onSuccess: () => toast.success(t('projects.menu.starredToast')),
                },
            );
        }
    };

    const confirmArchiveToggle = () => {
        if (project.archived_at) {
            router.delete(`${base}/archive`, {
                preserveScroll: true,
                onFinish: () => setArchiveConfirmOpen(false),
            });
        } else {
            router.post(
                `${base}/archive`,
                {},
                {
                    preserveScroll: true,
                    onFinish: () => setArchiveConfirmOpen(false),
                },
            );
        }
    };

    // Tab views mutation helpers
    const [viewPickerOpen, setViewPickerOpen] = useState(false);
    const [renameTarget, setRenameTarget] = useState<{ key: ProjectViewKey; label: string } | null>(null);
    const [renameInput, setRenameInput] = useState('');

    const persistViews = (
        payload: { enabled_views?: string[]; view_config?: ProjectViewConfig },
        nextHrefIfNav?: string,
    ) => {
        const requestPayload = {
            ...(payload.enabled_views ? { enabled_views: payload.enabled_views } : {}),
            ...(payload.view_config
                ? {
                      view_config: {
                          ...(payload.view_config.labels ? { labels: payload.view_config.labels } : {}),
                          ...(payload.view_config.hidden_views
                              ? { hidden_views: payload.view_config.hidden_views }
                              : {}),
                          ...(payload.view_config.tab_order ? { tab_order: payload.view_config.tab_order } : {}),
                      },
                  }
                : {}),
        };
        router.patch(`${base}/views`, requestPayload, {
            preserveScroll: true,
            onSuccess: () => {
                toast.success(t('projects.viewPicker.saved'));
                if (nextHrefIfNav) {
                    router.visit(nextHrefIfNav);
                }
            },
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('projects.viewPicker.minOneRequired'));
            },
        });
    };

    const toggleViewEnabled = (key: ProjectViewKey, enabled: boolean) => {
        const currentKeys = visibleTabs.map((vt) => vt.key);
        if (!enabled && currentKeys.length <= 1) {
            toast.error(t('projects.viewPicker.minOneRequired'));
            return;
        }
        const nextVisibleKeys = enabled
            ? currentKeys.includes(key)
                ? currentKeys
                : [...currentKeys, key]
            : currentKeys.filter((k) => k !== key);

        if (nextVisibleKeys.length === 0) {
            toast.error(t('projects.viewPicker.minOneRequired'));
            return;
        }

        const wasActive = !enabled && visibleTabs.some((vt) => vt.key === key && isActive(vt.key, vt.href));
        const fallbackHref = wasActive ? visibleTabs.find((vt) => vt.key === nextVisibleKeys[0])?.href : undefined;

        persistViews(buildMaterializedViewsPayload(nextVisibleKeys, project.view_config), fallbackHref);
    };

    const moveTab = (index: number, delta: -1 | 1) => {
        const nextIdx = index + delta;
        if (nextIdx < 0 || nextIdx >= visibleTabs.length) return;
        const keys = visibleTabs.map((vt) => vt.key);
        const [moved] = keys.splice(index, 1);
        keys.splice(nextIdx, 0, moved);
        persistViews(buildMaterializedViewsPayload(keys, project.view_config));
    };

    const hideTab = (tabKey: ProjectViewKey) => {
        if (visibleTabs.length <= 1) {
            toast.error(t('projects.viewPicker.minOneRequired'));
            return;
        }
        const nextVisibleKeys = visibleTabs.filter((vt) => vt.key !== tabKey).map((vt) => vt.key);
        const targetTab = visibleTabs.find((vt) => vt.key === tabKey);
        const isCurrentActive = targetTab ? isActive(targetTab.key, targetTab.href) : false;
        const nextTab = isCurrentActive ? visibleTabs.find((vt) => vt.key === nextVisibleKeys[0]) : undefined;
        persistViews(buildMaterializedViewsPayload(nextVisibleKeys, project.view_config), nextTab?.href);
    };

    const submitRename = (e: React.FormEvent) => {
        e.preventDefault();
        if (!renameTarget) return;
        const nextLabels = { ...project.view_config?.labels };
        const trimmed = renameInput.trim().slice(0, 40);
        if (trimmed) {
            nextLabels[renameTarget.key] = trimmed;
        } else {
            delete nextLabels[renameTarget.key];
        }
        persistViews({
            view_config: {
                ...project.view_config,
                labels: nextLabels,
            },
        });
        setRenameTarget(null);
    };

    const visibleTeamPills = contributingTeams.slice(0, 3);
    const overflowTeamCount = Math.max(0, contributingTeams.length - 3);

    return (
        <header className="mb-4" data-testid="project-tabs">
            <nav
                className="flex items-center gap-1.5 text-xs text-[var(--text-muted)]"
                aria-label={t('common.breadcrumb')}
            >
                <Link href="/projects" className="hover:text-[var(--text-primary)] hover:underline">
                    {t('projects.tabs.breadcrumb')}
                </Link>
                <span>/</span>
                <span className="font-mono text-[var(--text-secondary)]">{project.key}</span>
            </nav>

            {/* Row 1: Project Title, Teams, Add People, ... Menu & Header Actions */}
            <div className="mt-1.5 flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <ProjectAvatar
                        projectKey={project.key}
                        name={project.name}
                        color={project.avatar_color}
                        size="sm"
                    />
                    <h1 className="truncate text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                        {project.name}
                    </h1>

                    {isStarred && (
                        <Star
                            className="h-4 w-4 shrink-0 fill-amber-400 text-amber-400"
                            aria-label={t('projects.menu.unstarProject')}
                            data-testid="project-header-starred-icon"
                        />
                    )}

                    {/* Contributing Teams Pills */}
                    {visibleTeamPills.length > 0 && (
                        <div className="flex items-center gap-1" data-testid="project-contributing-teams">
                            {visibleTeamPills.map((team) => (
                                <Link
                                    key={team.id}
                                    href={`/teams/${team.id}`}
                                    data-testid={`project-team-pill-${team.id}`}
                                    className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 py-0.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                >
                                    <span
                                        className="h-2 w-2 rounded-full"
                                        style={{ backgroundColor: team.avatar_color || '#0C66E4' }}
                                    />
                                    <span className="max-w-[110px] truncate">{team.name}</span>
                                </Link>
                            ))}
                            {overflowTeamCount > 0 && (
                                <Badge variant="outline" className="text-[11px]">
                                    {t('projects.header.moreTeams', { count: overflowTeamCount })}
                                </Badge>
                            )}
                        </div>
                    )}

                    {/* Link Contributing Teams button */}
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        onClick={() => setTeamsOpen(true)}
                        title={t('projects.header.linkTeams')}
                        aria-label={t('projects.header.linkTeams')}
                        data-testid="project-link-teams-btn"
                        className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    >
                        <Users className="h-4 w-4" />
                    </Button>

                    {/* Add people shortcut */}
                    {canAdminister && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            onClick={() => setAddPeopleOpen(true)}
                            title={t('projects.header.addPeople')}
                            aria-label={t('projects.header.addPeople')}
                            data-testid="project-add-people-btn"
                            className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                        >
                            <UserPlus className="h-4 w-4" />
                        </Button>
                    )}

                    {/* Project ... More Menu */}
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                aria-label={t('projects.menu.moreActions')}
                                data-testid="project-more-menu-btn"
                                className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                            >
                                <Ellipsis className="h-4 w-4" />
                            </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="start" className="w-56">
                            <DropdownMenuItem onSelect={toggleStar} data-testid="project-menu-star">
                                <Star className={`h-3.5 w-3.5 ${isStarred ? 'fill-amber-400 text-amber-400' : ''}`} />
                                <span>
                                    {isStarred ? t('projects.menu.unstarProject') : t('projects.menu.starProject')}
                                </span>
                            </DropdownMenuItem>

                            {canAdminister && (
                                <DropdownMenuItem
                                    onSelect={() => setAddPeopleOpen(true)}
                                    data-testid="project-menu-add-people"
                                >
                                    <UserPlus className="h-3.5 w-3.5" />
                                    <span>{t('projects.menu.addPeople')}</span>
                                </DropdownMenuItem>
                            )}

                            {canAdminister && (
                                <DropdownMenuItem
                                    onSelect={() => setSaveTemplateOpen(true)}
                                    data-testid="project-menu-save-template"
                                >
                                    <BookmarkPlus className="h-3.5 w-3.5" />
                                    <span>{t('projects.menu.saveAsTemplate')}</span>
                                </DropdownMenuItem>
                            )}

                            {canAdminister && (
                                <DropdownMenuItem
                                    onSelect={() => setBackgroundOpen(true)}
                                    data-testid="project-menu-set-background"
                                >
                                    <Palette className="h-3.5 w-3.5" />
                                    <span>{t('projects.menu.setBackground')}</span>
                                </DropdownMenuItem>
                            )}

                            <DropdownMenuItem asChild data-testid="project-menu-plan">
                                <Link href={`${base}/plans`}>
                                    <BookmarkPlus className="h-3.5 w-3.5" />
                                    <span>{t('projects.views.plan')}</span>
                                </Link>
                            </DropdownMenuItem>
                            <DropdownMenuItem asChild data-testid="project-menu-settings">
                                <Link href={`${base}/settings`}>
                                    <Settings className="h-3.5 w-3.5" />
                                    <span>{t('projects.menu.projectSettings')}</span>
                                </Link>
                            </DropdownMenuItem>

                            {canAdminister && (
                                <>
                                    <DropdownMenuSeparator />
                                    <DropdownMenuItem
                                        onSelect={() => setArchiveConfirmOpen(true)}
                                        data-testid="project-menu-archive"
                                    >
                                        {project.archived_at ? (
                                            <>
                                                <ArchiveRestore className="h-3.5 w-3.5" />
                                                <span>{t('projects.menu.restoreProject')}</span>
                                            </>
                                        ) : (
                                            <>
                                                <Archive className="h-3.5 w-3.5" />
                                                <span>{t('projects.menu.archiveProject')}</span>
                                            </>
                                        )}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => setDeleteOpen(true)}
                                        data-testid="project-menu-delete"
                                        className="text-[var(--danger-fg)] focus:text-[var(--danger-fg)]"
                                    >
                                        <Trash2 className="h-3.5 w-3.5" />
                                        <span>{t('projects.menu.deleteProject')}</span>
                                    </DropdownMenuItem>
                                </>
                            )}
                        </DropdownMenuContent>
                    </DropdownMenu>
                </div>

                <ProjectHeaderActions project={project} canAdminister={canAdminister} />
            </div>

            {/* Row 2: Project Tabs + More Actions + View Picker */}
            <div
                role="tablist"
                aria-label={t('projects.tabs.nav')}
                className="mt-3 flex items-center gap-0.5 overflow-x-auto overflow-y-hidden border-b border-[var(--border-default)]"
            >
                {visibleTabs.map((tab, index) => {
                    const Icon = tab.icon;
                    const active = isActive(tab.key, tab.href);
                    return (
                        <div
                            key={tab.key}
                            className={`group relative -mb-px flex shrink-0 items-center border-b-2 transition-colors ${
                                active
                                    ? 'border-[var(--accent-primary)] text-[var(--accent-fg)]'
                                    : 'border-transparent text-[var(--text-secondary)] hover:border-[var(--border-strong,var(--border-default))] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            <Link
                                href={tab.href}
                                role="tab"
                                aria-selected={active}
                                data-testid={`project-tab-${tab.key}`}
                                className="flex items-center gap-1.5 px-2 pt-1 pb-2 text-sm font-medium whitespace-nowrap"
                            >
                                <Icon className="h-3.5 w-3.5" />
                                <span>{tab.label}</span>
                            </Link>
                            {canAdminister && (
                                <DropdownMenu>
                                    <DropdownMenuTrigger asChild>
                                        <button
                                            type="button"
                                            aria-label={t('projects.tabActions.more')}
                                            data-testid={`project-tab-more-${tab.key}`}
                                            className="mr-1 mb-1 rounded p-0.5 text-[var(--text-muted)] opacity-60 hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] group-hover:opacity-100 cursor-pointer"
                                        >
                                            <MoreVertical className="h-3 w-3" />
                                        </button>
                                    </DropdownMenuTrigger>
                                    <DropdownMenuContent align="start" className="w-44">
                                        <DropdownMenuItem
                                            onSelect={() => {
                                                setRenameInput(tab.label);
                                                setRenameTarget({ key: tab.key, label: tab.label });
                                            }}
                                            data-testid={`project-tab-rename-${tab.key}`}
                                        >
                                            <Pencil className="h-3.5 w-3.5" />
                                            <span>{t('projects.tabActions.rename')}</span>
                                        </DropdownMenuItem>
                                        <DropdownMenuItem
                                            disabled={index === 0}
                                            onSelect={() => moveTab(index, -1)}
                                            data-testid={`project-tab-move-left-${tab.key}`}
                                        >
                                            <ArrowLeft className="h-3.5 w-3.5" />
                                            <span>{t('projects.tabActions.moveLeft')}</span>
                                        </DropdownMenuItem>
                                        <DropdownMenuItem
                                            disabled={index === visibleTabs.length - 1}
                                            onSelect={() => moveTab(index, 1)}
                                            data-testid={`project-tab-move-right-${tab.key}`}
                                        >
                                            <ArrowRight className="h-3.5 w-3.5" />
                                            <span>{t('projects.tabActions.moveRight')}</span>
                                        </DropdownMenuItem>
                                        <DropdownMenuSeparator />
                                        <DropdownMenuItem
                                            disabled={visibleTabs.length <= 1}
                                            onSelect={() => hideTab(tab.key)}
                                            data-testid={`project-tab-hide-${tab.key}`}
                                        >
                                            <EyeOff className="h-3.5 w-3.5" />
                                            <span>{t('projects.tabActions.hide')}</span>
                                        </DropdownMenuItem>
                                    </DropdownMenuContent>
                                </DropdownMenu>
                            )}
                        </div>
                    );
                })}

                {canAdminister && (
                    <Popover open={viewPickerOpen} onOpenChange={setViewPickerOpen}>
                        <PopoverTrigger asChild>
                            <button
                                type="button"
                                aria-label={t('projects.viewPicker.addView')}
                                title={t('projects.viewPicker.addView')}
                                data-testid="project-tabs-add-btn"
                                className="mb-1 ml-1 inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                            >
                                <Plus className="h-4 w-4" />
                            </button>
                        </PopoverTrigger>
                        <PopoverContent align="start" className="w-72 p-3" data-testid="project-view-picker-popover">
                            <div className="mb-2">
                                <p className="text-sm font-semibold text-[var(--text-primary)]">
                                    {t('projects.viewPicker.title')}
                                </p>
                                <p className="text-xs text-[var(--text-muted)]">{t('projects.viewPicker.desc')}</p>
                            </div>
                            <div className="max-h-72 space-y-1.5 overflow-y-auto pr-1">
                                {ALL_PROJECT_VIEWS.map((view) => {
                                    const Icon = view.icon;
                                    const enabled = visibleTabs.some((vt) => vt.key === view.key);
                                    const disableToggle = enabled && visibleTabs.length <= 1;
                                    return (
                                        <label
                                            key={view.key}
                                            className="flex items-center justify-between gap-2 rounded-md px-2 py-1.5 text-xs hover:bg-[var(--bg-hover)] cursor-pointer"
                                        >
                                            <span className="flex items-center gap-2 text-[var(--text-primary)]">
                                                <Icon className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                <span>{t(view.defaultLabelKey)}</span>
                                            </span>
                                            <Switch
                                                checked={enabled}
                                                disabled={disableToggle}
                                                onCheckedChange={(checked) => toggleViewEnabled(view.key, checked)}
                                                data-testid={`project-view-toggle-${view.key}`}
                                            />
                                        </label>
                                    );
                                })}
                            </div>
                        </PopoverContent>
                    </Popover>
                )}
            </div>

            {/* Link Contributing Teams Dialog */}
            <Dialog open={teamsOpen} onOpenChange={setTeamsOpen}>
                <DialogContent className="max-w-md" data-testid="project-link-teams-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('projects.header.contributingTeams')}</DialogTitle>
                        <DialogDescription>
                            {t('projects.header.contributingTeamsDesc', { project: project.name })}
                        </DialogDescription>
                    </DialogHeader>
                    <div className="space-y-4">
                        <div className="space-y-2">
                            <Label className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('projects.header.contributingTeams')}
                            </Label>
                            {teamsLoading && !teamsData ? (
                                <p className="text-xs text-[var(--text-muted)]">{t('common.loading')}</p>
                            ) : !teamsData || teamsData.contributingTeams.length === 0 ? (
                                <p className="text-xs text-[var(--text-muted)]">{t('projects.header.noTeamsLinked')}</p>
                            ) : (
                                <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-subtle)]">
                                    {teamsData.contributingTeams.map((team) => (
                                        <div
                                            key={team.id}
                                            className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                                        >
                                            <Link
                                                href={`/teams/${team.id}`}
                                                className="flex min-w-0 items-center gap-2 font-medium hover:underline"
                                            >
                                                <span
                                                    className="h-2.5 w-2.5 shrink-0 rounded-full"
                                                    style={{ backgroundColor: team.avatar_color || '#0C66E4' }}
                                                />
                                                <span className="truncate">{team.name}</span>
                                                <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                                    @{team.handle}
                                                </span>
                                            </Link>
                                            {canAdminister && (
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="sm"
                                                    onClick={() => void handleUnlinkTeam(team.id, team.name)}
                                                    data-testid={`project-unlink-team-${team.id}`}
                                                    className="h-7 text-xs text-[var(--danger-fg)]"
                                                >
                                                    {t('projects.header.unlinkTeam')}
                                                </Button>
                                            )}
                                        </div>
                                    ))}
                                </div>
                            )}
                        </div>

                        {canAdminister && teamsData && (
                            <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
                                <Label className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {t('projects.header.availableTeams')}
                                </Label>
                                {teamsData.availableTeams.length === 0 ? (
                                    <p className="text-xs text-[var(--text-muted)]">
                                        {t('projects.header.allTeamsLinked')}
                                    </p>
                                ) : (
                                    <div className="max-h-48 divide-y divide-[var(--border-subtle)] overflow-y-auto rounded-md border border-[var(--border-subtle)]">
                                        {teamsData.availableTeams.map((team) => (
                                            <div
                                                key={team.id}
                                                className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                                            >
                                                <div className="flex min-w-0 items-center gap-2">
                                                    <span
                                                        className="h-2.5 w-2.5 shrink-0 rounded-full"
                                                        style={{ backgroundColor: team.avatar_color || '#0C66E4' }}
                                                    />
                                                    <span className="truncate font-medium">{team.name}</span>
                                                    <span className="text-[11px] text-[var(--text-muted)]">
                                                        ({team.member_count})
                                                    </span>
                                                </div>
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    onClick={() => void handleLinkTeam(team.id, team.name)}
                                                    data-testid={`project-link-team-${team.id}`}
                                                    className="h-7 text-xs"
                                                >
                                                    {t('projects.header.linkTeam')}
                                                </Button>
                                            </div>
                                        ))}
                                    </div>
                                )}
                            </div>
                        )}
                    </div>
                </DialogContent>
            </Dialog>

            {/* Add People Dialog */}
            <Dialog open={addPeopleOpen} onOpenChange={setAddPeopleOpen}>
                <DialogContent className="max-w-md" data-testid="project-add-people-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('projects.header.addPeople')}</DialogTitle>
                        <DialogDescription>
                            {t('projects.header.addPeopleDesc', { project: project.name })}
                        </DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitAddPeople} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label>{t('projects.header.selectRole')}</Label>
                            <Select value={personRoleId} onValueChange={setPersonRoleId}>
                                <SelectTrigger>
                                    <SelectValue placeholder={t('projects.header.selectRole')} />
                                </SelectTrigger>
                                <SelectContent>
                                    {(shareMeta?.roles ?? []).map((r) => (
                                        <SelectItem key={r.id} value={String(r.id)}>
                                            {r.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1.5">
                            <Label>{t('projects.subjectType')}</Label>
                            <Select
                                value={personSubjectType}
                                onValueChange={(val: 'user' | 'group') => {
                                    setPersonSubjectType(val);
                                    const firstId = val === 'user' ? shareMeta?.users[0]?.id : shareMeta?.groups[0]?.id;
                                    setPersonSubjectId(firstId ? String(firstId) : '');
                                }}
                            >
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="user">{t('projects.subjectUser')}</SelectItem>
                                    <SelectItem value="group">{t('projects.subjectGroup')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1.5">
                            <Label>
                                {personSubjectType === 'user' ? t('projects.subjectUser') : t('projects.subjectGroup')}
                            </Label>
                            <Select value={personSubjectId} onValueChange={setPersonSubjectId}>
                                <SelectTrigger>
                                    <SelectValue
                                        placeholder={
                                            personSubjectType === 'user'
                                                ? t('projects.header.selectUser')
                                                : t('projects.header.selectGroup')
                                        }
                                    />
                                </SelectTrigger>
                                <SelectContent>
                                    {personSubjectType === 'user'
                                        ? (shareMeta?.users ?? []).map((u) => (
                                              <SelectItem key={u.id} value={String(u.id)}>
                                                  {u.name}
                                              </SelectItem>
                                          ))
                                        : (shareMeta?.groups ?? []).map((g) => (
                                              <SelectItem key={g.id} value={String(g.id)}>
                                                  {g.name}
                                              </SelectItem>
                                          ))}
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="flex items-center justify-between pt-2">
                            <Link
                                href="/organizations/members"
                                className="text-xs text-[var(--accent-fg)] hover:underline"
                            >
                                {t('projects.header.manageAllMembers')}
                            </Link>
                            <div className="flex gap-2">
                                <Button type="button" variant="ghost" onClick={() => setAddPeopleOpen(false)}>
                                    {t('common.cancel')}
                                </Button>
                                <Button
                                    type="submit"
                                    disabled={addingPerson || !personRoleId || !personSubjectId}
                                    data-testid="project-add-people-submit"
                                >
                                    {addingPerson ? t('common.saving') : t('projects.header.addMember')}
                                </Button>
                            </div>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Save as Template Dialog */}
            <Dialog open={saveTemplateOpen} onOpenChange={setSaveTemplateOpen}>
                <DialogContent data-testid="save-template-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('templates.saveTemplateTitle')}</DialogTitle>
                        <DialogDescription>{t('templates.saveTemplateSubtitle')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitSaveTemplate} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label htmlFor="tabs-tpl-name">{t('templates.templateNameLabel')}</Label>
                            <Input
                                id="tabs-tpl-name"
                                value={templateForm.data.name}
                                onChange={(e) => templateForm.setData('name', e.target.value)}
                                required
                            />
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="tabs-tpl-cat">{t('templates.templateCategoryLabel')}</Label>
                            <Select
                                value={templateForm.data.category}
                                onValueChange={(v) => templateForm.setData('category', v)}
                            >
                                <SelectTrigger id="tabs-tpl-cat">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {BLUEPRINT_CATEGORIES.map((category) => (
                                        <SelectItem key={category} value={category}>
                                            {t(`templates.categories.${category}` as TranslationKey)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="tabs-tpl-desc">{t('templates.templateDescLabel')}</Label>
                            <Textarea
                                id="tabs-tpl-desc"
                                value={templateForm.data.description}
                                onChange={(e) => templateForm.setData('description', e.target.value)}
                                rows={3}
                            />
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setSaveTemplateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={templateForm.processing}>
                                {templateForm.processing ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Rename Tab Dialog */}
            <Dialog open={Boolean(renameTarget)} onOpenChange={(o) => !o && setRenameTarget(null)}>
                <DialogContent className="max-w-sm" data-testid="project-tab-rename-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('projects.tabActions.renameTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitRename} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label htmlFor="tab-rename-input">{t('projects.tabActions.renameLabel')}</Label>
                            <Input
                                id="tab-rename-input"
                                value={renameInput}
                                onChange={(e) => setRenameInput(e.target.value)}
                                maxLength={40}
                                data-testid="project-tab-rename-input"
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setRenameTarget(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" data-testid="project-tab-rename-submit">
                                {t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Archive / Restore Confirmation AlertDialog */}
            <AlertDialog open={archiveConfirmOpen} onOpenChange={setArchiveConfirmOpen}>
                <AlertDialogContent data-testid="archive-project-dialog">
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {project.archived_at
                                ? t('projects.menu.restoreConfirmTitle', { name: project.name })
                                : t('projects.menu.archiveConfirmTitle', { name: project.name })}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {project.archived_at
                                ? t('projects.menu.restoreConfirmDesc')
                                : t('projects.menu.archiveConfirmDesc')}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmArchiveToggle} data-testid="archive-project-confirm-btn">
                            {project.archived_at ? t('projects.restoreProject') : t('projects.archiveProject')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            <SetBackgroundDialog project={project} open={backgroundOpen} onOpenChange={setBackgroundOpen} />
            <DeleteProjectDialog project={project} open={deleteOpen} onOpenChange={setDeleteOpen} />
        </header>
    );
}
