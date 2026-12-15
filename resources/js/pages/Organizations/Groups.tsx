import { Head, router, useForm } from '@inertiajs/react';
import { Plus, Trash2, UserPlus } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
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
    const [selectedUsers, setSelectedUsers] = useState<Record<number, string>>({});

    const form = useForm({
        name: '',
        description: '',
    });

    const submitGroup = (e: React.FormEvent) => {
        e.preventDefault();
        form.post('/organizations/groups', {
            onSuccess: () => form.reset(),
        });
    };

    const addMember = (groupId: number) => {
        const uid = selectedUsers[groupId] || (orgUsers[0]?.id ? String(orgUsers[0].id) : '');
        if (!uid) return;
        router.post(`/organizations/groups/${groupId}/members`, { user_id: Number(uid) });
    };

    return (
        <OrgAdminLayout>
            <Head title={t('orgs.groupsTitle')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('orgs.groupsTitle')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {organization.name} · {t('orgs.groupsSubtitle')}
                    </p>
                </div>

                {canManage && (
                    <Card>
                        <CardHeader>
                            <CardTitle>{t('orgs.createGroup')}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={submitGroup} className="grid gap-3 sm:grid-cols-3">
                                <div className="space-y-1">
                                    <Label htmlFor="grp-name">{t('common.name')}</Label>
                                    <Input
                                        id="grp-name"
                                        value={form.data.name}
                                        onChange={(e) => form.setData('name', e.target.value)}
                                        placeholder="qa-engineers"
                                        required
                                    />
                                    {form.errors.name && (
                                        <p className="text-xs text-[var(--danger-fg)]">{form.errors.name}</p>
                                    )}
                                </div>
                                <div className="space-y-1">
                                    <Label htmlFor="grp-desc">{t('common.description')}</Label>
                                    <Input
                                        id="grp-desc"
                                        value={form.data.description}
                                        onChange={(e) => form.setData('description', e.target.value)}
                                    />
                                </div>
                                <div className="flex items-end">
                                    <Button type="submit" size="sm" disabled={form.processing}>
                                        <Plus className="h-4 w-4" />
                                        <span>{t('orgs.createGroup')}</span>
                                    </Button>
                                </div>
                            </form>
                        </CardContent>
                    </Card>
                )}

                <div className="space-y-4">
                    {groups.map((group) => (
                        <Card key={group.id}>
                            <CardHeader className="flex-row items-center justify-between space-y-0">
                                <div>
                                    <CardTitle className="flex items-center gap-2 text-base">
                                        <span>{group.name}</span>
                                        <Badge variant="outline" className="font-mono text-[11px]">
                                            {group.slug}
                                        </Badge>
                                        {group.is_system && <Badge variant="primary">{t('common.system')}</Badge>}
                                    </CardTitle>
                                    {group.description && <CardDescription>{group.description}</CardDescription>}
                                </div>
                                {canManage && !group.is_system && (
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant="ghost"
                                        onClick={() => router.delete(`/organizations/groups/${group.id}`)}
                                    >
                                        <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                    </Button>
                                )}
                            </CardHeader>
                            <CardContent className="space-y-3">
                                {canManage && orgUsers.length > 0 && (
                                    <div className="flex items-center gap-2">
                                        <div className="w-64">
                                            <Select
                                                value={selectedUsers[group.id] || String(orgUsers[0].id)}
                                                onValueChange={(val) =>
                                                    setSelectedUsers((prev) => ({ ...prev, [group.id]: val }))
                                                }
                                            >
                                                <SelectTrigger>
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {orgUsers.map((u) => (
                                                        <SelectItem key={u.id} value={String(u.id)}>
                                                            {u.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => addMember(group.id)}
                                        >
                                            <UserPlus className="h-3.5 w-3.5" />
                                            <span>{t('common.add')}</span>
                                        </Button>
                                    </div>
                                )}

                                <div className="flex flex-wrap gap-2">
                                    {group.members.map((m) => (
                                        <Badge key={m.id} variant="default" className="gap-1.5 py-1 px-2.5">
                                            <span>{m.name}</span>
                                            {canManage && (
                                                <button
                                                    type="button"
                                                    onClick={() =>
                                                        router.delete(
                                                            `/organizations/groups/${group.id}/members/${m.user_id}`,
                                                        )
                                                    }
                                                    className="ml-1 text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                                >
                                                    ×
                                                </button>
                                            )}
                                        </Badge>
                                    ))}
                                </div>
                            </CardContent>
                        </Card>
                    ))}
                </div>
            </div>
        </OrgAdminLayout>
    );
}
