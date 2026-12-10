import { Head, router, useForm } from '@inertiajs/react';
import { Plus, Shield, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { UserSummary } from '@/types/auth';
import type {
    GranteeType,
    GroupDto,
    Organization,
    PermissionSchemeDto,
    PermissionSchemeGrant,
    ProjectRole,
} from '@/types/org';

export default function OrganizationPermissionSchemes({
    organization,
    schemes,
    roles,
    groups,
    users,
    permissions,
    canManage,
}: {
    organization: Organization;
    schemes: PermissionSchemeDto[];
    roles: ProjectRole[];
    groups: GroupDto[];
    users: UserSummary[];
    permissions: string[];
    canManage: boolean;
}) {
    const { t } = useTranslation();

    const schemeForm = useForm({ name: '', description: '' });
    const roleForm = useForm({ name: '', description: '' });

    const [grantPermission, setGrantPermission] = useState<string>(permissions[0] || 'browse_projects');
    const [grantType, setGrantType] = useState<GranteeType>('project_role');
    const [grantTargetId, setGrantTargetId] = useState<string>(roles[0]?.id ? String(roles[0].id) : '');

    const formatGrantee = (g: PermissionSchemeGrant) => {
        if (g.grantee_type === 'any_logged_in') return t('m5Extra.granteeAnyLoggedIn');
        if (g.grantee_type === 'project_lead') return t('m5Extra.granteeProjectLead');
        if (g.grantee_type === 'reporter') return t('m5Extra.granteeReporter');
        if (g.grantee_type === 'assignee') return t('m5Extra.granteeAssignee');
        if (g.grantee_type === 'project_role') {
            return t('m5Extra.rolePrefix', {
                name: String(roles.find((r) => r.id === g.grantee_id)?.name ?? g.grantee_id ?? ''),
            });
        }
        if (g.grantee_type === 'group') {
            return t('m5Extra.groupPrefix', {
                name: String(groups.find((gr) => gr.id === g.grantee_id)?.name ?? g.grantee_id ?? ''),
            });
        }
        if (g.grantee_type === 'user') {
            return t('m5Extra.userPrefix', {
                name: String(users.find((u) => u.id === g.grantee_id)?.name ?? g.grantee_id ?? ''),
            });
        }
        return g.grantee_type;
    };

    const addGrant = (scheme: PermissionSchemeDto) => {
        const needsId = grantType === 'project_role' || grantType === 'group' || grantType === 'user';
        const nextGrants = [
            ...scheme.grants.map((g) => ({
                permission: g.permission,
                grantee_type: g.grantee_type,
                grantee_id: g.grantee_id,
            })),
            {
                permission: grantPermission,
                grantee_type: grantType,
                grantee_id: needsId && grantTargetId ? Number(grantTargetId) : null,
            },
        ];

        router.patch(`/organizations/permission-schemes/${scheme.id}`, {
            grants: nextGrants,
        });
    };

    const removeGrant = (scheme: PermissionSchemeDto, grantId: number) => {
        const nextGrants = scheme.grants
            .filter((g) => g.id !== grantId)
            .map((g) => ({
                permission: g.permission,
                grantee_type: g.grantee_type,
                grantee_id: g.grantee_id,
            }));

        router.patch(`/organizations/permission-schemes/${scheme.id}`, {
            grants: nextGrants,
        });
    };

    return (
        <AppShell>
            <Head title={t('orgs.schemesTitle')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('orgs.schemesTitle')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {organization.name} · {t('orgs.schemesSubtitle')}
                    </p>
                </div>

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle>{t('orgs.projectRolesTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            {canManage && (
                                <form
                                    onSubmit={(e) => {
                                        e.preventDefault();
                                        roleForm.post('/organizations/project-roles', {
                                            onSuccess: () => roleForm.reset(),
                                        });
                                    }}
                                    className="flex items-center gap-2"
                                >
                                    <Input
                                        value={roleForm.data.name}
                                        onChange={(e) => roleForm.setData('name', e.target.value)}
                                        placeholder="QA Reviewers"
                                        required
                                    />
                                    <Button type="submit" size="sm" disabled={roleForm.processing}>
                                        {t('orgs.createRole')}
                                    </Button>
                                </form>
                            )}
                            <div className="flex flex-wrap gap-2">
                                {roles.map((role) => (
                                    <Badge
                                        key={role.id}
                                        variant={role.is_system ? 'primary' : 'outline'}
                                        className="gap-1.5 py-1 px-2.5"
                                    >
                                        <span>{role.name}</span>
                                        {canManage && !role.is_system && (
                                            <button
                                                type="button"
                                                aria-label={t('m5Extra.deleteRole')}
                                                title={t('m5Extra.deleteRole')}
                                                onClick={() => router.delete(`/organizations/project-roles/${role.id}`)}
                                                className="ml-1 text-[var(--danger-fg)] cursor-pointer"
                                            >
                                                ×
                                            </button>
                                        )}
                                    </Badge>
                                ))}
                            </div>
                        </CardContent>
                    </Card>

                    {canManage && (
                        <Card>
                            <CardHeader>
                                <CardTitle>{t('orgs.createScheme')}</CardTitle>
                            </CardHeader>
                            <CardContent>
                                <form
                                    onSubmit={(e) => {
                                        e.preventDefault();
                                        schemeForm.post('/organizations/permission-schemes', {
                                            onSuccess: () => schemeForm.reset(),
                                        });
                                    }}
                                    className="space-y-3"
                                >
                                    <div className="space-y-1">
                                        <Label htmlFor="scheme-name">{t('common.name')}</Label>
                                        <Input
                                            id="scheme-name"
                                            value={schemeForm.data.name}
                                            onChange={(e) => schemeForm.setData('name', e.target.value)}
                                            placeholder="Restricted Security Scheme"
                                            required
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="scheme-desc">{t('common.description')}</Label>
                                        <Input
                                            id="scheme-desc"
                                            value={schemeForm.data.description}
                                            onChange={(e) => schemeForm.setData('description', e.target.value)}
                                        />
                                    </div>
                                    <Button type="submit" size="sm" disabled={schemeForm.processing}>
                                        <Plus className="h-4 w-4" />
                                        <span>{t('orgs.createScheme')}</span>
                                    </Button>
                                </form>
                            </CardContent>
                        </Card>
                    )}
                </div>

                {schemes.map((scheme) => (
                    <Card key={scheme.id}>
                        <CardHeader className="flex-row items-center justify-between space-y-0">
                            <div>
                                <CardTitle className="flex items-center gap-2 text-base">
                                    <Shield className="h-4 w-4 text-[var(--accent-fg)]" />
                                    <span>{scheme.name}</span>
                                    {scheme.is_default && <Badge variant="primary">{t('m5Extra.defaultLabel')}</Badge>}
                                </CardTitle>
                                {scheme.description && <CardDescription>{scheme.description}</CardDescription>}
                            </div>
                            {canManage && !scheme.is_default && (
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="ghost"
                                    aria-label={t('m5Extra.deleteScheme')}
                                    title={t('m5Extra.deleteScheme')}
                                    onClick={() => router.delete(`/organizations/permission-schemes/${scheme.id}`)}
                                >
                                    <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                </Button>
                            )}
                        </CardHeader>

                        <CardContent className="space-y-4">
                            {canManage && (
                                <div className="grid gap-2 sm:grid-cols-4 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                                    <Select value={grantPermission} onValueChange={setGrantPermission}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {permissions.map((p) => (
                                                <SelectItem key={p} value={p}>
                                                    {p}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>

                                    <Select
                                        value={grantType}
                                        onValueChange={(val: GranteeType) => {
                                            setGrantType(val);
                                            if (val === 'project_role') setGrantTargetId(String(roles[0]?.id ?? ''));
                                            else if (val === 'group') setGrantTargetId(String(groups[0]?.id ?? ''));
                                            else if (val === 'user') setGrantTargetId(String(users[0]?.id ?? ''));
                                            else setGrantTargetId('');
                                        }}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="project_role">
                                                {t('m5Extra.granteeProjectRole')}
                                            </SelectItem>
                                            <SelectItem value="group">{t('m5Extra.granteeGroup')}</SelectItem>
                                            <SelectItem value="user">{t('m5Extra.granteeUser')}</SelectItem>
                                            <SelectItem value="any_logged_in">
                                                {t('m5Extra.granteeAnyLoggedIn')}
                                            </SelectItem>
                                            <SelectItem value="project_lead">
                                                {t('m5Extra.granteeProjectLead')}
                                            </SelectItem>
                                            <SelectItem value="reporter">{t('m5Extra.granteeReporter')}</SelectItem>
                                            <SelectItem value="assignee">{t('m5Extra.granteeAssignee')}</SelectItem>
                                        </SelectContent>
                                    </Select>

                                    {grantType === 'project_role' || grantType === 'group' || grantType === 'user' ? (
                                        <Select value={grantTargetId} onValueChange={setGrantTargetId}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {grantType === 'project_role' &&
                                                    roles.map((r) => (
                                                        <SelectItem key={r.id} value={String(r.id)}>
                                                            {r.name}
                                                        </SelectItem>
                                                    ))}
                                                {grantType === 'group' &&
                                                    groups.map((g) => (
                                                        <SelectItem key={g.id} value={String(g.id)}>
                                                            {g.name}
                                                        </SelectItem>
                                                    ))}
                                                {grantType === 'user' &&
                                                    users.map((u) => (
                                                        <SelectItem key={u.id} value={String(u.id)}>
                                                            {u.name}
                                                        </SelectItem>
                                                    ))}
                                            </SelectContent>
                                        </Select>
                                    ) : (
                                        <div className="flex items-center px-3 text-xs text-[var(--text-muted)]">—</div>
                                    )}

                                    <Button type="button" size="sm" onClick={() => addGrant(scheme)}>
                                        {t('orgs.addGrant')}
                                    </Button>
                                </div>
                            )}

                            <div className="divide-y divide-[var(--border-subtle)]">
                                {permissions.map((perm) => {
                                    const matched = scheme.grants.filter((g) => g.permission === perm);
                                    return (
                                        <div
                                            key={perm}
                                            className="flex flex-wrap items-center justify-between gap-2 py-2"
                                        >
                                            <span className="font-mono text-xs font-medium text-[var(--text-primary)]">
                                                {perm}
                                            </span>
                                            <div className="flex flex-wrap gap-1.5">
                                                {matched.length === 0 ? (
                                                    <span className="text-xs text-[var(--text-muted)]">—</span>
                                                ) : (
                                                    matched.map((g) => (
                                                        <Badge key={g.id} variant="default" className="gap-1">
                                                            <span>{formatGrantee(g)}</span>
                                                            {canManage && (
                                                                <button
                                                                    type="button"
                                                                    aria-label={t('m5Extra.deleteGrant')}
                                                                    title={t('m5Extra.deleteGrant')}
                                                                    onClick={() => removeGrant(scheme, g.id)}
                                                                    className="ml-1 text-[var(--danger-fg)] cursor-pointer"
                                                                >
                                                                    ×
                                                                </button>
                                                            )}
                                                        </Badge>
                                                    ))
                                                )}
                                            </div>
                                        </div>
                                    );
                                })}
                            </div>
                        </CardContent>
                    </Card>
                ))}
            </div>
        </AppShell>
    );
}
