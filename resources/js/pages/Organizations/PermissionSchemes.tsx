import { Head, router, useForm } from '@inertiajs/react';
import { Check, Plus, RotateCcw, Shield, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import type { UserSummary } from '@/types/auth';
import type {
    GranteeType,
    GroupDto,
    Organization,
    PermissionSchemeDto,
    PermissionSchemeGrant,
    ProjectRole,
} from '@/types/org';

interface DraftGrant {
    permission: string;
    grantee_type: GranteeType;
    grantee_id: number | null;
}

const PERMISSION_GROUPS: { id: 'project' | 'issues' | 'sprints' | 'comments'; keys: string[] }[] = [
    {
        id: 'project',
        keys: ['browse_projects', 'administer_projects'],
    },
    {
        id: 'issues',
        keys: [
            'create_issues',
            'edit_issues',
            'transition_issues',
            'assign_issues',
            'assignable_user',
            'link_issues',
            'delete_issues',
        ],
    },
    {
        id: 'sprints',
        keys: ['manage_sprints', 'work_on_issues'],
    },
    {
        id: 'comments',
        keys: [
            'add_comments',
            'edit_own_comments',
            'edit_all_comments',
            'delete_own_comments',
            'delete_all_comments',
            'manage_watchers',
        ],
    },
];

function grantKey(g: DraftGrant): string {
    return `${g.permission}|${g.grantee_type}|${g.grantee_id ?? ''}`;
}

function toDraftGrants(grants: PermissionSchemeGrant[]): DraftGrant[] {
    const seen = new Set<string>();
    const out: DraftGrant[] = [];
    for (const g of grants) {
        const draft: DraftGrant = {
            permission: g.permission,
            grantee_type: g.grantee_type,
            grantee_id: g.grantee_id ?? null,
        };
        const k = grantKey(draft);
        if (!seen.has(k)) {
            seen.add(k);
            out.push(draft);
        }
    }
    return out;
}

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

    const defaultSchemeId = useMemo(() => schemes.find((s) => s.is_default)?.id ?? schemes[0]?.id ?? null, [schemes]);
    const [activeSchemeId, setActiveSchemeId] = useState<number | null>(defaultSchemeId);

    const activeScheme = useMemo(
        () => schemes.find((s) => s.id === activeSchemeId) ?? schemes[0] ?? null,
        [schemes, activeSchemeId],
    );

    const [draftGrants, setDraftGrants] = useState<DraftGrant[]>(() =>
        activeScheme ? toDraftGrants(activeScheme.grants) : [],
    );
    const [savingMatrix, setSavingMatrix] = useState(false);

    // Sync local draft whenever the selected scheme or server grants change
    const serverGrantsSignature = useMemo(() => {
        if (!activeScheme) return '';
        return toDraftGrants(activeScheme.grants).map(grantKey).sort().join(';');
    }, [activeScheme]);

    useEffect(() => {
        if (activeScheme) {
            setDraftGrants(toDraftGrants(activeScheme.grants));
        } else {
            setDraftGrants([]);
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [activeScheme?.id, serverGrantsSignature]);

    // Modals for creating Role / Scheme
    const [roleModalOpen, setRoleModalOpen] = useState(false);
    const [schemeModalOpen, setSchemeModalOpen] = useState(false);

    const roleForm = useForm({
        name: '',
        description: '',
        copy_from_role_id: 'none',
    });
    const schemeForm = useForm({
        name: '',
        description: '',
    });

    // Extra grant popover state (per permission row)
    const [extraPopoverPerm, setExtraPopoverPerm] = useState<string | null>(null);
    const [extraType, setExtraType] = useState<GranteeType>('group');
    const [extraTargetId, setExtraTargetId] = useState<string>(groups[0]?.id ? String(groups[0].id) : '');

    // Build categorized permission sections (preserving any future backend permission keys)
    const groupedPermissions = useMemo(() => {
        const permSet = new Set(permissions);
        const used = new Set<string>();
        const sections: { id: string; label: string; keys: string[] }[] = [];

        for (const group of PERMISSION_GROUPS) {
            const keys = group.keys.filter((k) => permSet.has(k));
            if (keys.length > 0) {
                for (const k of keys) used.add(k);
                sections.push({
                    id: group.id,
                    label: t(`orgs.permissionGroups.${group.id}`),
                    keys,
                });
            }
        }
        const remaining = permissions.filter((k) => !used.has(k));
        if (remaining.length > 0) {
            sections.push({
                id: 'other',
                label: t('orgs.permissionGroups.other'),
                keys: remaining,
            });
        }
        return sections;
    }, [permissions, t]);

    const permissionLabel = (perm: string) => {
        const key = `orgs.permissionLabels.${perm}` as TranslationKey;
        const translated = t(key);
        return translated === key ? perm : translated;
    };

    const draftSet = useMemo(() => new Set(draftGrants.map(grantKey)), [draftGrants]);
    const serverSet = useMemo(
        () => new Set((activeScheme ? toDraftGrants(activeScheme.grants) : []).map(grantKey)),
        [activeScheme],
    );

    const diffSummary = useMemo(() => {
        let added = 0;
        let removed = 0;
        for (const k of draftSet) {
            if (!serverSet.has(k)) added++;
        }
        for (const k of serverSet) {
            if (!draftSet.has(k)) removed++;
        }
        return { added, removed, hasChanges: added > 0 || removed > 0 };
    }, [draftSet, serverSet]);

    const hasRolePermission = (roleId: number, permission: string) =>
        draftSet.has(grantKey({ permission, grantee_type: 'project_role', grantee_id: roleId }));

    const setRolePermissions = (roleId: number, perms: string[], enable: boolean) => {
        if (!canManage) return;
        setDraftGrants((prev) => {
            const map = new Map(prev.map((g) => [grantKey(g), g]));
            for (const permission of perms) {
                const entry: DraftGrant = { permission, grantee_type: 'project_role', grantee_id: roleId };
                const k = grantKey(entry);
                if (enable) {
                    map.set(k, entry);
                    // Smart dependency: granting any action implies browse_projects
                    if (permission !== 'browse_projects' && permissions.includes('browse_projects')) {
                        const browse: DraftGrant = {
                            permission: 'browse_projects',
                            grantee_type: 'project_role',
                            grantee_id: roleId,
                        };
                        map.set(grantKey(browse), browse);
                    }
                } else {
                    map.delete(k);
                }
            }
            return Array.from(map.values());
        });
    };

    const addExtraGrant = (permission: string) => {
        if (!canManage) return;
        const needsId = extraType === 'group' || extraType === 'user';
        const granteeId = needsId ? (extraTargetId ? Number(extraTargetId) : null) : null;
        if (needsId && !granteeId) return;

        const entry: DraftGrant = { permission, grantee_type: extraType, grantee_id: granteeId };
        setDraftGrants((prev) => {
            const k = grantKey(entry);
            if (prev.some((g) => grantKey(g) === k)) return prev;
            return [...prev, entry];
        });
        setExtraPopoverPerm(null);
    };

    const removeExtraGrant = (target: DraftGrant) => {
        if (!canManage) return;
        const k = grantKey(target);
        setDraftGrants((prev) => prev.filter((g) => grantKey(g) !== k));
    };

    const saveMatrix = () => {
        if (!activeScheme || !diffSummary.hasChanges) return;
        setSavingMatrix(true);
        router.patch(
            `/organizations/permission-schemes/${activeScheme.id}`,
            { grants: draftGrants as never },
            {
                preserveScroll: true,
                onFinish: () => setSavingMatrix(false),
            },
        );
    };

    const discardMatrix = () => {
        if (activeScheme) {
            setDraftGrants(toDraftGrants(activeScheme.grants));
        }
    };

    const formatExtraGrantee = (g: DraftGrant) => {
        if (g.grantee_type === 'any_logged_in') return t('ui.granteeAnyLoggedIn');
        if (g.grantee_type === 'project_lead') return t('ui.granteeProjectLead');
        if (g.grantee_type === 'reporter') return t('ui.granteeReporter');
        if (g.grantee_type === 'assignee') return t('ui.granteeAssignee');
        if (g.grantee_type === 'group') {
            return t('ui.groupPrefix', {
                name: String(groups.find((gr) => gr.id === g.grantee_id)?.name ?? g.grantee_id ?? ''),
            });
        }
        if (g.grantee_type === 'user') {
            return t('ui.userPrefix', {
                name: String(users.find((u) => u.id === g.grantee_id)?.name ?? g.grantee_id ?? ''),
            });
        }
        return g.grantee_type;
    };

    const extraGrantsByPermission = useMemo(() => {
        const map = new Map<string, DraftGrant[]>();
        for (const g of draftGrants) {
            if (g.grantee_type === 'project_role') continue;
            const list = map.get(g.permission) ?? [];
            list.push(g);
            map.set(g.permission, list);
        }
        return map;
    }, [draftGrants]);

    const submitCreateRole = (e: React.FormEvent) => {
        e.preventDefault();
        roleForm.transform((data) => ({
            name: data.name,
            description: data.description.trim() || null,
            copy_from_role_id:
                data.copy_from_role_id && data.copy_from_role_id !== 'none' ? Number(data.copy_from_role_id) : null,
        }));
        roleForm.post('/organizations/project-roles', {
            preserveScroll: true,
            onSuccess: () => {
                roleForm.reset();
                setRoleModalOpen(false);
            },
        });
    };

    const submitCreateScheme = (e: React.FormEvent) => {
        e.preventDefault();
        schemeForm.post('/organizations/permission-schemes', {
            preserveScroll: true,
            onSuccess: () => {
                schemeForm.reset();
                setSchemeModalOpen(false);
            },
        });
    };

    return (
        <OrgAdminLayout>
            <Head title={t('orgs.schemesTitle')} />
            <div className="space-y-5">
                {/* Page header + quick actions */}
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight">{t('orgs.schemesTitle')}</h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {organization.name} · {t('orgs.schemesSubtitle')}
                        </p>
                    </div>

                    {canManage && (
                        <div className="flex flex-wrap items-center gap-2">
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => setRoleModalOpen(true)}
                                data-testid="open-create-role-btn"
                            >
                                <Plus className="mr-1.5 h-3.5 w-3.5" />
                                {t('orgs.createRole')}
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => setSchemeModalOpen(true)}
                                data-testid="open-create-scheme-btn"
                            >
                                <Plus className="mr-1.5 h-3.5 w-3.5" />
                                {t('orgs.createScheme')}
                            </Button>
                        </div>
                    )}
                </div>

                {/* Scheme switcher (when multiple schemes exist) */}
                {schemes.length > 1 && (
                    <div className="flex flex-wrap items-center gap-2">
                        {schemes.map((scheme) => {
                            const selected = activeScheme?.id === scheme.id;
                            return (
                                <Button
                                    key={scheme.id}
                                    type="button"
                                    size="sm"
                                    variant={selected ? 'default' : 'outline'}
                                    onClick={() => setActiveSchemeId(scheme.id)}
                                >
                                    <Shield className="mr-1.5 h-3.5 w-3.5" />
                                    <span>{scheme.name}</span>
                                    {scheme.is_default && (
                                        <span className="ml-1.5 text-[10px] opacity-80">({t('ui.defaultLabel')})</span>
                                    )}
                                </Button>
                            );
                        })}
                    </div>
                )}

                {/* Active Scheme Permission Matrix */}
                {activeScheme && (
                    <Card>
                        <CardHeader className="flex-row flex-wrap items-center justify-between gap-3 space-y-0 pb-3">
                            <div className="flex flex-wrap items-center gap-2">
                                <Shield className="h-4 w-4 text-[var(--accent-fg)]" />
                                <CardTitle className="text-base">{activeScheme.name}</CardTitle>
                                {activeScheme.is_default && <Badge variant="primary">{t('ui.defaultLabel')}</Badge>}
                                {activeScheme.description && (
                                    <span className="text-xs text-[var(--text-muted)]">
                                        · {activeScheme.description}
                                    </span>
                                )}
                            </div>

                            <div className="flex items-center gap-2">
                                {canManage && diffSummary.hasChanges && (
                                    <div className="flex items-center gap-2" data-testid="matrix-unsaved-bar">
                                        <span className="text-xs text-[var(--text-muted)]">
                                            {t('orgs.matrixUnsavedCount', {
                                                added: String(diffSummary.added),
                                                removed: String(diffSummary.removed),
                                            })}
                                        </span>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            disabled={savingMatrix}
                                            onClick={discardMatrix}
                                        >
                                            <RotateCcw className="mr-1 h-3.5 w-3.5" />
                                            {t('orgs.matrixDiscard')}
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            disabled={savingMatrix}
                                            onClick={saveMatrix}
                                            data-testid="save-permission-matrix-btn"
                                        >
                                            <Check className="mr-1 h-3.5 w-3.5" />
                                            {t('common.save')}
                                        </Button>
                                    </div>
                                )}

                                {canManage && !activeScheme.is_default && (
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant="ghost"
                                        aria-label={t('ui.deleteScheme')}
                                        title={t('ui.deleteScheme')}
                                        onClick={() =>
                                            router.delete(`/organizations/permission-schemes/${activeScheme.id}`)
                                        }
                                    >
                                        <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                    </Button>
                                )}
                            </div>
                        </CardHeader>

                        <CardContent className="p-0">
                            <div className="overflow-x-auto">
                                <table className="w-full border-collapse text-left text-xs">
                                    <thead>
                                        <tr className="border-y border-[var(--border-default)] bg-[var(--bg-subtle)]">
                                            <th className="sticky left-0 z-10 min-w-[230px] bg-[var(--bg-subtle)] px-4 py-2.5 font-semibold text-[var(--text-primary)]">
                                                {t('orgs.permissionLabel')}
                                            </th>
                                            {roles.map((role) => {
                                                const checkedCount = permissions.filter((p) =>
                                                    hasRolePermission(role.id, p),
                                                ).length;
                                                const allChecked =
                                                    permissions.length > 0 && checkedCount === permissions.length;
                                                const someChecked = checkedCount > 0 && !allChecked;

                                                return (
                                                    <th
                                                        key={role.id}
                                                        className="min-w-[110px] px-3 py-2.5 text-center font-semibold text-[var(--text-primary)]"
                                                    >
                                                        <div className="flex flex-col items-center gap-1.5">
                                                            <div className="flex items-center gap-1">
                                                                <span>{role.name}</span>
                                                                {canManage && !role.is_system && (
                                                                    <button
                                                                        type="button"
                                                                        aria-label={t('ui.deleteRole')}
                                                                        title={t('ui.deleteRole')}
                                                                        onClick={() =>
                                                                            router.delete(
                                                                                `/organizations/project-roles/${role.id}`,
                                                                            )
                                                                        }
                                                                        className="rounded px-1 text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] cursor-pointer"
                                                                    >
                                                                        ×
                                                                    </button>
                                                                )}
                                                            </div>
                                                            {canManage && (
                                                                <Checkbox
                                                                    checked={
                                                                        allChecked
                                                                            ? true
                                                                            : someChecked
                                                                              ? 'indeterminate'
                                                                              : false
                                                                    }
                                                                    onCheckedChange={(v) =>
                                                                        setRolePermissions(
                                                                            role.id,
                                                                            permissions,
                                                                            Boolean(v),
                                                                        )
                                                                    }
                                                                    aria-label={`${role.name} — select all`}
                                                                />
                                                            )}
                                                        </div>
                                                    </th>
                                                );
                                            })}
                                            <th className="min-w-[200px] px-4 py-2.5 font-semibold text-[var(--text-primary)]">
                                                {t('orgs.matrixOtherGrants')}
                                            </th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {groupedPermissions.map((section) => (
                                            <SectionRows
                                                key={section.id}
                                                section={section}
                                                roles={roles}
                                                canManage={canManage}
                                                hasRolePermission={hasRolePermission}
                                                setRolePermissions={setRolePermissions}
                                                permissionLabel={permissionLabel}
                                                extraGrantsByPermission={extraGrantsByPermission}
                                                formatExtraGrantee={formatExtraGrantee}
                                                removeExtraGrant={removeExtraGrant}
                                                extraPopoverPerm={extraPopoverPerm}
                                                setExtraPopoverPerm={setExtraPopoverPerm}
                                                extraType={extraType}
                                                setExtraType={setExtraType}
                                                extraTargetId={extraTargetId}
                                                setExtraTargetId={setExtraTargetId}
                                                addExtraGrant={addExtraGrant}
                                                groups={groups}
                                                users={users}
                                                t={t}
                                            />
                                        ))}
                                    </tbody>
                                </table>
                            </div>

                            {canManage && diffSummary.hasChanges && (
                                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-default)] bg-[var(--bg-subtle)] px-4 py-2.5">
                                    <span className="text-xs text-[var(--text-muted)]">
                                        {t('orgs.matrixUnsavedCount', {
                                            added: String(diffSummary.added),
                                            removed: String(diffSummary.removed),
                                        })}
                                    </span>
                                    <div className="flex items-center gap-2">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            disabled={savingMatrix}
                                            onClick={discardMatrix}
                                        >
                                            <RotateCcw className="mr-1 h-3.5 w-3.5" />
                                            {t('orgs.matrixDiscard')}
                                        </Button>
                                        <Button type="button" size="sm" disabled={savingMatrix} onClick={saveMatrix}>
                                            <Check className="mr-1 h-3.5 w-3.5" />
                                            {t('common.save')}
                                        </Button>
                                    </div>
                                </div>
                            )}
                        </CardContent>
                    </Card>
                )}
            </div>

            {/* Create Project Role Modal (with Clone from existing role) */}
            <Dialog open={roleModalOpen} onOpenChange={setRoleModalOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('orgs.createRole')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCreateRole} className="space-y-4">
                        <div className="space-y-1">
                            <Label htmlFor="role-name" className="text-xs">
                                {t('common.name')} <span className="text-[var(--danger-fg)]">*</span>
                            </Label>
                            <Input
                                id="role-name"
                                value={roleForm.data.name}
                                onChange={(e) => roleForm.setData('name', e.target.value)}
                                placeholder="Tester, QA Lead, Client..."
                                required
                                data-testid="create-role-name-input"
                            />
                            {roleForm.errors.name && (
                                <p className="text-xs text-[var(--danger-fg)]">{roleForm.errors.name}</p>
                            )}
                        </div>

                        <div className="space-y-1">
                            <Label className="text-xs">
                                {t('orgs.copyPermissionsFrom')}{' '}
                                <span className="font-normal text-[var(--text-muted)]">
                                    ({t('integrations.directory.optionalTag')})
                                </span>
                            </Label>
                            <Select
                                value={roleForm.data.copy_from_role_id}
                                onValueChange={(v) => roleForm.setData('copy_from_role_id', v)}
                            >
                                <SelectTrigger data-testid="copy-role-select">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="none">{t('orgs.copyPermissionsNone')}</SelectItem>
                                    {roles.map((r) => (
                                        <SelectItem key={r.id} value={String(r.id)}>
                                            {r.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setRoleModalOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={roleForm.processing} data-testid="submit-create-role-btn">
                                {t('orgs.createRole')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Create Permission Scheme Modal */}
            <Dialog open={schemeModalOpen} onOpenChange={setSchemeModalOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('orgs.createScheme')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={submitCreateScheme} className="space-y-4">
                        <div className="space-y-1">
                            <Label htmlFor="scheme-name" className="text-xs">
                                {t('common.name')} <span className="text-[var(--danger-fg)]">*</span>
                            </Label>
                            <Input
                                id="scheme-name"
                                value={schemeForm.data.name}
                                onChange={(e) => schemeForm.setData('name', e.target.value)}
                                placeholder={t('ui.permissionSchemeExample')}
                                required
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="scheme-desc" className="text-xs">
                                {t('common.description')}{' '}
                                <span className="font-normal text-[var(--text-muted)]">
                                    ({t('integrations.directory.optionalTag')})
                                </span>
                            </Label>
                            <Input
                                id="scheme-desc"
                                value={schemeForm.data.description}
                                onChange={(e) => schemeForm.setData('description', e.target.value)}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setSchemeModalOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={schemeForm.processing}>
                                {t('orgs.createScheme')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </OrgAdminLayout>
    );
}

function SectionRows({
    section,
    roles,
    canManage,
    hasRolePermission,
    setRolePermissions,
    permissionLabel,
    extraGrantsByPermission,
    formatExtraGrantee,
    removeExtraGrant,
    extraPopoverPerm,
    setExtraPopoverPerm,
    extraType,
    setExtraType,
    extraTargetId,
    setExtraTargetId,
    addExtraGrant,
    groups,
    users,
    t,
}: {
    section: { id: string; label: string; keys: string[] };
    roles: ProjectRole[];
    canManage: boolean;
    hasRolePermission: (roleId: number, permission: string) => boolean;
    setRolePermissions: (roleId: number, perms: string[], enable: boolean) => void;
    permissionLabel: (perm: string) => string;
    extraGrantsByPermission: Map<string, DraftGrant[]>;
    formatExtraGrantee: (g: DraftGrant) => string;
    removeExtraGrant: (g: DraftGrant) => void;
    extraPopoverPerm: string | null;
    setExtraPopoverPerm: (perm: string | null) => void;
    extraType: GranteeType;
    setExtraType: (type: GranteeType) => void;
    extraTargetId: string;
    setExtraTargetId: (id: string) => void;
    addExtraGrant: (perm: string) => void;
    groups: GroupDto[];
    users: UserSummary[];
    t: ReturnType<typeof useTranslation>['t'];
}) {
    return (
        <>
            {/* Group header row with per-column Select-All checkboxes */}
            <tr className="border-t border-[var(--border-default)] bg-[var(--bg-surface)]/70">
                <td className="sticky left-0 z-10 bg-[var(--bg-surface)] px-4 py-2 text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                    {section.label}
                </td>
                {roles.map((role) => {
                    const count = section.keys.filter((k) => hasRolePermission(role.id, k)).length;
                    const all = count === section.keys.length;
                    const some = count > 0 && !all;

                    return (
                        <td key={role.id} className="px-3 py-2 text-center">
                            {canManage && (
                                <Checkbox
                                    checked={all ? true : some ? 'indeterminate' : false}
                                    onCheckedChange={(v) => setRolePermissions(role.id, section.keys, Boolean(v))}
                                    aria-label={`${role.name} — ${section.label}`}
                                />
                            )}
                        </td>
                    );
                })}
                <td className="px-4 py-2" />
            </tr>

            {/* Individual permission rows */}
            {section.keys.map((perm) => {
                const extras = extraGrantsByPermission.get(perm) ?? [];
                return (
                    <tr
                        key={perm}
                        className="border-t border-[var(--border-subtle)] hover:bg-[var(--bg-subtle)]/40 transition-colors"
                    >
                        <td className="sticky left-0 z-10 bg-[var(--bg-elevated)] px-4 py-2.5 font-medium text-[var(--text-primary)]">
                            {permissionLabel(perm)}
                        </td>

                        {roles.map((role) => {
                            const checked = hasRolePermission(role.id, perm);
                            return (
                                <td key={role.id} className="px-3 py-2.5 text-center">
                                    <Checkbox
                                        checked={checked}
                                        disabled={!canManage}
                                        onCheckedChange={(v) => setRolePermissions(role.id, [perm], Boolean(v))}
                                        data-testid={`matrix-${perm}-role-${role.id}`}
                                    />
                                </td>
                            );
                        })}

                        <td className="px-4 py-2">
                            <div className="flex flex-wrap items-center gap-1.5">
                                {extras.map((g) => (
                                    <Badge
                                        key={grantKey(g)}
                                        variant="outline"
                                        className="gap-1 py-0.5 text-[11px] font-normal"
                                    >
                                        <span>{formatExtraGrantee(g)}</span>
                                        {canManage && (
                                            <button
                                                type="button"
                                                aria-label={t('common.remove')}
                                                onClick={() => removeExtraGrant(g)}
                                                className="ml-0.5 text-[var(--danger-fg)] cursor-pointer"
                                            >
                                                ×
                                            </button>
                                        )}
                                    </Badge>
                                ))}

                                {canManage && (
                                    <Popover
                                        open={extraPopoverPerm === perm}
                                        onOpenChange={(open) => {
                                            setExtraPopoverPerm(open ? perm : null);
                                            if (open) {
                                                setExtraType('group');
                                                setExtraTargetId(groups[0]?.id ? String(groups[0].id) : '');
                                            }
                                        }}
                                    >
                                        <PopoverTrigger asChild>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                className="h-6 w-6"
                                                title={t('orgs.addGrant')}
                                            >
                                                <Plus className="h-3.5 w-3.5" />
                                            </Button>
                                        </PopoverTrigger>
                                        <PopoverContent className="w-64 space-y-2.5 p-3" align="end">
                                            <div className="text-xs font-semibold text-[var(--text-primary)]">
                                                {t('orgs.addGrant')}
                                            </div>
                                            <Select
                                                value={extraType}
                                                onValueChange={(val: GranteeType) => {
                                                    setExtraType(val);
                                                    if (val === 'group') {
                                                        setExtraTargetId(String(groups[0]?.id ?? ''));
                                                    } else if (val === 'user') {
                                                        setExtraTargetId(String(users[0]?.id ?? ''));
                                                    } else {
                                                        setExtraTargetId('');
                                                    }
                                                }}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="group">{t('ui.granteeGroup')}</SelectItem>
                                                    <SelectItem value="user">{t('ui.granteeUser')}</SelectItem>
                                                    <SelectItem value="project_lead">
                                                        {t('ui.granteeProjectLead')}
                                                    </SelectItem>
                                                    <SelectItem value="reporter">{t('ui.granteeReporter')}</SelectItem>
                                                    <SelectItem value="assignee">{t('ui.granteeAssignee')}</SelectItem>
                                                    <SelectItem value="any_logged_in">
                                                        {t('ui.granteeAnyLoggedIn')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>

                                            {extraType === 'group' && (
                                                <Select value={extraTargetId} onValueChange={setExtraTargetId}>
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {groups.map((gr) => (
                                                            <SelectItem key={gr.id} value={String(gr.id)}>
                                                                {gr.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            )}

                                            {extraType === 'user' && (
                                                <Select value={extraTargetId} onValueChange={setExtraTargetId}>
                                                    <SelectTrigger className="h-8 text-xs">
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
                                            )}

                                            <div className="flex justify-end">
                                                <Button type="button" size="sm" onClick={() => addExtraGrant(perm)}>
                                                    {t('common.add')}
                                                </Button>
                                            </div>
                                        </PopoverContent>
                                    </Popover>
                                )}
                            </div>
                        </td>
                    </tr>
                );
            })}
        </>
    );
}
