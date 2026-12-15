import { Head, router, useForm, usePage } from '@inertiajs/react';
import { Copy, FolderPlus, Link2, Mail, ShieldCheck, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { getInitials } from '@/lib/utils';
import type { OrgRole, SharedPageProps } from '@/types/auth';
import type {
    CreateProjectPermissionMode,
    GroupOptionRow,
    MemberRow,
    OrgGlobalPermissionsDto,
    Organization,
    OrganizationInvitation,
} from '@/types/org';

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
    const [copied, setCopied] = useState(false);

    const [permMode, setPermMode] = useState<CreateProjectPermissionMode>(
        globalPermissions?.create_project_mode ?? 'admins_only',
    );
    const [selectedGroupIds, setSelectedGroupIds] = useState<number[]>(
        globalPermissions?.create_project_group_ids ?? [],
    );
    const [savingPerms, setSavingPerms] = useState(false);
    const [busyMemberId, setBusyMemberId] = useState<number | null>(null);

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
            onSuccess: () => form.reset(),
        });
    };

    const copyUrl = async (url: string) => {
        await navigator.clipboard.writeText(url);
        setCopied(true);
        setTimeout(() => setCopied(false), 1500);
    };

    return (
        <OrgAdminLayout>
            <Head title={t('orgs.membersTitle')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('orgs.membersTitle')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {organization.name} · {t('orgs.membersSubtitle')}
                    </p>
                </div>

                {canManage && (
                    <Card>
                        <CardHeader>
                            <CardTitle>{t('orgs.inviteTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            {inviteUrl && (
                                <div className="rounded-md border border-[var(--border-default)] bg-[var(--status-done-bg)] p-3 text-xs text-[var(--status-done-fg)] space-y-2">
                                    <p className="font-semibold">{t('orgs.latestInviteLink')}</p>
                                    <div className="flex items-center gap-2">
                                        <code className="flex-1 break-all rounded bg-black/10 px-2 py-1 font-mono">
                                            {inviteUrl}
                                        </code>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => void copyUrl(inviteUrl)}
                                        >
                                            <Copy className="h-3.5 w-3.5" />
                                            <span>{copied ? t('common.copied') : t('common.copy')}</span>
                                        </Button>
                                    </div>
                                </div>
                            )}

                            <form onSubmit={submit} className="space-y-4">
                                <div className="flex items-center gap-2.5">
                                    <Switch
                                        id="link-invite"
                                        checked={form.data.is_link_invite}
                                        onCheckedChange={(checked) => form.setData('is_link_invite', checked)}
                                    />
                                    <Label htmlFor="link-invite" className="cursor-pointer font-normal text-xs">
                                        {t('orgs.inviteLinkToggle')}
                                    </Label>
                                </div>

                                <div className="grid gap-3 sm:grid-cols-3">
                                    {!form.data.is_link_invite && (
                                        <div className="space-y-1 sm:col-span-2">
                                            <Label htmlFor="inv-email">{t('orgs.inviteEmailLabel')}</Label>
                                            <Input
                                                id="inv-email"
                                                type="email"
                                                value={form.data.email}
                                                onChange={(e) => form.setData('email', e.target.value)}
                                                placeholder="teammate@example.com"
                                                required
                                            />
                                            {form.errors.email && (
                                                <p className="text-xs text-[var(--danger-fg)]">{form.errors.email}</p>
                                            )}
                                        </div>
                                    )}

                                    <div className="space-y-1">
                                        <Label>{t('common.role')}</Label>
                                        <Select
                                            value={form.data.role}
                                            onValueChange={(val: OrgRole) => form.setData('role', val)}
                                        >
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="member">{t('common.member')}</SelectItem>
                                                <SelectItem value="admin">{t('common.admin')}</SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>
                                </div>

                                <Button type="submit" size="sm" disabled={form.processing}>
                                    {t('orgs.sendInvite')}
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                )}

                {canManage && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2">
                                <ShieldCheck className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('orgs.projectCreationTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={saveGlobalPermissions} className="space-y-4">
                                <div className="grid gap-3 sm:grid-cols-2 sm:items-end">
                                    <div className="space-y-1">
                                        <Label className="text-xs">{t('orgs.projectCreationModeLabel')}</Label>
                                        <Select
                                            value={permMode}
                                            onValueChange={(v: CreateProjectPermissionMode) => setPermMode(v)}
                                        >
                                            <SelectTrigger data-testid="project-creation-mode-select">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="admins_only">
                                                    {t('orgs.projectCreationAdminsOnly')}
                                                </SelectItem>
                                                <SelectItem value="selected">
                                                    {t('orgs.projectCreationSelected')}
                                                </SelectItem>
                                                <SelectItem value="all_members">
                                                    {t('orgs.projectCreationAllMembers')}
                                                </SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>
                                    <div className="flex sm:justify-end">
                                        <Button
                                            type="submit"
                                            size="sm"
                                            disabled={savingPerms}
                                            data-testid="save-global-permissions-btn"
                                        >
                                            {t('common.save')}
                                        </Button>
                                    </div>
                                </div>

                                {permMode === 'selected' && groups.length > 0 && (
                                    <div className="space-y-2 rounded-md border border-[var(--border-subtle)] p-3">
                                        <p className="text-xs font-medium text-[var(--text-primary)]">
                                            {t('orgs.projectCreationGroupsLabel')}
                                        </p>
                                        <div className="flex flex-wrap gap-3">
                                            {groups.map((g) => {
                                                const checked = selectedGroupIds.includes(g.id);
                                                return (
                                                    <label
                                                        key={g.id}
                                                        className="flex items-center gap-2 text-xs cursor-pointer"
                                                    >
                                                        <Checkbox
                                                            checked={checked}
                                                            onCheckedChange={(v) => toggleGroup(g.id, Boolean(v))}
                                                        />
                                                        <span>{g.name}</span>
                                                    </label>
                                                );
                                            })}
                                        </div>
                                    </div>
                                )}
                            </form>
                        </CardContent>
                    </Card>
                )}

                <Card>
                    <CardHeader>
                        <CardTitle>
                            {t('orgs.membersTitle')} ({members.length})
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="divide-y divide-[var(--border-subtle)]">
                        {members.map((m) => {
                            const isSelf = currentUserId === m.user_id;
                            const isOwner = m.role === 'owner';
                            const isAdminRole = m.role === 'owner' || m.role === 'admin';
                            const effectiveMode = globalPermissions?.create_project_mode ?? 'admins_only';
                            const busy = busyMemberId === m.id;

                            return (
                                <div
                                    key={m.id}
                                    className="flex flex-wrap items-center justify-between gap-3 py-3"
                                    data-testid={`org-member-row-${m.user_id}`}
                                >
                                    <div className="flex items-center gap-3">
                                        <Avatar className="h-8 w-8">
                                            {m.avatar_url && <AvatarImage src={m.avatar_url} alt={m.name} />}
                                            <AvatarFallback className="text-xs">{getInitials(m.name)}</AvatarFallback>
                                        </Avatar>
                                        <div>
                                            <p className="text-sm font-medium">{m.name}</p>
                                            <p className="text-xs text-[var(--text-muted)]">{m.email}</p>
                                        </div>
                                    </div>

                                    <div className="flex flex-wrap items-center gap-3">
                                        {canManage && !isAdminRole && (
                                            <div className="flex items-center gap-2">
                                                {effectiveMode === 'all_members' ? (
                                                    <Badge variant="outline" className="gap-1 text-[11px] font-normal">
                                                        <FolderPlus className="h-3 w-3" />
                                                        {t('orgs.canCreateProjectsAllBadge')}
                                                    </Badge>
                                                ) : m.can_create_projects_via_group ? (
                                                    <Badge variant="outline" className="gap-1 text-[11px] font-normal">
                                                        <FolderPlus className="h-3 w-3" />
                                                        {t('orgs.canCreateProjectsGroupBadge')}
                                                    </Badge>
                                                ) : (
                                                    <label className="flex items-center gap-2 text-xs text-[var(--text-muted)] cursor-pointer">
                                                        <Switch
                                                            checked={Boolean(m.can_create_projects_direct)}
                                                            disabled={busy}
                                                            onCheckedChange={(checked) =>
                                                                toggleMemberCreateProjects(m.id, checked)
                                                            }
                                                            data-testid={`member-create-project-toggle-${m.user_id}`}
                                                        />
                                                        <span>{t('orgs.canCreateProjectsToggle')}</span>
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
                                                    className="h-8 w-28 text-xs"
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
                                            <Badge variant={isAdminRole ? 'primary' : 'default'}>{m.role}</Badge>
                                        )}
                                    </div>
                                </div>
                            );
                        })}
                    </CardContent>
                </Card>

                {canManage && invitations.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle>{t('orgs.pendingInvites')}</CardTitle>
                        </CardHeader>
                        <CardContent className="divide-y divide-[var(--border-subtle)]">
                            {invitations.map((inv) => (
                                <div key={inv.id} className="flex items-center justify-between py-2.5 text-sm">
                                    <div className="flex items-center gap-2.5">
                                        {inv.is_link_invite ? (
                                            <Link2 className="h-4 w-4 text-[var(--accent-fg)]" />
                                        ) : (
                                            <Mail className="h-4 w-4 text-[var(--text-muted)]" />
                                        )}
                                        <span>{inv.email || t('ui.shareableInviteLink')}</span>
                                        <Badge variant="outline">{inv.role}</Badge>
                                        <span className="text-xs text-[var(--text-muted)]">
                                            {t('ui.inviteUses')} {inv.use_count}
                                            {inv.max_uses ? `/${inv.max_uses}` : ''}
                                        </span>
                                    </div>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        aria-label={t('ui.revokeInvite')}
                                        title={t('ui.revokeInvite')}
                                        onClick={() => router.delete(`/organizations/invitations/${inv.id}`)}
                                    >
                                        <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                    </Button>
                                </div>
                            ))}
                        </CardContent>
                    </Card>
                )}
            </div>
        </OrgAdminLayout>
    );
}
