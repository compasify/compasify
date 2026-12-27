import { Link, router, useForm, usePage } from '@inertiajs/react';
import { useBoardFilterSnapshot, useTabQuery } from '@/hooks/useSharedFilters';
import { type PinnedProjectView, type PinnedViewKind, useProjectPreferences } from '@/hooks/useProjectPreferences';
import { List as ListIcon } from 'lucide-react';
import {
    Archive,
    ArchiveRestore,
    ArrowLeft,
    ArrowRight,
    BookmarkPlus,
    FolderKanban,
    Check,
    Ellipsis,
    EyeOff,
    LoaderCircle,
    MoreVertical,
    Palette,
    Pencil,
    Plus,
    Settings,
    Star,
    Trash2,
    UserPlus,
    Users,
    X,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import {
    formatProjectAvatar,
    parseProjectAvatar,
    PROJECT_SPACE_ARTWORKS,
    ProjectAvatar,
    resolveProjectAvatarUrl,
} from '@/components/icons/JiraIcons';
import { EMPTY_FILTERS } from '@/components/boards/boardView';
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
import { Textarea } from '@/components/ui/textarea';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation, type TranslationKey } from '@/i18n';
import { isModuleEnabled } from '@/lib/modules';
import { buildJsonHeaders } from '@/lib/http';
import { initialSharedFilters, sharedFilters } from '@/lib/views/sharedFilters';
import { resolvePinnedView, withoutPin } from '@/lib/views/preferenceWrites';
import { captureCalendarPinSettings } from '@/lib/views/calendarUtils';
import type { SharedPageProps } from '@/types/auth';
import type { CalendarViewMode } from '@/types/views';
import { BLUEPRINT_CATEGORIES, type Project, type ProjectShareData, type ProjectViewConfig } from '@/types/org';
import { LinkTeamsDialog } from './LinkTeamsDialog';
import { ProjectHeaderActions } from './ProjectHeaderActions';
import { SetBackgroundDialog } from './SpaceBackgroundDialog';
import { TabScroller } from './TabScroller';
import {
    ALL_PROJECT_VIEWS,
    buildMaterializedViewsPayload,
    type ProjectViewKey,
    resolveProjectTabs,
} from './projectViews';

export { SetBackgroundDialog } from './SpaceBackgroundDialog';

