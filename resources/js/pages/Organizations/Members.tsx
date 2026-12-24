import { Head, router, useForm, usePage } from '@inertiajs/react';
import { Link2, Mail, Trash2, UserPlus, Users } from 'lucide-react';
import { useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import {
    SettingsBody,
    SettingsCard,
    SettingsColumns,
    SettingsField,
    SettingsNote,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
    SettingsSaveBar,
} from '@/components/settings/SettingsPrimitives';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { CopyableText } from '@/components/ui/copyable-text';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { cn, getInitials } from '@/lib/utils';
import type { OrgRole, SharedPageProps } from '@/types/auth';
import type {
    CreateProjectPermissionMode,
    GroupOptionRow,
    MemberRow,
    OrgGlobalPermissionsDto,
    Organization,
    OrganizationInvitation,
} from '@/types/org';

const MANAGE_COLUMNS = 'lg:grid lg:grid-cols-[minmax(0,1fr)_13rem_8rem] lg:items-center lg:gap-4';

export default function OrganizationMembers({
    organization,
    members,
    invitations,
    canManage,
    groups = [],
    globalPermissions,
}: {
    organization: Organization;
    members: MemberRow[];
    invitations: OrganizationInvitation[];
    canManage: boolean;
    groups?: GroupOptionRow[];
    globalPermissions?: OrgGlobalPermissionsDto;
}) {
    const { t } = useTranslation();
    const page = usePage<SharedPageProps>();
    const currentUserId = page.props.auth.user?.id ?? null;
    const inviteUrl = typeof page.flash?.invite_url === 'string' ? page.flash.invite_url : null;
    const [inviting, setInviting] = useState(false);
    const [revokeTarget, setRevokeTarget] = useState<OrganizationInvitation | null>(null);

    const savedMode = globalPermissions?.create_project_mode ?? 'admins_only';
    const savedGroupIds = globalPermissions?.create_project_group_ids ?? [];
    const [permMode, setPermMode] = useState<CreateProjectPermissionMode>(savedMode);
    const [selectedGroupIds, setSelectedGroupIds] = useState<number[]>(savedGroupIds);
    const [savingPerms, setSavingPerms] = useState(false);
    const [busyMemberId, setBusyMemberId] = useState<number | null>(null);

    const permsDirty =
        permMode !== savedMode ||
        (permMode === 'selected' &&
            (selectedGroupIds.length !== savedGroupIds.length ||
                selectedGroupIds.some((id) => !savedGroupIds.includes(id))));

    const discardPerms = () => {
        setPermMode(savedMode);
        setSelectedGroupIds(savedGroupIds);
    };

    const toggleGroup = (groupId: number, checked: boolean) => {
        setSelectedGroupIds((prev) =>
            checked ? (prev.includes(groupId) ? prev : [...prev, groupId]) : prev.filter((id) => id !== groupId),
        );
    };

    const saveGlobalPermissions = (e: React.FormEvent) => {
        e.preventDefault();
        setSavingPerms(true);
        router.patch(
            '/organizations/global-permissions',
            {
                create_project_mode: permMode,
                create_project_group_ids: permMode === 'selected' ? selectedGroupIds : [],
            },
            {
                preserveScroll: true,
                onFinish: () => setSavingPerms(false),
            },
        );
    };

    const updateMemberRole = (memberId: number, role: OrgRole) => {
        setBusyMemberId(memberId);
        router.patch(
            `/organizations/members/${memberId}`,
            { role },
            {
                preserveScroll: true,
                onFinish: () => setBusyMemberId(null),
            },
        );
    };

    const toggleMemberCreateProjects = (memberId: number, nextValue: boolean) => {
        setBusyMemberId(memberId);
        router.patch(
            `/organizations/members/${memberId}`,
            { can_create_projects: nextValue },
            {
                preserveScroll: true,
                onFinish: () => setBusyMemberId(null),
            },
        );
    };

    const revokeInvitation = () => {
        if (!revokeTarget) return;
        router.delete(`/organizations/invitations/${revokeTarget.id}`);
        setRevokeTarget(null);
    };

    const roleLabel = (role: OrgRole) => t(`common.${role}`);
    const invitationName = (inv: OrganizationInvitation) => inv.email || t('ui.shareableInviteLink');

    return (
        <OrgAdminLayout>
            <Head title={t('orgs.membersTitle')} />
            <SettingsPageHeader
                icon={Users}
                title={t('orgs.membersTitle')}
                subtitle={`${organization.name} · ${t('orgs.membersSubtitle')}`}
            />

            <div className="space-y-6">
                {canManage && inviteUrl && (
                    <SettingsNote tone="success">
                        <p className="mb-2 font-semibold">{t('orgs.latestInviteLink')}</p>
                        <CopyableText text={inviteUrl} label={t('ui.shareableInviteLink')} />
                    </SettingsNote>
                )}

                <SettingsCard
                    title={t('orgAdmin.overview.members')}
                    count={members.length}
                    action={
                        canManage && (
                            <Button type="button" size="sm" onClick={() => setInviting(true)}>
                                <UserPlus className="h-4 w-4" />
                                {t('orgs.inviteTitle')}
                            </Button>
                        )
                    }
                >
                    {canManage && (
                        <SettingsColumns className={MANAGE_COLUMNS}>
                            <span>{t('common.member')}</span>
                            <span>{t('orgs.canCreateProjectsToggle')}</span>
                            <span>{t('common.role')}</span>
                        </SettingsColumns>
                    )}
                    <SettingsRows>
                        {members.map((m) => {
                            const isSelf = currentUserId === m.user_id;
                            const isOwner = m.role === 'owner';
                            const isAdminRole = m.role === 'owner' || m.role === 'admin';
                            const busy = busyMemberId === m.id;

                            return (
                                <li
                                    key={m.id}
                                    className={cn(
                                        'flex flex-wrap items-center justify-between gap-3 px-5 py-3.5 transition-colors hover:bg-[var(--bg-surface)]',
                                        canManage && MANAGE_COLUMNS,
                                    )}
                                    data-testid={`org-member-row-${m.user_id}`}
                                >
                                    <div className="flex min-w-0 flex-1 basis-60 items-center gap-3">
                                        <Avatar className="size-9">
                                            {m.avatar_url && <AvatarImage src={m.avatar_url} alt={m.name} />}
                                            <AvatarFallback className="text-xs">{getInitials(m.name)}</AvatarFallback>
                                        </Avatar>
                                        <div className="min-w-0">
                                            <p className="text-sm font-medium wrap-anywhere">{m.name}</p>
                                            <p className="text-xs text-[var(--text-muted)] wrap-anywhere">{m.email}</p>
                                        </div>
                                    </div>

                                    {canManage && (
                                        <div className={cn('text-xs', isAdminRole && 'hidden lg:block')}>
                                            {isAdminRole ? null : savedMode === 'all_members' ? (
                                                <span className="text-[var(--text-muted)]">
                                                    {t('orgs.canCreateProjectsAllBadge')}
                                                </span>
                                            ) : m.can_create_projects_via_group ? (
                                                <span className="text-[var(--text-muted)]">
                                                    {t('orgs.canCreateProjectsGroupBadge')}
                                                </span>
                                            ) : (
                                                <label className="flex cursor-pointer items-center gap-2 text-[var(--text-secondary)]">
                                                    <Switch
                                                        checked={Boolean(m.can_create_projects_direct)}
                                                        disabled={busy}
                                                        aria-label={`${t('orgs.canCreateProjectsToggle')}: ${m.name}`}
                                                        onCheckedChange={(checked) =>
                                                            toggleMemberCreateProjects(m.id, checked)
                                                        }
                                                        data-testid={`member-create-project-toggle-${m.user_id}`}
                                                    />
                                                    <span className="lg:sr-only">
                                                        {t('orgs.canCreateProjectsToggle')}
                                                    </span>
                                                </label>
                                            )}
                                        </div>
                                    )}

                                    {canManage && !isOwner && !isSelf ? (
                                        <Select
                                            value={m.role}
                                            disabled={busy}
                                            onValueChange={(val: OrgRole) => updateMemberRole(m.id, val)}
                                        >
                                            <SelectTrigger
                                                className="h-8 w-32 text-xs"
                                                aria-label={`${t('common.role')}: ${m.name}`}
                                                data-testid={`member-role-select-${m.user_id}`}
                                            >
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="member">{t('common.member')}</SelectItem>
                                                <SelectItem value="admin">{t('common.admin')}</SelectItem>
                                            </SelectContent>
                                        </Select>
                                    ) : (
                                        <span className="text-xs font-medium text-[var(--text-secondary)]">
                                            {roleLabel(m.role)}
                                        </span>
                                    )}
                                </li>
                            );
                        })}
                    </SettingsRows>
                </SettingsCard>

                {canManage && invitations.length > 0 && (
                    <SettingsCard title={t('orgs.pendingInvites')} count={invitations.length}>
                        <SettingsRows>
                            {invitations.map((inv) => (
                                <SettingsRow
                                    key={inv.id}
                                    icon={inv.is_link_invite ? Link2 : Mail}
                                    title={invitationName(inv)}
                                    description={`${roleLabel(inv.role)} · ${t('ui.inviteUses')} ${inv.use_count}${
                                        inv.max_uses ? `/${inv.max_uses}` : ''
                                    }`}
                                    actions={
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            aria-label={t('ui.revokeInvite')}
                                            title={t('ui.revokeInvite')}
                                            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                            onClick={() => setRevokeTarget(inv)}
                                        >
                                            <Trash2 className="h-4 w-4" />
                                        </Button>
                                    }
                                />
                            ))}
                        </SettingsRows>
                    </SettingsCard>
                )}

                {canManage && (
                    <form onSubmit={saveGlobalPermissions}>
                        <SettingsCard
                            title={t('orgs.projectCreationModeLabel')}
                            action={
                                <Select
                                    value={permMode}
                                    onValueChange={(v: CreateProjectPermissionMode) => setPermMode(v)}
                                >
                                    <SelectTrigger
                                        className="w-72 max-w-full"
                                        aria-label={t('orgs.projectCreationModeLabel')}
                                        data-testid="project-creation-mode-select"
                                    >
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="admins_only">
                                            {t('orgs.projectCreationAdminsOnly')}
                                        </SelectItem>
                                        <SelectItem value="selected">{t('orgs.projectCreationSelected')}</SelectItem>
                                        <SelectItem value="all_members">
                                            {t('orgs.projectCreationAllMembers')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            }
                        >
                            {permMode === 'selected' && groups.length > 0 && (
                                <SettingsBody
                                    role="group"
                                    aria-label={t('orgs.projectCreationGroupsLabel')}
                                    className="space-y-2"
                                >
                                    <p className="text-xs font-semibold text-[var(--text-secondary)]">
                                        {t('orgs.projectCreationGroupsLabel')}
                                    </p>
                                    <div className="flex flex-wrap gap-x-5 gap-y-1">
                                        {groups.map((g) => (
                                            <label
                                                key={g.id}
                                                className="flex cursor-pointer items-center gap-2 py-1.5 text-sm"
                                            >
                                                <Checkbox
                                                    checked={selectedGroupIds.includes(g.id)}
                                                    onCheckedChange={(v) => toggleGroup(g.id, Boolean(v))}
                                                />
                                                <span>{g.name}</span>
                                            </label>
                                        ))}
                                    </div>
                                </SettingsBody>
                            )}
                            <SettingsSaveBar
                                dirty={permsDirty}
                                processing={savingPerms}
                                onDiscard={discardPerms}
                                data-testid="save-global-permissions-btn"
                            />
                        </SettingsCard>
                    </form>
                )}
            </div>

            {canManage && <InviteMemberDialog open={inviting} onOpenChange={setInviting} />}

            <ConfirmDialog
                open={revokeTarget !== null}
                onOpenChange={(open) => !open && setRevokeTarget(null)}
                title={revokeTarget ? `${t('ui.revokeInvite')}: ${invitationName(revokeTarget)}` : ''}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('orgs.revokeInvite')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={revokeInvitation}
            />
        </OrgAdminLayout>
    );
}

function InviteMemberDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
    const { t } = useTranslation();
    const form = useForm({
        email: '',
        role: 'member' as OrgRole,
        is_link_invite: false,
        max_uses: '',
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.transform((data) => ({
            email: data.is_link_invite ? null : data.email,
            role: data.role,
            is_link_invite: data.is_link_invite,
            max_uses: data.max_uses ? Number(data.max_uses) : null,
        }));
        form.post('/organizations/invitations', {
            onSuccess: () => {
                form.reset();
                onOpenChange(false);
            },
        });
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{t('orgs.inviteTitle')}</DialogTitle>
                    </DialogHeader>
                }
            >
                <form onSubmit={submit} className="space-y-4">
                    <div className="flex items-center justify-between gap-4">
                        <Label htmlFor="link-invite" className="cursor-pointer text-sm font-normal">
                            {t('orgs.inviteLinkToggle')}
                        </Label>
                        <Switch
                            id="link-invite"
                            className="shrink-0"
                            checked={form.data.is_link_invite}
                            onCheckedChange={(checked) => form.setData('is_link_invite', checked)}
                        />
                    </div>

                    {!form.data.is_link_invite && (
                        <SettingsField id="inv-email" label={t('orgs.inviteEmailLabel')} error={form.errors.email}>
                            <Input
                                id="inv-email"
                                type="email"
                                value={form.data.email}
                                onChange={(e) => form.setData('email', e.target.value)}
                                placeholder="teammate@example.com"
                                required
                            />
                        </SettingsField>
                    )}

                    <SettingsField id="inv-role" label={t('common.role')} error={form.errors.role}>
                        <Select value={form.data.role} onValueChange={(val: OrgRole) => form.setData('role', val)}>
                            <SelectTrigger id="inv-role">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="member">{t('common.member')}</SelectItem>
                                <SelectItem value="admin">{t('common.admin')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </SettingsField>

                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={form.processing}>
                            {t('orgs.sendInvite')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
