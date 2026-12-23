import { router } from '@inertiajs/react';
import { FolderKanban, Globe, Layers, Lock, Plus, Shield, Trash2, UserCheck, UserPlus, Users } from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { FlowPicker } from '@/components/approvals/FlowPicker';
import { useApprovalFlow } from '@/components/approvals/useApprovalFlow';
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
import { Checkbox } from '@/components/ui/checkbox';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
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
                            : `${item.subject_type} #${item.subject_id}`),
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
                    className={mode === 'create' ? 'max-w-lg' : 'max-h-[88dvh] max-w-4xl overflow-y-auto'}
                    data-testid="space-settings-modal"
                >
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

                    {mode === 'create' ? (
                        <form onSubmit={(e) => void handleCreateOrSaveGeneral(e)} className="space-y-4">
                            <div className="flex items-start gap-3">
                                <Popover>
                                    <PopoverTrigger asChild>
                                        <Button
                                            type="button"
                                            variant="outline"
                                            className="h-11 w-11 shrink-0 text-xl"
                                            aria-label={t('docs.banner.changeIcon')}
                                        >
                                            {iconEmoji}
                                        </Button>
                                    </PopoverTrigger>
                                    <PopoverContent align="start" className="w-64 p-2">
                                        <div className="grid grid-cols-6 gap-1">
                                            {SPACE_EMOJI_CHOICES.map((em) => (
                                                <button
                                                    key={em}
                                                    type="button"
                                                    onClick={() => setIconEmoji(em)}
                                                    className="flex h-8 w-8 cursor-pointer items-center justify-center rounded text-lg hover:bg-[var(--bg-hover)]"
                                                >
                                                    {em}
                                                </button>
                                            ))}
                                        </div>
                                    </PopoverContent>
                                </Popover>
                                <div className="flex-1 space-y-1">
                                    <Label htmlFor="space-create-name">{t('docs.spaces.nameLabel')}</Label>
                                    <Input
                                        id="space-create-name"
                                        value={name}
                                        maxLength={160}
                                        required
                                        placeholder={t('docs.spaces.namePlaceholder')}
                                        onChange={(e) => handleNameChange(e.target.value)}
                                        data-testid="space-create-name"
                                    />
                                </div>
                            </div>

                            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label htmlFor="space-create-key">{t('docs.spaces.keyLabel')}</Label>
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
                                    <p className="text-[11px] text-[var(--text-muted)]">{t('docs.spaces.keyHint')}</p>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('docs.spaces.kindLabel')}</Label>
                                    <Select value={kind} onValueChange={(v) => setKind(v as PageSpaceKind)}>
                                        <SelectTrigger data-testid="space-create-kind">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="workspace">{t('docs.spaces.kindWorkspace')}</SelectItem>
                                            <SelectItem value="team">{t('docs.spaces.kindTeam')}</SelectItem>
                                            <SelectItem value="personal">{t('docs.spaces.kindPersonal')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            <div className="space-y-1">
                                <Label htmlFor="space-create-desc">{t('docs.spaces.descriptionLabel')}</Label>
                                <Textarea
                                    id="space-create-desc"
                                    value={description}
                                    maxLength={1000}
                                    rows={2}
                                    placeholder={t('docs.spaces.descriptionPlaceholder')}
                                    onChange={(e) => setDescription(e.target.value)}
                                />
                            </div>

                            <div className="flex items-center justify-between rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
                                <span className="text-xs font-medium text-[var(--text-primary)]">
                                    {t('docs.spaces.createInitialHome')}
                                </span>
                                <Switch checked={createInitialHome} onCheckedChange={setCreateInitialHome} />
                            </div>

                            <div className="flex justify-end gap-2">
                                <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                    {t('common.cancel')}
                                </Button>
                                <Button
                                    type="submit"
                                    disabled={savingGeneral || !name.trim() || !key.trim()}
                                    data-testid="space-create-submit"
                                >
                                    {t('docs.spaces.createSpace')}
                                </Button>
                            </div>
                        </form>
                    ) : (
                        <Tabs value={tab} onValueChange={(v) => setTab(v as typeof tab)} className="w-full">
                            <TabsList className="w-full justify-start overflow-x-auto">
                                <TabsTrigger value="general" data-testid="space-tab-general">
                                    {t('docs.spaces.tabGeneral')}
                                </TabsTrigger>
                                <TabsTrigger value="permissions" data-testid="space-tab-permissions">
                                    {t('docs.spaces.tabPermissions')}
                                </TabsTrigger>
                                <TabsTrigger value="guests" data-testid="space-tab-guests">
                                    {t('docs.spaces.tabGuests')}
                                </TabsTrigger>
                                <TabsTrigger value="retention" data-testid="space-tab-retention">
                                    {t('docs.spaces.tabRetention')}
                                </TabsTrigger>
                                <TabsTrigger value="git-sync" data-testid="space-tab-git-sync">
                                    {t('docs.spaces.tabGitSync')}
                                </TabsTrigger>
                            </TabsList>

                            <TabsContent value="general">
                                <form onSubmit={(e) => void handleCreateOrSaveGeneral(e)} className="space-y-4">
                                    <div className="flex items-start gap-3">
                                        <Popover>
                                            <PopoverTrigger asChild>
                                                <Button type="button" variant="outline" className="h-10 w-10 text-lg">
                                                    {iconEmoji}
                                                </Button>
                                            </PopoverTrigger>
                                            <PopoverContent align="start" className="w-64 p-2">
                                                <div className="grid grid-cols-6 gap-1">
                                                    {SPACE_EMOJI_CHOICES.map((em) => (
                                                        <button
                                                            key={em}
                                                            type="button"
                                                            onClick={() => setIconEmoji(em)}
                                                            className="flex h-8 w-8 cursor-pointer items-center justify-center rounded text-lg hover:bg-[var(--bg-hover)]"
                                                        >
                                                            {em}
                                                        </button>
                                                    ))}
                                                </div>
                                            </PopoverContent>
                                        </Popover>
                                        <div className="flex-1 space-y-1">
                                            <Label htmlFor="space-edit-name">{t('docs.spaces.nameLabel')}</Label>
                                            <Input
                                                id="space-edit-name"
                                                value={name}
                                                maxLength={160}
                                                required
                                                onChange={(e) => setName(e.target.value)}
                                            />
                                        </div>
                                        <div className="w-32 space-y-1">
                                            <Label>{t('docs.spaces.keyLabel')}</Label>
                                            <Input value={key} disabled className="font-mono uppercase" />
                                        </div>
                                    </div>

                                    <div className="space-y-1">
                                        <Label htmlFor="space-edit-desc">{t('docs.spaces.descriptionLabel')}</Label>
                                        <Textarea
                                            id="space-edit-desc"
                                            value={description}
                                            maxLength={1000}
                                            rows={2}
                                            onChange={(e) => setDescription(e.target.value)}
                                        />
                                    </div>

                                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                        <div className="space-y-1">
                                            <Label>{t('docs.spaces.homePageLabel')}</Label>
                                            <Select value={homePageId} onValueChange={setHomePageId}>
                                                <SelectTrigger data-testid="space-home-page-select">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value={NO_HOME_PAGE}>
                                                        {t('docs.spaces.noHomePage')}
                                                    </SelectItem>
                                                    {eligiblePages.map((p) => (
                                                        <SelectItem key={p.id} value={String(p.id)}>
                                                            {(p.icon_emoji ?? '📄') +
                                                                ' ' +
                                                                (isUntitled(p.title) ? t('docs.untitled') : p.title)}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>

                                        <div className="space-y-1">
                                            <Label>{t('docs.spaces.defaultVerifyDays')}</Label>
                                            <Select value={defaultVerifyDays} onValueChange={setDefaultVerifyDays}>
                                                <SelectTrigger>
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="30">{t('docs.verification.days30')}</SelectItem>
                                                    <SelectItem value="90">{t('docs.verification.days90')}</SelectItem>
                                                    <SelectItem value="180">
                                                        {t('docs.verification.days180')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    </div>

                                    <div className="space-y-1">
                                        <Label>{t('docs.spaces.defaultOpenMode')}</Label>
                                        <Select
                                            value={defaultOpenMode}
                                            onValueChange={(v) => setDefaultOpenMode(v as 'view' | 'edit')}
                                        >
                                            <SelectTrigger data-testid="space-default-open-mode">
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
                                    </div>

                                    <FlowPicker form={approvalFlow} subject="space" />

                                    <div className="space-y-1">
                                        <Label>{t('docs.spaces.approvalEditBehavior')}</Label>
                                        <Select
                                            value={approvalEditBehavior}
                                            onValueChange={(v) =>
                                                setApprovalEditBehavior(v as 'mark_edited' | 'reset_status')
                                            }
                                        >
                                            <SelectTrigger>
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
                                    </div>

                                    <div className="space-y-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                                        <div className="flex items-center justify-between gap-2">
                                            <span className="text-xs font-medium text-[var(--text-primary)]">
                                                {t('docs.spaces.allowPublicLinks')}
                                            </span>
                                            <Switch checked={allowPublicLinks} onCheckedChange={setAllowPublicLinks} />
                                        </div>
                                        <div className="flex items-center justify-between gap-2">
                                            <span className="text-xs font-medium text-[var(--text-primary)]">
                                                {t('docs.spaces.allowGuestAccess')}
                                            </span>
                                            <Switch checked={allowGuestAccess} onCheckedChange={setAllowGuestAccess} />
                                        </div>
                                        <div className="flex items-center justify-between gap-2">
                                            <span className="text-xs font-medium text-[var(--text-primary)]">
                                                {t('docs.spaces.requireChangeRequests')}
                                            </span>
                                            <Switch
                                                checked={requireChangeRequests}
                                                onCheckedChange={setRequireChangeRequests}
                                                data-testid="space-require-change-requests"
                                            />
                                        </div>
                                        <div className="flex items-center justify-between gap-2">
                                            <div className="min-w-0">
                                                <span
                                                    id="space-require-approval"
                                                    className="text-xs font-medium text-[var(--text-primary)]"
                                                >
                                                    {t('docs.spaces.requireApprovalToPublish')}
                                                </span>
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {t('docs.spaces.requireApprovalToPublishHint')}
                                                </p>
                                            </div>
                                            <Switch
                                                checked={requireApproval}
                                                onCheckedChange={(checked) => void changeRequireApproval(checked)}
                                                aria-labelledby="space-require-approval"
                                                data-testid="space-require-approval-to-publish"
                                            />
                                        </div>
                                        {requireApproval && linkImpact && linkWarnings(linkImpact, t).length > 0 && (
                                            <div
                                                className="rounded-md bg-[var(--warning-bg)] px-2.5 py-1.5 text-xs text-[var(--warning-fg)]"
                                                role="status"
                                                data-testid="space-unapproved-public-links"
                                            >
                                                {linkWarnings(linkImpact, t).map((warning) => (
                                                    <p key={warning}>{warning}</p>
                                                ))}
                                            </div>
                                        )}
                                    </div>

                                    <div className="space-y-2">
                                        <div className="flex items-center justify-between">
                                            <Label>{t('docs.spaces.sidebarLinksLabel')}</Label>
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
                                                <Plus className="h-3.5 w-3.5" />
                                                {t('docs.spaces.addSidebarLink')}
                                            </Button>
                                        </div>
                                        {sidebarLinks.map((link) => (
                                            <div key={link.id} className="flex items-center gap-2">
                                                <Input
                                                    value={link.label}
                                                    placeholder={t('docs.spaces.linkLabelPlaceholder')}
                                                    onChange={(e) =>
                                                        setSidebarLinks((prev) =>
                                                            prev.map((item) =>
                                                                item.id === link.id
                                                                    ? { ...item, label: e.target.value }
                                                                    : item,
                                                            ),
                                                        )
                                                    }
                                                    className="w-44 text-xs"
                                                />
                                                <Input
                                                    value={link.url}
                                                    placeholder={t('docs.spaces.linkUrlPlaceholder')}
                                                    onChange={(e) =>
                                                        setSidebarLinks((prev) =>
                                                            prev.map((item) =>
                                                                item.id === link.id
                                                                    ? { ...item, url: e.target.value }
                                                                    : item,
                                                            ),
                                                        )
                                                    }
                                                    className="flex-1 text-xs"
                                                />
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    size="icon"
                                                    className="h-8 w-8 text-[var(--danger-fg)]"
                                                    onClick={() =>
                                                        setSidebarLinks((prev) =>
                                                            prev.filter((item) => item.id !== link.id),
                                                        )
                                                    }
                                                    aria-label={t('common.remove')}
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            </div>
                                        ))}
                                    </div>

                                    <div className="flex flex-wrap items-center justify-between gap-2 pt-2">
                                        <div>
                                            {canDeleteSpace && (
                                                <Button
                                                    type="button"
                                                    variant="ghost"
                                                    className="text-[var(--danger-fg)] hover:bg-[var(--danger-bg)]"
                                                    onClick={() => setDeleteConfirmOpen(true)}
                                                    data-testid="space-delete-trigger"
                                                >
                                                    <Trash2 className="h-4 w-4" />
                                                    {t('docs.spaces.deleteSpace')}
                                                </Button>
                                            )}
                                        </div>
                                        <div className="flex gap-2">
                                            <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                                {t('common.cancel')}
                                            </Button>
                                            <Button
                                                type="submit"
                                                disabled={savingGeneral || !name.trim()}
                                                data-testid="space-save-settings"
                                            >
                                                {t('docs.spaces.saveSettings')}
                                            </Button>
                                        </div>
                                    </div>
                                </form>
                            </TabsContent>

                            <TabsContent value="permissions" className="space-y-4">
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <div>
                                        <h3 className="flex items-center gap-1.5 text-sm font-semibold text-[var(--text-primary)]">
                                            <Shield className="h-4 w-4 text-[var(--accent-fg)]" />
                                            {t('docs.permissions.matrixTitle')}
                                        </h3>
                                        <p className="text-xs text-[var(--text-secondary)]">
                                            {t('docs.permissions.matrixDesc')}
                                        </p>
                                    </div>
                                    <div className="flex items-center gap-2">
                                        {groups.length > 0 && (
                                            <Popover open={groupPickerOpen} onOpenChange={setGroupPickerOpen}>
                                                <PopoverTrigger asChild>
                                                    <Button type="button" variant="outline" size="sm">
                                                        <Users className="h-3.5 w-3.5" />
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
                                                    <UserPlus className="h-3.5 w-3.5" />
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

                                <div className="overflow-x-auto rounded-lg border border-[var(--border-default)]">
                                    <table className="w-full text-left text-xs">
                                        <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-[11px] font-semibold text-[var(--text-muted)]">
                                            <tr>
                                                <th className="px-3 py-2">{t('docs.permissions.subjectCol')}</th>
                                                {ALL_PERMISSIONS.map((perm) => (
                                                    <th key={perm} className="px-2 py-2 text-center">
                                                        {permissionColumnLabels[perm]}
                                                    </th>
                                                ))}
                                            </tr>
                                        </thead>
                                        <tbody className="divide-y divide-[var(--border-subtle)]">
                                            {permLoading ? (
                                                <tr>
                                                    <td
                                                        colSpan={ALL_PERMISSIONS.length + 1}
                                                        className="px-3 py-4 text-center text-[var(--text-muted)]"
                                                    >
                                                        {t('common.loading')}
                                                    </td>
                                                </tr>
                                            ) : (
                                                permRows.map((row) => (
                                                    <tr key={row.rowKey} className="hover:bg-[var(--bg-hover)]/40">
                                                        <td className="px-3 py-2 font-medium text-[var(--text-primary)]">
                                                            <div className="flex items-center gap-1.5">
                                                                {row.subject_type === 'group' ? (
                                                                    <Users className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                                                ) : row.subject_type === 'org_members' ? (
                                                                    <Globe className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                                ) : row.subject_type === 'project_role' ? (
                                                                    <FolderKanban className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                                ) : (
                                                                    <UserCheck className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                                )}
                                                                <span>{row.label}</span>
                                                            </div>
                                                        </td>
                                                        {ALL_PERMISSIONS.map((perm) => (
                                                            <td key={perm} className="px-2 py-2 text-center">
                                                                <Checkbox
                                                                    checked={row.permissions.has(perm)}
                                                                    onCheckedChange={() =>
                                                                        toggleMatrixPerm(row.rowKey, perm)
                                                                    }
                                                                    aria-label={`${row.label} — ${permissionColumnLabels[perm]}`}
                                                                />
                                                            </td>
                                                        ))}
                                                    </tr>
                                                ))
                                            )}
                                        </tbody>
                                    </table>
                                </div>

                                <div className="flex justify-end">
                                    <Button
                                        type="button"
                                        disabled={permSaving || permLoading}
                                        onClick={() => void handleSavePermissions()}
                                        data-testid="space-save-permissions"
                                    >
                                        {t('common.save')}
                                    </Button>
                                </div>
                            </TabsContent>

                            <TabsContent value="guests" className="space-y-4">
                                <div>
                                    <h3 className="flex items-center gap-1.5 text-sm font-semibold text-[var(--text-primary)]">
                                        <Lock className="h-4 w-4 text-[var(--accent-fg)]" />
                                        {t('docs.guests.title')}
                                    </h3>
                                    <p className="text-xs text-[var(--text-secondary)]">
                                        {t('docs.guests.description')}
                                    </p>
                                </div>

                                <form
                                    onSubmit={(e) => void handleInviteGuest(e)}
                                    className="grid grid-cols-1 gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 sm:grid-cols-2"
                                >
                                    <div className="space-y-1">
                                        <Label htmlFor="guest-email">{t('docs.guests.inviteEmail')}</Label>
                                        <Input
                                            id="guest-email"
                                            type="email"
                                            required
                                            value={guestEmail}
                                            placeholder={t('docs.guests.inviteEmailPlaceholder')}
                                            onChange={(e) => setGuestEmail(e.target.value)}
                                            data-testid="guest-invite-email"
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="guest-name">{t('docs.guests.inviteName')}</Label>
                                        <Input
                                            id="guest-name"
                                            value={guestName}
                                            placeholder={t('docs.guests.inviteNamePlaceholder')}
                                            onChange={(e) => setGuestName(e.target.value)}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label>{t('docs.guests.scopeLabel')}</Label>
                                        <Select value={guestScope} onValueChange={setGuestScope}>
                                            <SelectTrigger data-testid="guest-scope-select">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value={WHOLE_SPACE_GUEST}>
                                                    {t('docs.guests.scopeWholeSpace')}
                                                </SelectItem>
                                                {eligiblePages.map((p) => (
                                                    <SelectItem key={p.id} value={String(p.id)}>
                                                        {(p.icon_emoji ?? '📄') +
                                                            ' ' +
                                                            (isUntitled(p.title) ? t('docs.untitled') : p.title)}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                    <div className="grid grid-cols-2 gap-2">
                                        <div className="space-y-1">
                                            <Label>{t('docs.guests.roleLabel')}</Label>
                                            <Select
                                                value={guestRole}
                                                onValueChange={(v) => setGuestRole(v as SpaceGuestRole)}
                                            >
                                                <SelectTrigger data-testid="guest-role-select">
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
                                        </div>
                                        <div className="space-y-1">
                                            <Label htmlFor="guest-expires">{t('docs.guests.expiresLabel')}</Label>
                                            <Input
                                                id="guest-expires"
                                                type="date"
                                                value={guestExpiresAt}
                                                onChange={(e) => setGuestExpiresAt(e.target.value)}
                                            />
                                        </div>
                                    </div>
                                    <div className="flex justify-end sm:col-span-2">
                                        <Button
                                            type="submit"
                                            size="sm"
                                            disabled={invitingGuest || !guestEmail.trim()}
                                            data-testid="guest-invite-submit"
                                        >
                                            <UserPlus className="h-3.5 w-3.5" />
                                            {t('docs.guests.inviteButton')}
                                        </Button>
                                    </div>
                                </form>

                                {guestsLoading ? (
                                    <p className="text-xs text-[var(--text-muted)]">{t('common.loading')}</p>
                                ) : guests.length === 0 ? (
                                    <p className="text-xs text-[var(--text-muted)]">{t('docs.guests.empty')}</p>
                                ) : (
                                    <ul className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-default)]">
                                        {guests.map((g) => (
                                            <li
                                                key={g.id}
                                                className="flex flex-wrap items-center gap-2 px-3 py-2 text-xs"
                                            >
                                                <div className="min-w-0 flex-1">
                                                    <p className="truncate font-medium text-[var(--text-primary)]">
                                                        {g.user.name}{' '}
                                                        <span className="font-normal text-[var(--text-muted)]">
                                                            ({g.user.email})
                                                        </span>
                                                    </p>
                                                    <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--text-secondary)]">
                                                        <Badge variant="outline" className="text-[10px]">
                                                            {g.role === 'editor'
                                                                ? t('docs.guests.roleEditor')
                                                                : g.role === 'commenter'
                                                                  ? t('docs.guests.roleCommenter')
                                                                  : t('docs.guests.roleViewer')}
                                                        </Badge>
                                                        <span>
                                                            {g.page_id
                                                                ? (g.page_title ?? `#${g.page_id}`)
                                                                : t('docs.guests.scopeWholeSpace')}
                                                        </span>
                                                        <span>·</span>
                                                        <span>
                                                            {g.expires_at
                                                                ? t('docs.guests.expiresAt', {
                                                                      date: new Date(g.expires_at).toLocaleDateString(
                                                                          locale === 'vi' ? 'vi-VN' : 'en-US',
                                                                      ),
                                                                  })
                                                                : t('docs.guests.noExpiry')}
                                                        </span>
                                                    </div>
                                                </div>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-7 text-xs text-[var(--danger-fg)]"
                                                    onClick={() => void handleRevokeGuest(g.id)}
                                                    data-testid={`guest-revoke-${g.id}`}
                                                >
                                                    {t('docs.guests.revoke')}
                                                </Button>
                                            </li>
                                        ))}
                                    </ul>
                                )}
                            </TabsContent>

                            <TabsContent value="retention" className="space-y-4">
                                <div>
                                    <h3 className="flex items-center gap-1.5 text-sm font-semibold text-[var(--text-primary)]">
                                        <Layers className="h-4 w-4 text-[var(--accent-fg)]" />
                                        {t('docs.retention.title')}
                                    </h3>
                                    <p className="text-xs text-[var(--text-secondary)]">
                                        {t('docs.retention.description')}
                                    </p>
                                </div>

                                {retLoading ? (
                                    <p className="text-xs text-[var(--text-muted)]">{t('common.loading')}</p>
                                ) : (
                                    <form onSubmit={(e) => void handleSaveRetention(e)} className="space-y-3">
                                        <div className="flex items-center justify-between rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5">
                                            <span className="text-xs font-medium text-[var(--text-primary)]">
                                                {t('docs.retention.enableLabel')}
                                            </span>
                                            <Switch checked={retEnabled} onCheckedChange={setRetEnabled} />
                                        </div>

                                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                                            <div className="space-y-1">
                                                <Label htmlFor="ret-trash">{t('docs.retention.trashDaysLabel')}</Label>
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
                                            </div>
                                            <div className="space-y-1">
                                                <Label htmlFor="ret-draft">{t('docs.retention.draftDaysLabel')}</Label>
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
                                            </div>
                                            <div className="space-y-1">
                                                <Label htmlFor="ret-archive">
                                                    {t('docs.retention.archiveDaysLabel')}
                                                </Label>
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
                                            </div>
                                        </div>

                                        <div className="flex justify-end">
                                            <Button type="submit" disabled={retSaving} data-testid="retention-save-btn">
                                                {t('docs.retention.savePolicy')}
                                            </Button>
                                        </div>
                                    </form>
                                )}
                            </TabsContent>

                            <TabsContent value="git-sync" className="space-y-4">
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
                                    <p className="text-xs text-[var(--text-muted)]">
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
                        <AlertDialogAction
                            onClick={() => void handleDeleteSpace()}
                            className="bg-[var(--danger-fg)] text-white hover:bg-[var(--danger-fg)]/90"
                        >
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}
