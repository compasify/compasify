import { router } from '@inertiajs/react';
import { FolderKanban, Globe, Plus, Trash2, UserCheck, UserPlus, Users } from 'lucide-react';
import { type ReactNode, useCallback, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { FlowPicker } from '@/components/approvals/FlowPicker';
import { useApprovalFlow } from '@/components/approvals/useApprovalFlow';
import {
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
    SettingsTable,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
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
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { type TranslationKey, useTranslation } from '@/i18n';
import { docsRequest, docsSpaceUrl, normalizeSpaceKeyInput, isUntitled } from '@/lib/docsApi';
import { GitSyncSettingsTab } from './GitSyncSettingsTab';
import type {
    DocsGroupSummary,
    DocsPermissionKey,
    DocsSpace,
    PageSpaceDto,
    PageSpaceKind,
    PageTreeItem,
    SpaceGuestDto,
    SpaceGuestRole,
    SpacePermissionDto,
    SpacePermissionSubjectType,
    SpaceRetentionPolicyDto,
    SpaceSidebarLink,
} from '@/types/docs';
import type { MentionSearchResponse, MentionUserItem } from '@/types/issue';
import { PageTypeIcon } from './PageTypeIcon';

const SPACE_EMOJI_CHOICES = ['📚', '📘', '🛠️', '🚀', '🛡️', '🧭', '🏢', '🎨', '🧪', '⚙️', '📣', '👥'];
const NO_HOME_PAGE = '__none__';
const WHOLE_SPACE_GUEST = '__whole_space__';

const ALL_PERMISSIONS: DocsPermissionKey[] = [
    'view_space',
    'create_edit_pages',
    'delete_pages',
    'export_pages',
    'comment_pages',
    'restrict_pages',
    'admin_space',
];

type MatrixSubjectRow = {
    rowKey: string;
    subject_type: SpacePermissionSubjectType;
    subject_id: number;
    label: string;
    permissions: Set<DocsPermissionKey>;
};

type LinkImpact = { unapproved_public_links: number; public_links_losing_subpages: number };

/** What requiring approval would change for the space's public links. */
function linkWarnings(impact: LinkImpact, t: ReturnType<typeof useTranslation>['t']): string[] {
    return [
        impact.unapproved_public_links > 0 &&
            t('docs.spaces.unapprovedPublicLinks', { count: impact.unapproved_public_links }),
        impact.public_links_losing_subpages > 0 &&
            t('docs.spaces.publicLinksLosingSubpages', { count: impact.public_links_losing_subpages }),
    ].filter((warning): warning is string => warning !== false);
}

function spaceIdentifier(space: DocsSpace | PageSpaceDto): string {
    if (space.key) return encodeURIComponent(space.key);
    if (space.id) return String(space.id);
    return 'WORKSPACE';
}

const SUBJECT_KEYS: Record<SpacePermissionSubjectType, TranslationKey> = {
    user: 'docs.share.subjectUser',
    group: 'docs.publicLink.subjectGroup',
    project_role: 'projects.notifications.recipients.project_role',
    org_members: 'docs.permissions.orgMembers',
};

const SUBJECT_ICONS = { user: UserCheck, group: Users, project_role: FolderKanban, org_members: Globe };

/** Settings rows line up with the dialog body, which already has its own side padding. */
const DIALOG_ROW = 'px-0 hover:bg-transparent';

function DialogSection({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
    return (
        <section className="space-y-4 border-t border-[var(--border-subtle)] pt-5">
            <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="text-xs font-semibold text-[var(--text-primary)]">{title}</h3>
                {action}
            </div>
            {children}
        </section>
    );
}

function DialogActions({ children }: { children: ReactNode }) {
    return (
        <div className="flex flex-col-reverse gap-2 border-t border-[var(--border-subtle)] pt-4 sm:flex-row sm:items-center sm:justify-end">
            {children}
        </div>
    );
}

function SpaceIconPicker({ value, onChange }: { value: string; onChange: (emoji: string) => void }) {
    const { t } = useTranslation();
    return (
        <Popover>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    variant="outline"
                    className="mt-5 size-10 shrink-0 p-0 text-xl"
                    aria-label={t('docs.banner.changeIcon')}
                >
                    {value}
                </Button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-64 p-2">
                <div className="grid grid-cols-6 gap-1">
                    {SPACE_EMOJI_CHOICES.map((em) => (
                        <button
                            key={em}
                            type="button"
                            onClick={() => onChange(em)}
                            className="flex size-9 cursor-pointer items-center justify-center rounded text-lg hover:bg-[var(--bg-hover)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                        >
                            {em}
                        </button>
                    ))}
                </div>
            </PopoverContent>
        </Popover>
    );
}

export function SpaceSettingsModal({
    open,
    onOpenChange,
    mode,
    space,
    tree = [],
    initialTab = 'general',
    onSpaceSaved,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    mode: 'create' | 'manage';
    space?: DocsSpace;
    tree?: PageTreeItem[];
    initialTab?: 'general' | 'permissions' | 'guests' | 'retention' | 'git-sync';
    onSpaceSaved?: (space: PageSpaceDto) => void;
}) {
    const { t, locale } = useTranslation();
    const [tab, setTab] = useState<'general' | 'permissions' | 'guests' | 'retention' | 'git-sync'>(initialTab);

    // Create / General state
    const [name, setName] = useState('');
    const [key, setKey] = useState('');
    const [keyEdited, setKeyEdited] = useState(false);
    const [kind, setKind] = useState<PageSpaceKind>('workspace');
    const [description, setDescription] = useState('');
    const [iconEmoji, setIconEmoji] = useState('📚');
    const [createInitialHome, setCreateInitialHome] = useState(true);
    const [homePageId, setHomePageId] = useState<string>(NO_HOME_PAGE);
    const [sidebarLinks, setSidebarLinks] = useState<SpaceSidebarLink[]>([]);
    const [approvalEditBehavior, setApprovalEditBehavior] = useState<'mark_edited' | 'reset_status'>('mark_edited');
    const [defaultOpenMode, setDefaultOpenMode] = useState<'view' | 'edit'>('view');
    const [defaultVerifyDays, setDefaultVerifyDays] = useState<string>('90');
    const [allowPublicLinks, setAllowPublicLinks] = useState(true);
    const [allowGuestAccess, setAllowGuestAccess] = useState(true);
    const [requireChangeRequests, setRequireChangeRequests] = useState(false);
    const [requireApproval, setRequireApproval] = useState(false);
    const [linkImpact, setLinkImpact] = useState<LinkImpact | null>(null);
    const [savingGeneral, setSavingGeneral] = useState(false);
    const approvalFlow = useApprovalFlow(
        open && mode === 'manage' && space ? `/docs/spaces/${spaceIdentifier(space)}/approval-flow` : null,
    );
    const [deleteConfirmOpen, setDeleteConfirmOpen] = useState(false);
    const [deleting, setDeleting] = useState(false);

    // Permissions matrix state
    const [permRows, setPermRows] = useState<MatrixSubjectRow[]>([]);
    const [permLoading, setPermLoading] = useState(false);
    const [permSaving, setPermSaving] = useState(false);
    const [groups, setGroups] = useState<DocsGroupSummary[]>([]);
    const [groupPickerOpen, setGroupPickerOpen] = useState(false);
    const [userPickerOpen, setUserPickerOpen] = useState(false);
    const [userQuery, setUserQuery] = useState('');
    const [userResults, setUserResults] = useState<MentionUserItem[]>([]);

    // Guests state
    const [guests, setGuests] = useState<SpaceGuestDto[]>([]);
    const [guestsLoading, setGuestsLoading] = useState(false);
    const [guestEmail, setGuestEmail] = useState('');
    const [guestName, setGuestName] = useState('');
    const [guestScope, setGuestScope] = useState<string>(WHOLE_SPACE_GUEST);
    const [guestRole, setGuestRole] = useState<SpaceGuestRole>('viewer');
    const [guestExpiresAt, setGuestExpiresAt] = useState('');
    const [invitingGuest, setInvitingGuest] = useState(false);
    const [guestToRevoke, setGuestToRevoke] = useState<SpaceGuestDto | null>(null);

    // Retention state
    const [retEnabled, setRetEnabled] = useState(false);
    const [retTrashDays, setRetTrashDays] = useState('');
    const [retDraftDays, setRetDraftDays] = useState('');
    const [retArchiveDays, setRetArchiveDays] = useState('');
    const [retLoading, setRetLoading] = useState(false);
    const [retSaving, setRetSaving] = useState(false);

    useEffect(() => {
        if (!open) return;
        setTab(initialTab);
        if (mode === 'create') {
            setName('');
            setKey('');
            setKeyEdited(false);
            setKind('workspace');
            setDescription('');
            setIconEmoji('📚');
            setCreateInitialHome(true);
        } else if (space) {
            setName(space.name ?? (space.project?.name ? `${space.project.name}` : 'Workspace Docs'));
            setKey(space.key ?? 'WORKSPACE');
            setKind(space.kind ?? (space.scope === 'project' ? 'project' : 'workspace'));
            setDescription(space.description ?? '');
            setIconEmoji(space.icon_emoji ?? '📚');
            setHomePageId(space.home_page_id ? String(space.home_page_id) : NO_HOME_PAGE);
            setSidebarLinks(Array.isArray(space.sidebar_links) ? space.sidebar_links : []);
            setApprovalEditBehavior(space.settings?.approval_edit_behavior ?? 'mark_edited');
            setDefaultOpenMode(space.settings?.default_open_mode === 'edit' ? 'edit' : 'view');
            setDefaultVerifyDays(String(space.settings?.default_verify_days ?? 90));
            setAllowPublicLinks(space.settings?.allow_public_links !== false);
            setAllowGuestAccess(space.settings?.allow_guest_access !== false);
            setRequireChangeRequests(space.settings?.require_change_requests === true);
            setRequireApproval(space.settings?.require_approval_to_publish === true);
            setLinkImpact(null);
        }
    }, [open, mode, space, initialTab]);

    const loadPermissions = useCallback(async () => {
        if (!space || mode !== 'manage') return;
        setPermLoading(true);
        const sid = spaceIdentifier(space);
        const res = await docsRequest<{
            permissions?: SpacePermissionDto[];
            groups?: DocsGroupSummary[];
        }>('GET', `/docs/spaces/${sid}/permissions`);
        setPermLoading(false);
        if (!res.ok || !res.data) return;
        if (Array.isArray(res.data.groups)) setGroups(res.data.groups);

        const list = Array.isArray(res.data.permissions)
            ? res.data.permissions
            : Array.isArray(res.data)
              ? (res.data as unknown as SpacePermissionDto[])
              : [];

        const grouped = new Map<string, MatrixSubjectRow>();
        const orgRowKey = 'org_members:0';
        grouped.set(orgRowKey, {
            rowKey: orgRowKey,
            subject_type: 'org_members',
            subject_id: 0,
            label: t('docs.permissions.orgMembers'),
            permissions: new Set<DocsPermissionKey>(),
        });
        for (const item of list) {
            const rKey = `${item.subject_type}:${item.subject_id}`;
            if (!grouped.has(rKey)) {
                grouped.set(rKey, {
                    rowKey: rKey,
                    subject_type: item.subject_type,
                    subject_id: item.subject_id,
                    label:
                        item.label ??
                        (item.subject_type === 'org_members'
                            ? t('docs.permissions.orgMembers')
                            : `${t(SUBJECT_KEYS[item.subject_type])} #${item.subject_id}`),
                    permissions: new Set<DocsPermissionKey>(),
                });
            }
            grouped.get(rKey)!.permissions.add(item.permission);
        }
        setPermRows(Array.from(grouped.values()));
    }, [mode, space, t]);

    const loadGuests = useCallback(async () => {
        if (!space || mode !== 'manage') return;
        setGuestsLoading(true);
        const sid = spaceIdentifier(space);
        const res = await docsRequest<{ guests?: SpaceGuestDto[] }>('GET', `/docs/spaces/${sid}/guests`);
        setGuestsLoading(false);
        if (res.ok && res.data) {
            setGuests(Array.isArray(res.data.guests) ? res.data.guests : []);
        }
    }, [mode, space]);

    const loadRetention = useCallback(async () => {
        if (!space || mode !== 'manage') return;
        setRetLoading(true);
        const sid = spaceIdentifier(space);
        const res = await docsRequest<{ policy?: SpaceRetentionPolicyDto } | SpaceRetentionPolicyDto>(
            'GET',
            `/docs/spaces/${sid}/retention`,
        );
        setRetLoading(false);
        if (!res.ok || !res.data) return;
        const p = 'policy' in res.data && res.data.policy ? res.data.policy : (res.data as SpaceRetentionPolicyDto);
        setRetEnabled(Boolean(p?.is_enabled));
        setRetTrashDays(p?.trash_retention_days ? String(p.trash_retention_days) : '');
        setRetDraftDays(p?.draft_retention_days ? String(p.draft_retention_days) : '');
        setRetArchiveDays(p?.archive_stale_days ? String(p.archive_stale_days) : '');
    }, [mode, space]);

    useEffect(() => {
        if (!open || mode !== 'manage') return;
        if (tab === 'permissions') void loadPermissions();
        if (tab === 'guests') void loadGuests();
        if (tab === 'retention') void loadRetention();
    }, [open, mode, tab, loadPermissions, loadGuests, loadRetention]);

    useEffect(() => {
        if (!userPickerOpen) return;
        const controller = new AbortController();
        const timer = setTimeout(async () => {
            try {
                const res = await fetch(`/mentions/search?q=${encodeURIComponent(userQuery)}`, {
                    headers: { Accept: 'application/json' },
                    signal: controller.signal,
                });
                if (res.ok) setUserResults(((await res.json()) as MentionSearchResponse).users);
            } catch {
                // aborted
            }
        }, 150);
        return () => {
            clearTimeout(timer);
            controller.abort();
        };
    }, [userPickerOpen, userQuery]);

    const handleNameChange = (nextName: string) => {
        setName(nextName);
        if (mode === 'create' && !keyEdited) {
            setKey(normalizeSpaceKeyInput(nextName));
        }
    };

    const handleCreateOrSaveGeneral = async (e: React.FormEvent) => {
        e.preventDefault();
        if (savingGeneral) return;
        if (mode === 'create') {
            const cleanName = name.trim();
            const cleanKey = normalizeSpaceKeyInput(key);
            if (!cleanName || !cleanKey) return;
            setSavingGeneral(true);
            const res = await docsRequest<{ space?: PageSpaceDto } & PageSpaceDto>('POST', '/docs/spaces', {
                name: cleanName,
                key: cleanKey,
                kind,
                description: description.trim() || null,
                icon_emoji: iconEmoji,
                create_home_page: createInitialHome,
            });
            setSavingGeneral(false);
            if (res.ok && res.data) {
                const created = res.data.space ?? res.data;
                toast.success(t('docs.spaces.createdToast'));
                onOpenChange(false);
                if (onSpaceSaved) onSpaceSaved(created);
                router.visit(created.url ?? docsSpaceUrl(created));
            } else {
                toast.error(res.message ?? t('docs.errors.generic'));
            }
            return;
        }

        if (!space) return;
        setSavingGeneral(true);
        if (!(await approvalFlow.save())) {
            setSavingGeneral(false);
            toast.error(t('approvalFlow.notSaved'));
            return;
        }
        const sid = spaceIdentifier(space);
        const cleanLinks = sidebarLinks
            .filter((l) => l.label.trim() && l.url.trim())
            .map((l) => ({
                id: l.id,
                label: l.label.trim(),
                url: l.url.trim(),
            }));
        const res = await docsRequest<{ space?: PageSpaceDto } & PageSpaceDto>('PATCH', `/docs/spaces/${sid}`, {
            name: name.trim(),
            description: description.trim() || null,
            icon_emoji: iconEmoji,
            home_page_id: homePageId === NO_HOME_PAGE ? null : Number(homePageId),
            sidebar_links: cleanLinks,
            settings: {
                approval_edit_behavior: approvalEditBehavior,
                default_open_mode: defaultOpenMode,
                default_verify_days: Number(defaultVerifyDays) || 90,
                allow_public_links: allowPublicLinks,
                allow_guest_access: allowGuestAccess,
                require_change_requests: requireChangeRequests,
                require_approval_to_publish: requireApproval,
            },
        });
        setSavingGeneral(false);
        if (res.ok && res.data) {
            const updated = res.data.space ?? res.data;
            toast.success(t('docs.spaces.updatedToast'));
            if (onSpaceSaved) onSpaceSaved(updated);
            onOpenChange(false);
            router.reload({ only: ['docs'] });
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const changeRequireApproval = async (required: boolean) => {
        setRequireApproval(required);
        setLinkImpact(null);
        if (!required || !space) return;
        const res = await docsRequest<LinkImpact>('GET', `/docs/spaces/${spaceIdentifier(space)}/publishing-impact`);
        if (res.ok && res.data) setLinkImpact(res.data);
        else toast.error(res.message ?? t('docs.errors.generic'));
    };

    const handleDeleteSpace = async () => {
        if (!space || deleting) return;
        setDeleting(true);
        const sid = spaceIdentifier(space);
        const res = await docsRequest('DELETE', `/docs/spaces/${sid}`);
        setDeleting(false);
        setDeleteConfirmOpen(false);
        if (res.ok) {
            toast.success(t('docs.spaces.deletedToast'));
            onOpenChange(false);
            router.visit('/docs');
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const toggleMatrixPerm = (rowKey: string, perm: DocsPermissionKey) => {
        setPermRows((prev) =>
            prev.map((row) => {
                if (row.rowKey !== rowKey) return row;
                const next = new Set(row.permissions);
                if (next.has(perm)) next.delete(perm);
                else next.add(perm);
                return { ...row, permissions: next };
            }),
        );
    };

    const addSubjectRow = (subject_type: SpacePermissionSubjectType, subject_id: number, label: string) => {
        const rowKey = `${subject_type}:${subject_id}`;
        setPermRows((prev) => {
            if (prev.some((r) => r.rowKey === rowKey)) return prev;
            return [
                ...prev,
                {
                    rowKey,
                    subject_type,
                    subject_id,
                    label,
                    permissions: new Set<DocsPermissionKey>(['view_space']),
                },
            ];
        });
    };

    const handleSavePermissions = async () => {
        if (!space || permSaving) return;
        setPermSaving(true);
        const grants: {
            subject_type: SpacePermissionSubjectType;
            subject_id: number;
            permission: DocsPermissionKey;
        }[] = [];
        for (const row of permRows) {
            for (const perm of row.permissions) {
                grants.push({
                    subject_type: row.subject_type,
                    subject_id: row.subject_id,
                    permission: perm,
                });
            }
        }
        const sid = spaceIdentifier(space);
        const res = await docsRequest('PUT', `/docs/spaces/${sid}/permissions`, { grants });
        setPermSaving(false);
        if (res.ok) {
            toast.success(t('docs.permissions.savedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleInviteGuest = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!space || invitingGuest || !guestEmail.trim()) return;
        setInvitingGuest(true);
        const sid = spaceIdentifier(space);
        const res = await docsRequest<{ guest?: SpaceGuestDto; guests?: SpaceGuestDto[] }>(
            'POST',
            `/docs/spaces/${sid}/guests`,
            {
                email: guestEmail.trim(),
                name: guestName.trim() || undefined,
                page_id: guestScope === WHOLE_SPACE_GUEST ? null : Number(guestScope),
                role: guestRole,
                expires_at: guestExpiresAt ? new Date(guestExpiresAt).toISOString() : null,
            },
        );
        setInvitingGuest(false);
        if (res.ok) {
            toast.success(t('docs.guests.invitedToast'));
            setGuestEmail('');
            setGuestName('');
            setGuestExpiresAt('');
            if (res.data?.guests) setGuests(res.data.guests);
            else void loadGuests();
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleRevokeGuest = async (guestId: number) => {
        if (!space) return;
        const sid = spaceIdentifier(space);
        const res = await docsRequest('DELETE', `/docs/spaces/${sid}/guests/${guestId}`);
        if (res.ok) {
            toast.success(t('docs.guests.revokedToast'));
            setGuests((prev) => prev.filter((g) => g.id !== guestId));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleSaveRetention = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!space || retSaving) return;
        setRetSaving(true);
        const sid = spaceIdentifier(space);
        const parseDays = (val: string) => {
            const n = Number(val);
            return val.trim() && Number.isFinite(n) && n > 0 ? Math.floor(n) : null;
        };
        const res = await docsRequest('PUT', `/docs/spaces/${sid}/retention`, {
            is_enabled: retEnabled,
            trash_retention_days: parseDays(retTrashDays),
            draft_retention_days: parseDays(retDraftDays),
            archive_stale_days: parseDays(retArchiveDays),
        });
        setRetSaving(false);
        if (res.ok) {
            toast.success(t('docs.retention.savedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const permissionColumnLabels: Record<DocsPermissionKey, string> = useMemo(
        () => ({
            view_space: t('docs.permissions.viewSpace'),
            create_edit_pages: t('docs.permissions.createEditPages'),
            delete_pages: t('docs.permissions.deletePages'),
            export_pages: t('docs.permissions.exportPages'),
            comment_pages: t('docs.permissions.commentPages'),
            restrict_pages: t('docs.permissions.restrictPages'),
            admin_space: t('docs.permissions.adminSpace'),
        }),
        [t],
    );

    const eligiblePages = useMemo(() => tree.filter((p) => !p.archived_at && p.content_type !== 'blog_post'), [tree]);

    const canDeleteSpace = mode === 'manage' && space && !space.is_default && space.kind !== 'project';

    return (
        <>
            <Dialog open={open} onOpenChange={onOpenChange}>
                <DialogContent
                    className={mode === 'create' ? undefined : 'max-w-4xl'}
                    data-testid="space-settings-modal"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {mode === 'create'
                                    ? t('docs.spaces.createTitle')
                                    : t('docs.spaces.settingsTitle', { name: space?.name ?? space?.key ?? '' })}
                            </DialogTitle>
                            <DialogDescription>
                                {mode === 'create' ? t('docs.spaces.createDesc') : t('docs.spaces.settingsDesc')}
                            </DialogDescription>
                        </DialogHeader>
                    }
                >
                    {mode === 'create' ? (
                        <form onSubmit={(e) => void handleCreateOrSaveGeneral(e)} className="space-y-4">
                            <div className="flex items-start gap-3">
                                <SpaceIconPicker value={iconEmoji} onChange={setIconEmoji} />
                                <SettingsField
                                    id="space-create-name"
                                    label={t('docs.spaces.nameLabel')}
                                    className="flex-1"
                                >
                                    <Input
                                        id="space-create-name"
                                        value={name}
                                        maxLength={160}
                                        required
                                        placeholder={t('docs.spaces.namePlaceholder')}
                                        onChange={(e) => handleNameChange(e.target.value)}
                                        data-testid="space-create-name"
                                    />
                                </SettingsField>
                            </div>

                            <div className="grid gap-4 sm:grid-cols-2">
                                <SettingsField
                                    id="space-create-key"
                                    label={t('docs.spaces.keyLabel')}
                                    hint={t('docs.spaces.keyHint')}
                                >
                                    <Input
                                        id="space-create-key"
                                        value={key}
                                        maxLength={32}
                                        required
                                        placeholder="ENG"
                                        className="font-mono uppercase"
                                        onChange={(e) => {
                                            setKeyEdited(true);
                                            setKey(normalizeSpaceKeyInput(e.target.value));
                                        }}
                                        data-testid="space-create-key"
                                    />
                                </SettingsField>
                                <SettingsField id="space-create-kind" label={t('docs.spaces.kindLabel')}>
                                    <Select value={kind} onValueChange={(v) => setKind(v as PageSpaceKind)}>
                                        <SelectTrigger id="space-create-kind" data-testid="space-create-kind">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="workspace">{t('docs.spaces.kindWorkspace')}</SelectItem>
                                            <SelectItem value="team">{t('docs.spaces.kindTeam')}</SelectItem>
                                            <SelectItem value="personal">{t('docs.spaces.kindPersonal')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </SettingsField>
                            </div>

                            <SettingsField id="space-create-desc" label={t('docs.spaces.descriptionLabel')}>
                                <Textarea
                                    id="space-create-desc"
                                    value={description}
                                    maxLength={1000}
                                    rows={2}
                                    placeholder={t('docs.spaces.descriptionPlaceholder')}
                                    onChange={(e) => setDescription(e.target.value)}
                                />
                            </SettingsField>

                            <SettingsToggle
                                id="space-create-home"
                                label={t('docs.spaces.createInitialHome')}
                                checked={createInitialHome}
                                onCheckedChange={setCreateInitialHome}
                                className="px-0"
                            />

                            <DialogActions>
                                <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                                    {t('common.cancel')}
                                </Button>
                                <Button
                                    type="submit"
                                    disabled={savingGeneral || !name.trim() || !key.trim()}
                                    data-testid="space-create-submit"
                                >
                                    {t('docs.spaces.createSpace')}
                                </Button>
                            </DialogActions>
                        </form>
                    ) : (
                        <Tabs value={tab} onValueChange={(v) => setTab(v as typeof tab)} className="w-full">
                            <TabsList className="w-full justify-start overflow-x-auto">
                                <TabsTrigger
                                    value="general"
                                    data-testid="space-tab-general"
                                    className="whitespace-nowrap max-sm:min-h-10"
                                >
                                    {t('docs.spaces.tabGeneral')}
                                </TabsTrigger>
                                <TabsTrigger
                                    value="permissions"
                                    data-testid="space-tab-permissions"
                                    className="whitespace-nowrap max-sm:min-h-10"
                                >
                                    {t('docs.spaces.tabPermissions')}
                                </TabsTrigger>
                                <TabsTrigger
                                    value="guests"
                                    data-testid="space-tab-guests"
                                    className="whitespace-nowrap max-sm:min-h-10"
                                >
                                    {t('docs.spaces.tabGuests')}
                                </TabsTrigger>
                                <TabsTrigger
                                    value="retention"
                                    data-testid="space-tab-retention"
                                    className="whitespace-nowrap max-sm:min-h-10"
                                >
                                    {t('docs.spaces.tabRetention')}
                                </TabsTrigger>
                                <TabsTrigger
                                    value="git-sync"
                                    data-testid="space-tab-git-sync"
                                    className="whitespace-nowrap max-sm:min-h-10"
                                >
                                    {t('docs.spaces.tabGitSync')}
                                </TabsTrigger>
                            </TabsList>

                            <TabsContent value="general">
                                <form onSubmit={(e) => void handleCreateOrSaveGeneral(e)} className="space-y-5">
                                    <div className="space-y-4">
                                        <div className="flex items-start gap-3">
                                            <SpaceIconPicker value={iconEmoji} onChange={setIconEmoji} />
                                            <div className="grid min-w-0 flex-1 gap-4 sm:grid-cols-[minmax(0,1fr)_10rem]">
                                                <SettingsField id="space-edit-name" label={t('docs.spaces.nameLabel')}>
                                                    <Input
                                                        id="space-edit-name"
                                                        value={name}
                                                        maxLength={160}
                                                        required
                                                        onChange={(e) => setName(e.target.value)}
                                                    />
                                                </SettingsField>
                                                <SettingsField id="space-edit-key" label={t('docs.spaces.keyLabel')}>
                                                    <Input
                                                        id="space-edit-key"
                                                        value={key}
                                                        disabled
                                                        className="font-mono uppercase"
                                                    />
                                                </SettingsField>
                                            </div>
                                        </div>
                                        <SettingsField id="space-edit-desc" label={t('docs.spaces.descriptionLabel')}>
                                            <Textarea
                                                id="space-edit-desc"
                                                value={description}
                                                maxLength={1000}
                                                rows={2}
                                                onChange={(e) => setDescription(e.target.value)}
                                            />
                                        </SettingsField>
                                    </div>

                                    <DialogSection title={t('docs.spaces.pageDefaultsHeading')}>
                                        <div className="grid gap-4 sm:grid-cols-2">
                                            <SettingsField id="space-home-page" label={t('docs.spaces.homePageLabel')}>
                                                <Select value={homePageId} onValueChange={setHomePageId}>
                                                    <SelectTrigger
                                                        id="space-home-page"
                                                        data-testid="space-home-page-select"
                                                    >
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value={NO_HOME_PAGE}>
                                                            {t('docs.spaces.noHomePage')}
                                                        </SelectItem>
                                                        {eligiblePages.map((p) => (
                                                            <SelectItem key={p.id} value={String(p.id)}>
                                                                <span className="flex items-center gap-2">
                                                                    <PageTypeIcon
                                                                        iconEmoji={p.icon_emoji}
                                                                        contentType={p.content_type}
                                                                    />
                                                                    {isUntitled(p.title) ? t('docs.untitled') : p.title}
                                                                </span>
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            </SettingsField>
                                            <SettingsField
                                                id="space-verify-days"
                                                label={t('docs.spaces.defaultVerifyDays')}
                                            >
                                                <Select value={defaultVerifyDays} onValueChange={setDefaultVerifyDays}>
                                                    <SelectTrigger id="space-verify-days">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value="30">
                                                            {t('docs.verification.days30')}
                                                        </SelectItem>
                                                        <SelectItem value="90">
                                                            {t('docs.verification.days90')}
                                                        </SelectItem>
                                                        <SelectItem value="180">
                                                            {t('docs.verification.days180')}
                                                        </SelectItem>
                                                    </SelectContent>
                                                </Select>
                                            </SettingsField>
                                            <SettingsField
                                                id="space-open-mode"
                                                label={t('docs.spaces.defaultOpenMode')}
                                            >
                                                <Select
                                                    value={defaultOpenMode}
                                                    onValueChange={(v) => setDefaultOpenMode(v as 'view' | 'edit')}
                                                >
                                                    <SelectTrigger
                                                        id="space-open-mode"
                                                        data-testid="space-default-open-mode"
                                                    >
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value="view">
                                                            {t('docs.spaces.defaultOpenModeView')}
                                                        </SelectItem>
                                                        <SelectItem value="edit">
                                                            {t('docs.spaces.defaultOpenModeEdit')}
                                                        </SelectItem>
                                                    </SelectContent>
                                                </Select>
                                            </SettingsField>
                                        </div>
                                    </DialogSection>

                                    <DialogSection title={t('projects.settingsHeaders.approvalsTitle')}>
                                        <FlowPicker form={approvalFlow} subject="space" />
                                        <SettingsField
                                            id="space-approval-edit"
                                            label={t('docs.spaces.approvalEditBehavior')}
                                        >
                                            <Select
                                                value={approvalEditBehavior}
                                                onValueChange={(v) =>
                                                    setApprovalEditBehavior(v as 'mark_edited' | 'reset_status')
                                                }
                                            >
                                                <SelectTrigger id="space-approval-edit">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="mark_edited">
                                                        {t('docs.spaces.approvalEditMark')}
                                                    </SelectItem>
                                                    <SelectItem value="reset_status">
                                                        {t('docs.spaces.approvalEditReset')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </SettingsField>
                                    </DialogSection>

                                    <DialogSection title={t('docs.spaces.sharingHeading')}>
                                        <div className="[&>div:first-child]:border-t-0 [&>div:first-child]:pt-0">
                                            <SettingsToggle
                                                id="space-allow-public-links"
                                                label={t('docs.spaces.allowPublicLinks')}
                                                checked={allowPublicLinks}
                                                onCheckedChange={setAllowPublicLinks}
                                                className="px-0"
                                            />
                                            <SettingsToggle
                                                id="space-allow-guests"
                                                label={t('docs.spaces.allowGuestAccess')}
                                                checked={allowGuestAccess}
                                                onCheckedChange={setAllowGuestAccess}
                                                className="px-0"
                                            />
                                            <SettingsToggle
                                                id="space-change-requests"
                                                label={t('docs.spaces.requireChangeRequests')}
                                                checked={requireChangeRequests}
                                                onCheckedChange={setRequireChangeRequests}
                                                data-testid="space-require-change-requests"
                                                className="px-0"
                                            />
                                            <SettingsToggle
                                                id="space-require-approval"
                                                label={t('docs.spaces.requireApprovalToPublish')}
                                                description={t('docs.spaces.requireApprovalToPublishHint')}
                                                checked={requireApproval}
                                                onCheckedChange={(checked) => void changeRequireApproval(checked)}
                                                data-testid="space-require-approval-to-publish"
                                                className="px-0"
                                            >
                                                {requireApproval &&
                                                    linkImpact &&
                                                    linkWarnings(linkImpact, t).length > 0 && (
                                                        <SettingsNote
                                                            tone="warning"
                                                            role="status"
                                                            data-testid="space-unapproved-public-links"
                                                        >
                                                            {linkWarnings(linkImpact, t).map((warning) => (
                                                                <p key={warning}>{warning}</p>
                                                            ))}
                                                        </SettingsNote>
                                                    )}
                                            </SettingsToggle>
                                        </div>
                                    </DialogSection>

                                    <DialogSection
                                        title={t('docs.spaces.sidebarLinksLabel')}
                                        action={
                                            <Button
                                                type="button"
                                                variant="outline"
                                                size="sm"
                                                onClick={() =>
                                                    setSidebarLinks((prev) => [
                                                        ...prev,
                                                        { id: `link-${Date.now()}`, label: '', url: '' },
                                                    ])
                                                }
                                            >
                                                <Plus className="size-3.5" />
                                                {t('docs.spaces.addSidebarLink')}
                                            </Button>
                                        }
                                    >
                                        {sidebarLinks.length > 0 && (
                                            <ul className="space-y-3">
                                                {sidebarLinks.map((link) => (
                                                    <li key={link.id} className="flex items-center gap-2">
                                                        <div className="grid min-w-0 flex-1 gap-2 sm:grid-cols-[12rem_minmax(0,1fr)]">
                                                            <Input
                                                                value={link.label}
                                                                placeholder={t('docs.spaces.linkLabelPlaceholder')}
                                                                aria-label={t('docs.spaces.linkLabelPlaceholder')}
                                                                onChange={(e) =>
                                                                    setSidebarLinks((prev) =>
                                                                        prev.map((item) =>
                                                                            item.id === link.id
                                                                                ? { ...item, label: e.target.value }
                                                                                : item,
                                                                        ),
                                                                    )
                                                                }
                                                            />
                                                            <Input
                                                                value={link.url}
                                                                placeholder={t('docs.spaces.linkUrlPlaceholder')}
                                                                aria-label={t('docs.spaces.linkUrlPlaceholder')}
                                                                onChange={(e) =>
                                                                    setSidebarLinks((prev) =>
                                                                        prev.map((item) =>
                                                                            item.id === link.id
                                                                                ? { ...item, url: e.target.value }
                                                                                : item,
                                                                        ),
                                                                    )
                                                                }
                                                            />
                                                        </div>
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon"
                                                            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:size-10"
                                                            onClick={() =>
                                                                setSidebarLinks((prev) =>
                                                                    prev.filter((item) => item.id !== link.id),
                                                                )
                                                            }
                                                            aria-label={t('common.remove')}
                                                        >
                                                            <Trash2 className="size-4" />
                                                        </Button>
                                                    </li>
                                                ))}
                                            </ul>
                                        )}
                                    </DialogSection>

                                    <DialogActions>
                                        {canDeleteSpace && (
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                className="text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] sm:mr-auto"
                                                onClick={() => setDeleteConfirmOpen(true)}
                                                data-testid="space-delete-trigger"
                                            >
                                                <Trash2 className="size-4" />
                                                {t('docs.spaces.deleteSpace')}
                                            </Button>
                                        )}
                                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                                            {t('common.cancel')}
                                        </Button>
                                        <Button
                                            type="submit"
                                            disabled={savingGeneral || !name.trim()}
                                            data-testid="space-save-settings"
                                        >
                                            {t('docs.spaces.saveSettings')}
                                        </Button>
                                    </DialogActions>
                                </form>
                            </TabsContent>

                            <TabsContent value="permissions" className="space-y-4">
                                <div className="flex flex-wrap items-center justify-between gap-3">
                                    <p className="min-w-0 flex-1 basis-60 text-xs text-[var(--text-muted)]">
                                        {t('docs.permissions.matrixDesc')}
                                    </p>
                                    <div className="flex flex-wrap items-center gap-2">
                                        {groups.length > 0 && (
                                            <Popover open={groupPickerOpen} onOpenChange={setGroupPickerOpen}>
                                                <PopoverTrigger asChild>
                                                    <Button type="button" variant="outline" size="sm">
                                                        <Users className="size-3.5" />
                                                        {t('docs.permissions.addGroup')}
                                                    </Button>
                                                </PopoverTrigger>
                                                <PopoverContent align="end" className="w-60 p-0">
                                                    <Command>
                                                        <CommandInput placeholder={t('docs.permissions.pickGroup')} />
                                                        <CommandList>
                                                            <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                                                            <CommandGroup>
                                                                {groups.map((g) => (
                                                                    <CommandItem
                                                                        key={g.id}
                                                                        value={g.name}
                                                                        onSelect={() => {
                                                                            addSubjectRow('group', g.id, g.name);
                                                                            setGroupPickerOpen(false);
                                                                        }}
                                                                    >
                                                                        {g.name}
                                                                    </CommandItem>
                                                                ))}
                                                            </CommandGroup>
                                                        </CommandList>
                                                    </Command>
                                                </PopoverContent>
                                            </Popover>
                                        )}
                                        <Popover open={userPickerOpen} onOpenChange={setUserPickerOpen}>
                                            <PopoverTrigger asChild>
                                                <Button type="button" variant="outline" size="sm">
                                                    <UserPlus className="size-3.5" />
                                                    {t('docs.permissions.addUser')}
                                                </Button>
                                            </PopoverTrigger>
                                            <PopoverContent align="end" className="w-64 p-0">
                                                <Command shouldFilter={false}>
                                                    <CommandInput
                                                        value={userQuery}
                                                        onValueChange={setUserQuery}
                                                        placeholder={t('docs.permissions.pickUser')}
                                                    />
                                                    <CommandList>
                                                        <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                                                        <CommandGroup>
                                                            {userResults.map((u) => (
                                                                <CommandItem
                                                                    key={u.id}
                                                                    value={`${u.name} ${u.email}`}
                                                                    onSelect={() => {
                                                                        addSubjectRow('user', u.id, u.name);
                                                                        setUserPickerOpen(false);
                                                                    }}
                                                                >
                                                                    <span className="truncate">{u.name}</span>
                                                                </CommandItem>
                                                            ))}
                                                        </CommandGroup>
                                                    </CommandList>
                                                </Command>
                                            </PopoverContent>
                                        </Popover>
                                    </div>
                                </div>

                                {permLoading ? (
                                    <p className="border-t border-[var(--border-subtle)] py-8 text-center text-sm text-[var(--text-muted)]">
                                        {t('common.loading')}
                                    </p>
                                ) : (
                                    <SettingsTable className="[&_td:first-child]:pl-3 [&_td:last-child]:pr-3 [&_th:first-child]:pl-3 [&_th:last-child]:pr-3">
                                        <table>
                                            <thead>
                                                <tr>
                                                    <th>{t('docs.permissions.subjectCol')}</th>
                                                    {ALL_PERMISSIONS.map((perm) => (
                                                        <th key={perm} className="text-center">
                                                            {permissionColumnLabels[perm]}
                                                        </th>
                                                    ))}
                                                </tr>
                                            </thead>
                                            <tbody>
                                                {permRows.map((row) => {
                                                    const SubjectIcon = SUBJECT_ICONS[row.subject_type] ?? UserCheck;
                                                    return (
                                                        <tr key={row.rowKey}>
                                                            <td className="min-w-44 font-medium text-[var(--text-primary)]">
                                                                <div className="flex items-center gap-2">
                                                                    <SubjectIcon className="size-4 shrink-0 text-[var(--text-muted)]" />
                                                                    {row.label}
                                                                </div>
                                                            </td>
                                                            {ALL_PERMISSIONS.map((perm) => (
                                                                <td key={perm} className="text-center">
                                                                    <label className="-m-2 inline-flex cursor-pointer p-3">
                                                                        <Checkbox
                                                                            checked={row.permissions.has(perm)}
                                                                            onCheckedChange={() =>
                                                                                toggleMatrixPerm(row.rowKey, perm)
                                                                            }
                                                                            aria-label={`${row.label} — ${permissionColumnLabels[perm]}`}
                                                                        />
                                                                    </label>
                                                                </td>
                                                            ))}
                                                        </tr>
                                                    );
                                                })}
                                            </tbody>
                                        </table>
                                    </SettingsTable>
                                )}

                                <DialogActions>
                                    <Button
                                        type="button"
                                        disabled={permSaving || permLoading}
                                        onClick={() => void handleSavePermissions()}
                                        data-testid="space-save-permissions"
                                    >
                                        {t('common.save')}
                                    </Button>
                                </DialogActions>
                            </TabsContent>

                            <TabsContent value="guests" className="space-y-5">
                                <form onSubmit={(e) => void handleInviteGuest(e)} className="space-y-3">
                                    <div>
                                        <h3 className="text-xs font-semibold text-[var(--text-primary)]">
                                            {t('docs.guests.inviteButton')}
                                        </h3>
                                        <p className="mt-1 text-xs text-[var(--text-muted)]">
                                            {t('docs.guests.description')}
                                        </p>
                                    </div>
                                    <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-6">
                                        <SettingsField
                                            id="guest-email"
                                            label={t('docs.guests.inviteEmail')}
                                            className="lg:col-span-3"
                                        >
                                            <Input
                                                id="guest-email"
                                                type="email"
                                                required
                                                value={guestEmail}
                                                placeholder={t('docs.guests.inviteEmailPlaceholder')}
                                                onChange={(e) => setGuestEmail(e.target.value)}
                                                data-testid="guest-invite-email"
                                            />
                                        </SettingsField>
                                        <SettingsField
                                            id="guest-name"
                                            label={t('docs.guests.inviteName')}
                                            className="lg:col-span-3"
                                        >
                                            <Input
                                                id="guest-name"
                                                value={guestName}
                                                placeholder={t('docs.guests.inviteNamePlaceholder')}
                                                onChange={(e) => setGuestName(e.target.value)}
                                            />
                                        </SettingsField>
                                        <SettingsField
                                            id="guest-scope"
                                            label={t('docs.guests.scopeLabel')}
                                            className="sm:max-lg:col-span-2 lg:col-span-2"
                                        >
                                            <Select value={guestScope} onValueChange={setGuestScope}>
                                                <SelectTrigger id="guest-scope" data-testid="guest-scope-select">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value={WHOLE_SPACE_GUEST}>
                                                        {t('docs.guests.scopeWholeSpace')}
                                                    </SelectItem>
                                                    {eligiblePages.map((p) => (
                                                        <SelectItem key={p.id} value={String(p.id)}>
                                                            <span className="flex items-center gap-2">
                                                                <PageTypeIcon
                                                                    iconEmoji={p.icon_emoji}
                                                                    contentType={p.content_type}
                                                                />
                                                                {isUntitled(p.title) ? t('docs.untitled') : p.title}
                                                            </span>
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </SettingsField>
                                        <SettingsField
                                            id="guest-role"
                                            label={t('docs.guests.roleLabel')}
                                            className="lg:col-span-2"
                                        >
                                            <Select
                                                value={guestRole}
                                                onValueChange={(v) => setGuestRole(v as SpaceGuestRole)}
                                            >
                                                <SelectTrigger id="guest-role" data-testid="guest-role-select">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="viewer">
                                                        {t('docs.guests.roleViewer')}
                                                    </SelectItem>
                                                    <SelectItem value="commenter">
                                                        {t('docs.guests.roleCommenter')}
                                                    </SelectItem>
                                                    <SelectItem value="editor">
                                                        {t('docs.guests.roleEditor')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </SettingsField>
                                        <SettingsField
                                            id="guest-expires"
                                            label={t('docs.guests.expiresLabel')}
                                            className="lg:col-span-2"
                                        >
                                            <Input
                                                id="guest-expires"
                                                type="date"
                                                value={guestExpiresAt}
                                                onChange={(e) => setGuestExpiresAt(e.target.value)}
                                            />
                                        </SettingsField>
                                    </div>
                                    <div className="flex justify-end">
                                        <Button
                                            type="submit"
                                            size="sm"
                                            disabled={invitingGuest || !guestEmail.trim()}
                                            data-testid="guest-invite-submit"
                                        >
                                            <UserPlus className="size-3.5" />
                                            {t('docs.guests.inviteButton')}
                                        </Button>
                                    </div>
                                </form>

                                <DialogSection title={t('docs.guests.title')}>
                                    {guestsLoading ? (
                                        <p className="text-sm text-[var(--text-muted)]">{t('common.loading')}</p>
                                    ) : guests.length === 0 ? (
                                        <p className="text-sm text-[var(--text-muted)]">{t('docs.guests.empty')}</p>
                                    ) : (
                                        <SettingsRows>
                                            {guests.map((g) => (
                                                <SettingsRow
                                                    key={g.id}
                                                    className={DIALOG_ROW}
                                                    title={g.user.name}
                                                    meta={
                                                        <span className="text-xs font-normal text-[var(--text-muted)] wrap-anywhere">
                                                            {g.user.email}
                                                        </span>
                                                    }
                                                    description={[
                                                        g.role === 'editor'
                                                            ? t('docs.guests.roleEditor')
                                                            : g.role === 'commenter'
                                                              ? t('docs.guests.roleCommenter')
                                                              : t('docs.guests.roleViewer'),
                                                        g.page_id
                                                            ? (g.page_title ?? `#${g.page_id}`)
                                                            : t('docs.guests.scopeWholeSpace'),
                                                        g.expires_at
                                                            ? t('docs.guests.expiresAt', {
                                                                  date: new Date(g.expires_at).toLocaleDateString(
                                                                      locale === 'vi' ? 'vi-VN' : 'en-US',
                                                                  ),
                                                              })
                                                            : t('docs.guests.noExpiry'),
                                                    ].join(' · ')}
                                                    actions={
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="ghost"
                                                            className="hover:text-[var(--danger-fg)]"
                                                            aria-label={`${t('docs.guests.revoke')}: ${g.user.name}`}
                                                            onClick={() => setGuestToRevoke(g)}
                                                            data-testid={`guest-revoke-${g.id}`}
                                                        >
                                                            {t('docs.guests.revoke')}
                                                        </Button>
                                                    }
                                                />
                                            ))}
                                        </SettingsRows>
                                    )}
                                </DialogSection>
                            </TabsContent>

                            <TabsContent value="retention">
                                {retLoading ? (
                                    <p className="py-8 text-center text-sm text-[var(--text-muted)]">
                                        {t('common.loading')}
                                    </p>
                                ) : (
                                    <form onSubmit={(e) => void handleSaveRetention(e)} className="space-y-4">
                                        <SettingsToggle
                                            id="ret-enabled"
                                            label={t('docs.retention.enableLabel')}
                                            description={t('docs.retention.description')}
                                            checked={retEnabled}
                                            onCheckedChange={setRetEnabled}
                                            className="border-t-0 px-0 pt-0"
                                        />
                                        <div className="grid gap-4 border-t border-[var(--border-subtle)] pt-4 sm:grid-cols-3">
                                            <SettingsField
                                                id="ret-trash"
                                                label={t('docs.retention.trashDaysLabel')}
                                                className="flex flex-col justify-between"
                                            >
                                                <Input
                                                    id="ret-trash"
                                                    type="number"
                                                    min={1}
                                                    max={3650}
                                                    disabled={!retEnabled}
                                                    value={retTrashDays}
                                                    placeholder={t('docs.retention.daysPlaceholder')}
                                                    onChange={(e) => setRetTrashDays(e.target.value)}
                                                />
                                            </SettingsField>
                                            <SettingsField
                                                id="ret-draft"
                                                label={t('docs.retention.draftDaysLabel')}
                                                className="flex flex-col justify-between"
                                            >
                                                <Input
                                                    id="ret-draft"
                                                    type="number"
                                                    min={1}
                                                    max={3650}
                                                    disabled={!retEnabled}
                                                    value={retDraftDays}
                                                    placeholder={t('docs.retention.daysPlaceholder')}
                                                    onChange={(e) => setRetDraftDays(e.target.value)}
                                                />
                                            </SettingsField>
                                            <SettingsField
                                                id="ret-archive"
                                                label={t('docs.retention.archiveDaysLabel')}
                                                className="flex flex-col justify-between"
                                            >
                                                <Input
                                                    id="ret-archive"
                                                    type="number"
                                                    min={1}
                                                    max={3650}
                                                    disabled={!retEnabled}
                                                    value={retArchiveDays}
                                                    placeholder={t('docs.retention.daysPlaceholder')}
                                                    onChange={(e) => setRetArchiveDays(e.target.value)}
                                                />
                                            </SettingsField>
                                        </div>
                                        <DialogActions>
                                            <Button type="submit" disabled={retSaving} data-testid="retention-save-btn">
                                                {t('docs.retention.savePolicy')}
                                            </Button>
                                        </DialogActions>
                                    </form>
                                )}
                            </TabsContent>

                            <TabsContent value="git-sync">
                                {space?.id && space?.key ? (
                                    <GitSyncSettingsTab
                                        space={{
                                            id: space.id,
                                            key: space.key,
                                            name: space.name ?? space.key,
                                        }}
                                        canManage={true}
                                    />
                                ) : (
                                    <p className="py-8 text-center text-sm text-[var(--text-muted)]">
                                        {t('docs.retention.selectSpaceHint')}
                                    </p>
                                )}
                            </TabsContent>
                        </Tabs>
                    )}
                </DialogContent>
            </Dialog>

            <AlertDialog open={deleteConfirmOpen} onOpenChange={setDeleteConfirmOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.spaces.deleteConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('docs.spaces.deleteConfirmDesc', { name: space?.name ?? space?.key ?? '' })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void handleDeleteSpace()}>
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            <ConfirmDialog
                open={guestToRevoke !== null}
                onOpenChange={(next) => !next && setGuestToRevoke(null)}
                title={`${t('docs.guests.revoke')}: ${guestToRevoke?.user.name ?? ''}`}
                description={t('docs.guests.revokeConfirm')}
                confirmLabel={t('docs.guests.revoke')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => {
                    if (guestToRevoke) void handleRevokeGuest(guestToRevoke.id);
                    setGuestToRevoke(null);
                }}
            />
        </>
    );
}