function ProjectAvatarPopover({ project }: { project: Project }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [savingKey, setSavingKey] = useState<string | null>(null);
    const [uploading, setUploading] = useState(false);
    const [dragging, setDragging] = useState(false);
    const fileInputRef = useRef<HTMLInputElement>(null);

    const parsed = parseProjectAvatar(project.avatar_color, project.key);
    const hasCustomUpload = Boolean(resolveProjectAvatarUrl(project.id, project.avatar_url, project.avatar_path));
    const busy = savingKey !== null || uploading;

    const selectArtwork = (key: (typeof PROJECT_SPACE_ARTWORKS)[number]['key'], bg: string) => {
        if (busy) return;
        const encoded = formatProjectAvatar(bg, key);
        if (!hasCustomUpload && parsed.icon === key) {
            setOpen(false);
            return;
        }
        setSavingKey(key);
        router.patch(
            `/projects/${project.id}/settings`,
            { avatar_color: encoded },
            {
                preserveScroll: true,
                showProgress: false,
                onSuccess: () => {
                    setOpen(false);
                },
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
                onFinish: () => setSavingKey(null),
            },
        );
    };

    const uploadFile = (file: File | null | undefined) => {
        if (!file || busy) return;
        if (!file.type.startsWith('image/')) {
            toast.error(t('projects.header.uploadImageInvalid'));
            return;
        }
        if (file.size > 2 * 1024 * 1024) {
            toast.error(t('projects.header.uploadImageTooLarge'));
            return;
        }
        setUploading(true);
        router.post(
            `/projects/${project.id}/avatar`,
            { avatar: file },
            {
                forceFormData: true,
                preserveScroll: true,
                showProgress: false,
                onSuccess: () => {
                    setOpen(false);
                },
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
                onFinish: () => {
                    setUploading(false);
                    if (fileInputRef.current) {
                        fileInputRef.current.value = '';
                    }
                },
            },
        );
    };

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <Tooltip>
                <TooltipTrigger asChild>
                    <PopoverTrigger asChild>
                        <button
                            type="button"
                            aria-label={t('projects.header.changeIcon')}
                            data-testid="project-icon-edit-btn"
                            className="group/icon relative inline-flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-[5px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                        >
                            <ProjectAvatar
                                projectId={project.id}
                                projectKey={project.key}
                                name={project.name}
                                color={project.avatar_color}
                                avatarUrl={project.avatar_url}
                                avatarPath={project.avatar_path}
                                size="sm"
                                className="pointer-events-none h-6 w-6 rounded-[5px] transition-opacity duration-150 group-hover/icon:opacity-0 group-focus-visible/icon:opacity-0 group-aria-expanded/icon:opacity-0"
                            />
                            <span
                                aria-hidden="true"
                                className="pointer-events-none absolute inset-0 flex items-center justify-center rounded-[5px] border border-[var(--border-default)] bg-[var(--bg-hover)] text-[var(--text-primary)] opacity-0 transition-opacity duration-150 group-hover/icon:opacity-100 group-focus-visible/icon:opacity-100 group-aria-expanded/icon:opacity-100"
                            >
                                <Pencil className="size-3" />
                            </span>
                        </button>
                    </PopoverTrigger>
                </TooltipTrigger>
                <TooltipContent>{t('projects.header.changeIcon')}</TooltipContent>
            </Tooltip>
            <PopoverContent
                align="start"
                sideOffset={8}
                className="w-[min(452px,calc(100vw-2rem))] rounded-xl p-5 shadow-lg"
                data-testid="project-icon-popover"
            >
                <div className="mb-4 flex items-center justify-between gap-2">
                    <h2 className="text-[15px] font-semibold text-[var(--text-primary)]">
                        {t('projects.header.chooseIconTitle')}
                    </h2>
                    <button
                        type="button"
                        onClick={() => setOpen(false)}
                        aria-label={t('common.close')}
                        data-testid="project-icon-popover-close"
                        className="inline-flex size-7 cursor-pointer items-center justify-center rounded-md text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    >
                        <X className="size-4" />
                    </button>
                </div>

                <div className="grid grid-cols-7 gap-2.5 sm:grid-cols-9">
                    {PROJECT_SPACE_ARTWORKS.map((art) => {
                        const active = !hasCustomUpload && parsed.icon === art.key;
                        const isSavingThis = savingKey === art.key;
                        return (
                            <button
                                key={art.key}
                                type="button"
                                disabled={busy}
                                onClick={() => selectArtwork(art.key, art.bg)}
                                aria-label={art.label}
                                aria-pressed={active}
                                data-testid={`project-icon-option-${art.key}`}
                                className={`relative inline-flex aspect-square w-full cursor-pointer items-center justify-center overflow-hidden rounded-lg transition-transform hover:scale-105 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:ring-offset-2 disabled:cursor-wait ${
                                    active
                                        ? 'ring-2 ring-[var(--accent-primary)] ring-offset-2 ring-offset-[var(--bg-elevated)]'
                                        : 'hover:shadow-sm'
                                }`}
                            >
                                {art.render()}
                                {isSavingThis && (
                                    <span className="absolute inset-0 flex items-center justify-center bg-black/35 text-white">
                                        <LoaderCircle className="size-4 animate-spin" />
                                    </span>
                                )}
                            </button>
                        );
                    })}
                </div>

                <div className="my-4 border-t border-[var(--border-subtle)]" />

                <input
                    ref={fileInputRef}
                    type="file"
                    accept="image/png,image/jpeg,image/webp,image/gif"
                    className="hidden"
                    data-testid="project-icon-file-input"
                    onChange={(e) => uploadFile(e.target.files?.[0])}
                />
                <div
                    role="button"
                    tabIndex={0}
                    data-testid="project-icon-dropzone"
                    onClick={() => !busy && fileInputRef.current?.click()}
                    onKeyDown={(e) => {
                        if ((e.key === 'Enter' || e.key === ' ') && !busy) {
                            e.preventDefault();
                            fileInputRef.current?.click();
                        }
                    }}
                    onDragOver={(e) => {
                        e.preventDefault();
                        if (!busy) setDragging(true);
                    }}
                    onDragLeave={(e) => {
                        e.preventDefault();
                        setDragging(false);
                    }}
                    onDrop={(e) => {
                        e.preventDefault();
                        setDragging(false);
                        if (!busy) uploadFile(e.dataTransfer.files?.[0]);
                    }}
                    className={`flex cursor-pointer flex-col items-center justify-center rounded-lg border border-dashed px-4 py-5 text-center transition-colors ${
                        dragging
                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                            : 'border-[var(--border-strong)] bg-[var(--bg-surface)]/40 hover:border-[var(--accent-primary)] hover:bg-[var(--bg-hover)]/40'
                    }`}
                >
                    {uploading ? (
                        <span className="inline-flex items-center gap-2 text-sm font-medium text-[var(--text-secondary)]">
                            <LoaderCircle className="size-4 animate-spin text-[var(--accent-primary)]" />
                            {t('projects.header.uploadImageUploading')}
                        </span>
                    ) : (
                        <>
                            <span className="text-sm font-medium text-[var(--accent-fg)] underline underline-offset-2">
                                {t('projects.header.uploadImageLink')}
                            </span>
                            <span className="mt-1 text-xs text-[var(--text-muted)]">
                                {t('projects.header.uploadImageHint')}
                            </span>
                        </>
                    )}
                </div>
            </PopoverContent>
        </Popover>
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

export function ProjectTabs({
    project,
    activeTab,
    calendarViewMode,
}: {
    project: Project;
    activeTab?: string;
    calendarViewMode?: CalendarViewMode;
}) {
    const { t } = useTranslation();
    const { url, props } = usePage<SharedPageProps>();
    const base = `/projects/${project.id}`;
    const location = new URL(url, 'http://project.local');
    const path = location.pathname;

    const projectContext = props.projectContext?.projectId === project.id ? props.projectContext : null;
    const isStarred = projectContext?.isStarred ?? props.starredProjectIds?.includes(project.id) ?? false;
    const canAdminister = projectContext?.canAdminister ?? false;
    const contributingTeams = projectContext?.contributingTeams ?? [];

    const visibleTabs = resolveProjectTabs(project, t).filter((tab) => isModuleEnabled(props.enabledModules, tab.key));
    const tabQuery = useTabQuery();
    const boardFilters = useBoardFilterSnapshot();
    const { preferences, save: savePreferences, saving: savingPreferences } = useProjectPreferences(project.id);
    const pinnedLists = preferences.pinnedLists ?? [];
    const pinnedViews = preferences.pinnedViews ?? [];
    const params = location.searchParams;
    const currentView = (['board', 'calendar', 'timeline'] as const).find((kind) => path === `${base}/${kind}`);
    const { pin: activePin, unavailable: unavailablePin } = currentView
        ? resolvePinnedView(url, currentView, pinnedViews)
        : {};
    const [pinDialog, setPinDialog] = useState<{ kind: PinnedViewKind; id?: string }>();
    const pinBlocked = Boolean(pinDialog?.kind === 'board' && !pinDialog.id && boardFilters?.hasUnappliedCql);
    const [pinName, setPinName] = useState('');
    const [savingPins, setSavingPins] = useState(false);
    const activeList =
        path === `${base}/issues` ? pinnedLists.find((v) => String(v.id) === params.get('list')) : undefined;
    async function changePins(index: number, move: number) {
        const location = window.location.href;
        const ids = pinnedLists.map((v) => v.id);
        const [id] = ids.splice(index, 1);
        if (move) ids.splice(index + move, 0, id);
        if (
            (await savePreferences({ pinnedLists: ids })) &&
            window.location.href === location &&
            !move &&
            activeList?.id === id
        )
            router.visit(`${base}/issues`);
    }

    function pinnedHref(view: PinnedProjectView) {
        const query = new URLSearchParams({ pinned: view.id });
        return `${base}/${view.kind}?${query}`;
    }

    async function savePin() {
        if (!pinDialog || !pinName.trim() || savingPins) return;
        const { id, kind } = pinDialog;
        if (pinBlocked || (!id && savingPreferences)) return;
        if (id && !pinnedViews.some((view) => view.id === id)) {
            toast.error(t('projectUi.pinAlreadyRemoved'));
            setPinDialog(undefined);
            return;
        }
        const location = window.location.href;
        const pin = {
            id:
                id ??
                Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) =>
                    byte.toString(16).padStart(2, '0'),
                ).join(''),
            kind,
            name: pinName.trim(),
        };
        const currentSettings = preferences.viewSettings?.[activePin?.id ?? kind];
        const settings =
            kind === 'calendar' && calendarViewMode
                ? captureCalendarPinSettings(calendarViewMode, currentSettings, activePin ? undefined : preferences)
                : { ...currentSettings };
        settings.filters =
            initialSharedFilters(`?${tabQuery}`, settings.filters ?? preferences.filters) ??
            sharedFilters(EMPTY_FILTERS);
        if (kind === 'board' && boardFilters) {
            const { filters, quickFilterIds, cql, search } = boardFilters;
            settings.boardFilters = { filters, quickFilterIds, cql, search };
        }
        if (!activePin && kind === 'timeline') settings.scale ??= preferences.scale;
        if (!activePin && kind === 'board') settings.boardVersion ??= preferences.boardVersion;
        setSavingPins(true);
        const saved = await savePreferences(
            id
                ? { pinnedViews: pinnedViews.map((view) => (view.id === id ? pin : view)) }
                : { pinnedViews: [...pinnedViews, pin], viewSettings: { [pin.id]: settings } },
            { capturesCurrentView: !id },
        );
        setSavingPins(false);
        if (!saved) return;
        setPinDialog(undefined);
        if (!id && window.location.href === location) router.visit(pinnedHref(pin));
    }

    async function changePinnedView(index: number, move: number) {
        if (savingPins) return;
        const location = window.location.href;
        const next = [...pinnedViews];
        const [pin] = next.splice(index, 1);
        if (!pin) return;
        if (move) next.splice(index + move, 0, pin);
        setSavingPins(true);
        const saved = await savePreferences({ pinnedViews: next });
        setSavingPins(false);
        if (saved && window.location.href === location && !move && activePin?.id === pin.id)
            router.visit(withoutPin(url), { replace: true });
    }

    const isActive = (tabKey: ProjectViewKey, href: string) => {
        if (activeTab) return tabKey === activeTab;
        return href === `${base}/board` ? path === href : path === href || path.startsWith(`${href}/`);
    };

    // Link Contributing Teams dialog
    const [teamsOpen, setTeamsOpen] = useState(false);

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

    // Inline Name, Background, Archive, Delete dialogs
    const [editingName, setEditingName] = useState(false);
    const [nameDraft, setNameDraft] = useState(project.name);
    const [savingName, setSavingName] = useState(false);
    const nameInputRef = useRef<HTMLInputElement>(null);
    const [backgroundOpen, setBackgroundOpen] = useState(false);
    const [archiveConfirmOpen, setArchiveConfirmOpen] = useState(false);
    const [deleteOpen, setDeleteOpen] = useState(false);

    useEffect(() => {
        if (!editingName) {
            setNameDraft(project.name);
        }
    }, [editingName, project.name]);

    useEffect(() => {
        if (editingName) {
            nameInputRef.current?.focus();
            nameInputRef.current?.select();
        }
    }, [editingName]);

    const tabListRef = useRef<HTMLDivElement>(null);
    useEffect(() => {
        const list = tabListRef.current;
        const tab = list?.querySelector('[role="tab"][aria-selected="true"]');
        if (!list || !tab) return;
        // Fonts and badges change the widths after the first paint, which would leave the tab cut off.
        const observer = new ResizeObserver(() => tab.scrollIntoView({ block: 'nearest', inline: 'center' }));
        observer.observe(list);
        for (const child of list.children) observer.observe(child);
        return () => observer.disconnect();
    }, [activeTab]);

    const startEditingName = () => {
        if (!canAdminister || savingName) return;
        setNameDraft(project.name);
        setEditingName(true);
    };

    const cancelNameEdit = () => {
        if (savingName) return;
        setNameDraft(project.name);
        setEditingName(false);
    };

    const commitNameEdit = (fromBlur = false) => {
        if (savingName) return;
        const trimmed = nameDraft.trim();
        if (!trimmed) {
            if (fromBlur) {
                cancelNameEdit();
            } else {
                toast.error(t('projects.header.nameRequired'));
                nameInputRef.current?.focus();
            }
            return;
        }
        if (trimmed === project.name.trim()) {
            setEditingName(false);
            return;
        }
        setSavingName(true);
        router.patch(
            `${base}/settings`,
            { name: trimmed },
            {
                preserveScroll: true,
                showProgress: false,
                onSuccess: () => {
                    setEditingName(false);
                },
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                    nameInputRef.current?.focus();
                },
                onFinish: () => setSavingName(false),
            },
        );
    };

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
    const [previewKey, setPreviewKey] = useState<ProjectViewKey>();
    const availableViews = ALL_PROJECT_VIEWS.filter(
        (view) => isModuleEnabled(props.enabledModules, view.key) && !visibleTabs.some((tab) => tab.key === view.key),
    );
    const preview =
        ALL_PROJECT_VIEWS.find((view) => view.key === previewKey) ?? availableViews[0] ?? ALL_PROJECT_VIEWS[0];
    const previewEnabled = visibleTabs.some((tab) => tab.key === preview.key);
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
                    setViewPickerOpen(false);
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
        const nextHref = enabled
            ? ALL_PROJECT_VIEWS.find((view) => view.key === key)?.href(project.id)
            : wasActive
              ? visibleTabs.find((vt) => vt.key === nextVisibleKeys[0])?.href
              : undefined;

        persistViews(buildMaterializedViewsPayload(nextVisibleKeys, project.view_config), nextHref);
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
        <header className="shrink-0 px-4 pt-5 sm:px-6 sm:pt-6" data-testid="project-tabs">
            {unavailablePin && (
                <p role="status" className="mb-2 text-sm text-[var(--text-muted)]">
                    {t('projectUi.pinUnavailable')}{' '}
                    <Link href={withoutPin(url)} replace className="underline">
                        {t('projectUi.openDefaultView')}
                    </Link>
                </p>
            )}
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
                    {canAdminister ? (
                        <ProjectAvatarPopover project={project} />
                    ) : (
                        <ProjectAvatar
                            projectId={project.id}
                            projectKey={project.key}
                            name={project.name}
                            color={project.avatar_color}
                            avatarUrl={project.avatar_url}
                            avatarPath={project.avatar_path}
                            size="sm"
                            className="h-6 w-6 rounded-[5px]"
                        />
                    )}
                    {canAdminister && editingName ? (
                        <form
                            onSubmit={(e) => {
                                e.preventDefault();
                                commitNameEdit();
                            }}
                            className="relative inline-flex items-center"
                        >
                            <input
                                ref={nameInputRef}
                                type="text"
                                value={nameDraft}
                                disabled={savingName}
                                maxLength={120}
                                onChange={(e) => setNameDraft(e.target.value)}
                                onBlur={() => commitNameEdit(true)}
                                onKeyDown={(e) => {
                                    if (e.key === 'Escape') {
                                        e.preventDefault();
                                        cancelNameEdit();
                                    }
                                }}
                                aria-label={t('projects.header.editName')}
                                data-testid="project-title-input"
                                style={{ width: `${Math.min(Math.max(nameDraft.length + 2, 12), 42)}ch` }}
                                className="h-8 min-w-[140px] max-w-[min(420px,60vw)] rounded-md border border-[var(--focus-ring)] bg-[var(--bg-canvas)] px-2 text-xl font-semibold tracking-tight text-[var(--text-primary)] shadow-2xs outline-none ring-1 ring-[var(--focus-ring)] disabled:opacity-60"
                            />
                            <div className="absolute top-full right-0 z-30 mt-1 flex items-center gap-1">
                                <button
                                    type="submit"
                                    disabled={savingName}
                                    onMouseDown={(e) => e.preventDefault()}
                                    aria-label={t('common.save')}
                                    data-testid="project-title-save-btn"
                                    className="inline-flex size-7 cursor-pointer items-center justify-center rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-sm transition-colors hover:bg-[var(--bg-hover)] disabled:opacity-50"
                                >
                                    {savingName ? (
                                        <LoaderCircle className="size-3.5 animate-spin" />
                                    ) : (
                                        <Check className="size-3.5" />
                                    )}
                                </button>
                                <button
                                    type="button"
                                    disabled={savingName}
                                    onMouseDown={(e) => e.preventDefault()}
                                    onClick={cancelNameEdit}
                                    aria-label={t('common.cancel')}
                                    data-testid="project-title-cancel-btn"
                                    className="inline-flex size-7 cursor-pointer items-center justify-center rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-sm transition-colors hover:bg-[var(--bg-hover)] disabled:opacity-50"
                                >
                                    <X className="size-3.5" />
                                </button>
                            </div>
                        </form>
                    ) : canAdminister ? (
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <button
                                    type="button"
                                    onClick={startEditingName}
                                    data-testid="project-title-edit-btn"
                                    className="-mx-1.5 inline-flex max-w-full cursor-text items-center rounded-md px-1.5 py-0.5 text-left transition-colors hover:bg-[var(--bg-hover)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                                >
                                    <h1 className="truncate text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                                        {project.name}
                                    </h1>
                                </button>
                            </TooltipTrigger>
                            <TooltipContent>{t('projects.header.editName')}</TooltipContent>
                        </Tooltip>
                    ) : (
                        <h1 className="truncate text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                            {project.name}
                        </h1>
                    )}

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
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                onClick={() => setTeamsOpen(true)}
                                aria-label={t('projects.header.linkTeams')}
                                data-testid="project-link-teams-btn"
                                className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                            >
                                <Users className="h-4 w-4" />
                            </Button>
                        </TooltipTrigger>
                        <TooltipContent>{t('projects.header.linkTeams')}</TooltipContent>
                    </Tooltip>

                    {/* Project ... More Menu */}
                    <DropdownMenu>
                        <Tooltip>
                            <TooltipTrigger asChild>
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
                            </TooltipTrigger>
                            <TooltipContent>{t('projects.menu.moreActions')}</TooltipContent>
                        </Tooltip>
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
                                    <FolderKanban className="h-3.5 w-3.5" />
                                    <span>{t('planning.portfolio')}</span>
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
            <div className="-mx-4 mt-3 flex items-center gap-0.5 border-b border-[var(--border-default)] px-4 sm:-mx-6 sm:px-6">
                <TabScroller label={t('projects.tabs.nav')} scrollRef={tabListRef}>
                    {visibleTabs.map((tab, index) => {
                        const Icon = tab.icon;
                        const active = !activeList && !activePin && !unavailablePin && isActive(tab.key, tab.href);
                        return (
                            <div
                                key={tab.key}
                                className={`group relative -mb-px flex shrink-0 items-center border-b-2 transition-colors ${
                                    active
                                        ? 'border-[var(--accent-primary)] text-[var(--accent-fg)]'
                                        : 'border-transparent text-[var(--text-secondary)] hover:border-[var(--border-strong,var(--border-default))] hover:text-[var(--text-primary)]'
                                }`}
                            >
                                {canAdminister && (
                                    <DropdownMenu modal={false}>
                                        <DropdownMenuTrigger asChild>
                                            <button
                                                type="button"
                                                aria-label={`${t('projects.tabActions.more')}: ${tab.label}`}
                                                data-testid={`project-tab-more-${tab.key}`}
                                                className="group/menu ml-0.5 mb-1 grid size-6 cursor-pointer place-items-center rounded hover:bg-[var(--bg-hover)] focus-visible:ring-2 focus-visible:ring-inset"
                                            >
                                                <Icon className="size-3.5 group-hover:hidden group-focus-visible/menu:hidden group-aria-expanded/menu:hidden" />
                                                <MoreVertical className="hidden size-3.5 group-hover:block group-focus-visible/menu:block group-aria-expanded/menu:block" />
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
                                <Link
                                    href={
                                        tabQuery &&
                                        ['summary', 'board', 'issues', 'backlog', 'calendar', 'timeline'].includes(
                                            tab.key,
                                        )
                                            ? `${tab.href}?${tabQuery}`
                                            : tab.href
                                    }
                                    role="tab"
                                    aria-selected={active}
                                    data-testid={`project-tab-${tab.key}`}
                                    className={`flex items-center gap-1.5 pt-1 pr-2 pb-2 text-[13px] font-medium whitespace-nowrap ${canAdminister ? 'pl-0.5' : 'pl-2'}`}
                                >
                                    {!canAdminister && <Icon className="size-3.5" />}
                                    <span>{tab.label}</span>
                                </Link>
                            </div>
                        );
                    })}

                    {pinnedLists.map((view, index) => (
                        <div
                            key={`list-${view.id}`}
                            className={`group flex shrink-0 items-center border-b-2 ${activeList?.id === view.id ? 'border-[var(--accent-primary)] text-[var(--accent-fg)]' : 'border-transparent text-[var(--text-secondary)]'}`}
                        >
                            <DropdownMenu modal={false}>
                                <DropdownMenuTrigger asChild>
                                    <button
                                        type="button"
                                        aria-label={`${t('projects.tabActions.more')}: ${view.name}`}
                                        className="mb-1 grid size-6 cursor-pointer place-items-center rounded hover:bg-[var(--bg-hover)]"
                                    >
                                        <ListIcon className="size-3.5 group-hover:hidden" />
                                        <MoreVertical className="hidden size-3.5 group-hover:block" />
                                    </button>
                                </DropdownMenuTrigger>
                                <DropdownMenuContent align="start">
                                    <DropdownMenuItem disabled={!index} onSelect={() => void changePins(index, -1)}>
                                        <ArrowLeft />
                                        {t('projects.tabActions.moveLeft')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        disabled={index === pinnedLists.length - 1}
                                        onSelect={() => void changePins(index, 1)}
                                    >
                                        <ArrowRight />
                                        {t('projects.tabActions.moveRight')}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem onSelect={() => void changePins(index, 0)}>
                                        <EyeOff />
                                        {t('projectUi.remove')}
                                    </DropdownMenuItem>
                                </DropdownMenuContent>
                            </DropdownMenu>
                            <Link
                                href={`${base}/issues?list=${view.id}`}
                                role="tab"
                                aria-selected={activeList?.id === view.id}
                                className="max-w-48 truncate py-2 pr-2 text-[13px] font-medium"
                            >
                                {view.name}
                            </Link>
                        </div>
                    ))}
                    {pinnedViews.map((view, index) => {
                        const Icon = ALL_PROJECT_VIEWS.find((definition) => definition.key === view.kind)!.icon;
                        const active = activePin?.id === view.id;
                        return (
                            <div
                                key={view.id}
                                className={`group flex shrink-0 items-center border-b-2 ${active ? 'border-[var(--accent-primary)] text-[var(--accent-fg)]' : 'border-transparent text-[var(--text-secondary)]'}`}
                            >
                                <DropdownMenu modal={false}>
                                    <DropdownMenuTrigger asChild>
                                        <button
                                            type="button"
                                            aria-label={`${t('projects.tabActions.more')}: ${view.name}`}
                                            className="mb-1 grid size-6 cursor-pointer place-items-center rounded hover:bg-[var(--bg-hover)]"
                                        >
                                            <Icon className="size-3.5 group-hover:hidden" />
                                            <MoreVertical className="hidden size-3.5 group-hover:block" />
                                        </button>
                                    </DropdownMenuTrigger>
                                    <DropdownMenuContent align="start">
                                        <DropdownMenuItem
                                            disabled={savingPins}
                                            onSelect={() => {
                                                setPinName(view.name);
                                                setPinDialog({ kind: view.kind, id: view.id });
                                            }}
                                        >
                                            <Pencil />
                                            {t('projects.tabActions.rename')}
                                        </DropdownMenuItem>
                                        <DropdownMenuItem
                                            disabled={savingPins || !index}
                                            onSelect={() => void changePinnedView(index, -1)}
                                        >
                                            <ArrowLeft />
                                            {t('projects.tabActions.moveLeft')}
                                        </DropdownMenuItem>
                                        <DropdownMenuItem
                                            disabled={savingPins || index === pinnedViews.length - 1}
                                            onSelect={() => void changePinnedView(index, 1)}
                                        >
                                            <ArrowRight />
                                            {t('projects.tabActions.moveRight')}
                                        </DropdownMenuItem>
                                        <DropdownMenuItem
                                            disabled={savingPins}
                                            onSelect={() => void changePinnedView(index, 0)}
                                        >
                                            <EyeOff />
                                            {t('projectUi.remove')}
                                        </DropdownMenuItem>
                                    </DropdownMenuContent>
                                </DropdownMenu>
                                <Link
                                    href={pinnedHref(view)}
                                    role="tab"
                                    aria-selected={active}
                                    className="max-w-48 truncate py-2 pr-2 text-[13px] font-medium"
                                >
                                    {view.name}
                                </Link>
                            </div>
                        );
                    })}
                </TabScroller>
                {currentView && !unavailablePin && (
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="mb-1 size-7 shrink-0"
                        aria-label={t('projectUi.pinView')}
                        title={t(savingPreferences ? 'projectUi.pinSettingsSaving' : 'projectUi.pinView')}
                        disabled={savingPreferences}
                        onClick={() => {
                            if (pinnedViews.length >= 12) {
                                toast.error(t('projectUi.pinnedViewLimit'));
                                return;
                            }
                            setPinName('');
                            setPinDialog({ kind: currentView });
                        }}
                    >
                        <BookmarkPlus className="size-4" />
                    </Button>
                )}
                <Dialog open={!!pinDialog} onOpenChange={(open) => !open && setPinDialog(undefined)}>
                    <DialogContent>
                        <DialogHeader>
                            <DialogTitle>
                                {t(pinDialog?.id ? 'projects.tabActions.rename' : 'projectUi.pinView')}
                            </DialogTitle>
                            <DialogDescription>{t('projectUi.privateViewHint')}</DialogDescription>
                        </DialogHeader>
                        <form
                            className="space-y-3"
                            onSubmit={(event) => {
                                event.preventDefault();
                                void savePin();
                            }}
                        >
                            <Label htmlFor="pinned-view-name">{t('projectUi.pinnedViewName')}</Label>
                            <Input
                                id="pinned-view-name"
                                value={pinName}
                                onChange={(event) => setPinName(event.target.value)}
                                maxLength={80}
                                required
                                autoFocus
                            />
                            {pinBlocked && (
                                <p role="status" className="text-sm text-[var(--text-muted)]">
                                    {t('projectUi.applyCqlBeforePin')}
                                </p>
                            )}
                            {!pinDialog?.id && savingPreferences && !savingPins && (
                                <p role="status" className="text-sm text-[var(--text-muted)]">
                                    {t('projectUi.pinSettingsSaving')}
                                </p>
                            )}
                            <div className="flex justify-end">
                                <Button
                                    type="submit"
                                    disabled={
                                        savingPins ||
                                        pinBlocked ||
                                        (!pinDialog?.id && savingPreferences) ||
                                        !pinName.trim()
                                    }
                                >
                                    {t('common.save')}
                                </Button>
                            </div>
                        </form>
                    </DialogContent>
                </Dialog>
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
                        <PopoverContent
                            align="start"
                            className="grid h-[min(25rem,var(--radix-popover-content-available-height))] w-[min(38rem,94vw)] grid-cols-[43%_1fr] overflow-hidden p-0"
                            data-testid="project-view-picker-popover"
                        >
                            <div className="overflow-y-auto py-2">
                                <p className="px-4 py-1 text-xs font-semibold">{t('views.table.views')}</p>
                                {[
                                    ...availableViews,
                                    ...ALL_PROJECT_VIEWS.filter((v) => visibleTabs.some((tab) => tab.key === v.key)),
                                ].map((view) => {
                                    const Icon = view.icon;
                                    const enabled = visibleTabs.some((vt) => vt.key === view.key);
                                    return (
                                        <button
                                            type="button"
                                            aria-pressed={preview.key === view.key}
                                            onClick={() => setPreviewKey(view.key)}
                                            onFocus={() => setPreviewKey(view.key)}
                                            key={view.key}
                                            className="flex w-full cursor-pointer items-center gap-2 border-l-2 border-transparent px-3 py-2 text-left text-sm hover:bg-[var(--bg-hover)] aria-pressed:border-[var(--accent-primary)] aria-pressed:bg-[var(--accent-subtle)] aria-pressed:text-[var(--accent-fg)]"
                                        >
                                            <Icon className="size-4 shrink-0" />
                                            <span>{t(view.defaultLabelKey)}</span>
                                            {enabled && <span className="ml-auto">✓</span>}
                                        </button>
                                    );
                                })}
                            </div>
                            <div className="overflow-y-auto border-l border-[var(--border-default)] bg-[var(--bg-subtle)] p-3 sm:p-6">
                                <div
                                    aria-hidden
                                    className="mb-4 flex h-32 items-center justify-center rounded bg-[var(--accent-subtle)] p-4"
                                >
                                    <div className="flex h-full w-full items-center gap-3 rounded bg-[var(--bg-canvas)] p-3 shadow-sm">
                                        <preview.icon className="size-10 shrink-0 text-[var(--accent-fg)]" />
                                        <div className="flex flex-1 flex-wrap gap-1">
                                            {Array.from({ length: preview.key === 'calendar' ? 15 : 6 }, (_, i) => (
                                                <span
                                                    key={i}
                                                    className="rounded-sm bg-[var(--accent-primary)]"
                                                    style={{
                                                        opacity: i % 3 === 0 ? 0.55 : 0.18,
                                                        width:
                                                            preview.key === 'calendar'
                                                                ? '16%'
                                                                : preview.key === 'board'
                                                                  ? '28%'
                                                                  : preview.key === 'timeline'
                                                                    ? '54%'
                                                                    : i % 2
                                                                      ? '25%'
                                                                      : '66%',
                                                        height: preview.key === 'board' ? 27 : 12,
                                                        marginLeft: preview.key === 'timeline' ? `${i * 6}%` : 0,
                                                    }}
                                                />
                                            ))}
                                        </div>
                                    </div>
                                </div>
                                <h3 className="font-semibold">{t(preview.defaultLabelKey)}</h3>
                                <p className="my-3 text-sm text-[var(--text-secondary)]">
                                    {t(`projectUi.descriptions.${preview.key}`)}
                                </p>
                                <Button
                                    type="button"
                                    size="sm"
                                    className="h-auto min-h-8 max-w-full py-1.5 whitespace-normal"
                                    variant={previewEnabled ? 'outline' : 'default'}
                                    disabled={previewEnabled && visibleTabs.length <= 1}
                                    data-testid={`project-view-toggle-${preview.key}`}
                                    onClick={() => toggleViewEnabled(preview.key, !previewEnabled)}
                                >
                                    {t(previewEnabled ? 'projectUi.remove' : 'projectUi.add')}
                                </Button>
                            </div>
                        </PopoverContent>
                    </Popover>
                )}
            </div>

            {/* Link Contributing Teams Dialog */}
            <LinkTeamsDialog
                project={project}
                canAdminister={canAdminister}
                open={teamsOpen}
                onOpenChange={setTeamsOpen}
            />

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
