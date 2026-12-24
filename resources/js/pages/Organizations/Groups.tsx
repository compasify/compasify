import { Head, router, useForm } from '@inertiajs/react';
import { Plus, Trash2, UserPlus, UsersRound, X } from 'lucide-react';
import { useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    SettingsCard,
    SettingsField,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import type { UserSummary } from '@/types/auth';
import type { GroupDto, Organization } from '@/types/org';

export default function OrganizationGroups({
    organization,
    groups,
    orgUsers,
    canManage,
}: {
    organization: Organization;
    groups: GroupDto[];
    orgUsers: UserSummary[];
    canManage: boolean;
}) {
    const { t } = useTranslation();
    const [creating, setCreating] = useState(false);
    const [deleteTarget, setDeleteTarget] = useState<GroupDto | null>(null);

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/organizations/groups/${deleteTarget.id}`);
        setDeleteTarget(null);
    };

    return (
        <OrgAdminLayout>
            <Head title={t('orgs.groupsTitle')} />
            <SettingsPageHeader
                icon={UsersRound}
                title={t('orgs.groupsTitle')}
                subtitle={`${organization.name} · ${t('orgs.groupsSubtitle')}`}
            />

            {groups.length === 0 ? (
                <EmptyState
                    variant="teams"
                    title={t('orgs.noGroups')}
                    description={t('orgs.groupsSubtitle')}
                    actionLabel={canManage ? t('orgs.createGroup') : undefined}
                    onAction={canManage ? () => setCreating(true) : undefined}
                />
            ) : (
                <SettingsCard
                    title={t('orgs.allGroups')}
                    count={groups.length}
                    action={
                        canManage && (
                            <Button type="button" size="sm" onClick={() => setCreating(true)}>
                                <Plus className="h-4 w-4" />
                                {t('orgs.createGroup')}
                            </Button>
                        )
                    }
                >
                    <SettingsRows>
                        {groups.map((group) => (
                            <SettingsRow
                                key={group.id}
                                icon={UsersRound}
                                title={group.name}
                                meta={
                                    <>
                                        <span className="font-mono text-xs font-normal text-[var(--text-muted)] wrap-anywhere">
                                            {group.slug}
                                        </span>
                                        {group.is_system && <Badge>{t('common.system')}</Badge>}
                                    </>
                                }
                                description={group.description}
                                actions={
                                    canManage && (
                                        <>
                                            {orgUsers.length > 0 && <AddMember group={group} users={orgUsers} />}
                                            {!group.is_system && (
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    title={t('common.delete')}
                                                    aria-label={`${t('common.delete')}: ${group.name}`}
                                                    className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                    onClick={() => setDeleteTarget(group)}
                                                >
                                                    <Trash2 className="h-4 w-4" />
                                                </Button>
                                            )}
                                        </>
                                    )
                                }
                            >
                                <GroupMembers group={group} canManage={canManage} />
                            </SettingsRow>
                        ))}
                    </SettingsRows>
                </SettingsCard>
            )}

            {canManage && <CreateGroupDialog open={creating} onOpenChange={setCreating} />}

            <ConfirmDialog
                open={deleteTarget !== null}
                onOpenChange={(open) => !open && setDeleteTarget(null)}
                title={deleteTarget ? `${t('common.delete')}: ${deleteTarget.name}` : ''}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={confirmDelete}
            />
        </OrgAdminLayout>
    );
}

function GroupMembers({ group, canManage }: { group: GroupDto; canManage: boolean }) {
    const { t } = useTranslation();

    if (group.members.length === 0) {
        return <p className="mt-2 text-xs text-[var(--text-muted)] sm:pl-12">{t('ui.noMembers')}</p>;
    }

    return (
        <ul className="mt-2.5 flex flex-wrap gap-1.5 sm:pl-12">
            {group.members.map((m) => (
                <li
                    key={m.id}
                    className="inline-flex min-h-7 items-center rounded-md bg-[var(--bg-subtle)] pl-2.5 text-xs font-medium text-[var(--text-secondary)]"
                >
                    <span className={canManage ? undefined : 'pr-2.5'}>{m.name}</span>
                    {canManage && (
                        <button
                            type="button"
                            title={t('common.remove')}
                            aria-label={`${t('common.remove')}: ${m.name}`}
                            onClick={() => router.delete(`/organizations/groups/${group.id}/members/${m.user_id}`)}
                            className="inline-flex size-7 cursor-pointer items-center justify-center rounded-md text-[var(--text-muted)] hover:text-[var(--danger-fg)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none max-sm:size-9"
                        >
                            <X className="size-3" />
                        </button>
                    )}
                </li>
            ))}
        </ul>
    );
}

function AddMember({ group, users }: { group: GroupDto; users: UserSummary[] }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [userId, setUserId] = useState(String(users[0].id));

    const add = () => {
        router.post(`/organizations/groups/${group.id}/members`, { user_id: Number(userId) });
        setOpen(false);
    };

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    aria-label={`${t('search.admin.addMember')}: ${group.name}`}
                >
                    <UserPlus className="h-3.5 w-3.5" />
                    {t('search.admin.addMember')}
                </Button>
            </PopoverTrigger>
            <PopoverContent className="flex w-72 max-w-[calc(100vw-2rem)] items-center gap-2 p-3" align="end">
                <Select value={userId} onValueChange={setUserId}>
                    <SelectTrigger className="min-w-0 flex-1" aria-label={t('common.member')}>
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        {users.map((u) => (
                            <SelectItem key={u.id} value={String(u.id)}>
                                {u.name}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
                <Button type="button" onClick={add}>
                    {t('common.add')}
                </Button>
            </PopoverContent>
        </Popover>
    );
}

function CreateGroupDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
    const { t } = useTranslation();
    const form = useForm({
        name: '',
        description: '',
    });

    const submit = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/organizations/groups', {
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
                        <DialogTitle>{t('orgs.createGroup')}</DialogTitle>
                    </DialogHeader>
                }
            >
                <form onSubmit={submit} className="space-y-4">
                    <SettingsField id="grp-name" label={t('common.name')} error={form.errors.name}>
                        <Input
                            id="grp-name"
                            value={form.data.name}
                            onChange={(e) => form.setData('name', e.target.value)}
                            placeholder="qa-engineers"
                            required
                        />
                    </SettingsField>
                    <SettingsField id="grp-desc" label={t('common.description')} error={form.errors.description}>
                        <Input
                            id="grp-desc"
                            value={form.data.description}
                            onChange={(e) => form.setData('description', e.target.value)}
                        />
                    </SettingsField>
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={form.processing}>
                            {t('orgs.createGroup')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
