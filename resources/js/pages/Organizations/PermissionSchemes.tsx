import { Head, router, useForm } from '@inertiajs/react';
import { Plus, Shield, Trash2, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import {
    SettingsCard,
    SettingsField,
    SettingsPageHeader,
    SettingsSaveBar,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { cn } from '@/lib/utils';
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

const PERMISSION_GROUPS: { id: 'project' | 'issues' | 'sprints' | 'comments' | 'memory'; keys: string[] }[] = [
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
    {
        id: 'memory',
        keys: ['create_memories', 'edit_memories', 'delete_memories', 'approve_memories'],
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
    const [deleteTarget, setDeleteTarget] = useState<{ title: string; url: string } | null>(null);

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

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(deleteTarget.url);
        setDeleteTarget(null);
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
            <SettingsPageHeader
                icon={Shield}
                title={t('orgs.schemesTitle')}
                subtitle={`${organization.name} · ${t('orgs.schemesSubtitle')}`}
                actions={
                    canManage && (
                        <>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => setRoleModalOpen(true)}
                                data-testid="open-create-role-btn"
                            >
                                <Plus className="h-3.5 w-3.5" />
                                {t('orgs.createRole')}
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                onClick={() => setSchemeModalOpen(true)}
                                data-testid="open-create-scheme-btn"
                            >
                                <Plus className="h-3.5 w-3.5" />
                                {t('orgs.createScheme')}
                            </Button>
                        </>
                    )
                }
            />

            <div className="space-y-6">
                {schemes.length > 1 && (
                    <div className="flex w-fit max-w-full flex-wrap gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-1">
                        {schemes.map((scheme) => {
                            const selected = activeScheme?.id === scheme.id;
                            return (
                                <button
                                    key={scheme.id}
                                    type="button"
                                    aria-pressed={selected}
                                    onClick={() => setActiveSchemeId(scheme.id)}
                                    className={cn(
                                        'min-w-0 cursor-pointer rounded-sm px-3 py-1.5 text-left text-[13px] font-medium wrap-anywhere transition-colors focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none',
                                        selected
                                            ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]',
                                    )}
                                >
                                    {scheme.name}
                                </button>
                            );
                        })}
                    </div>
                )}

                {activeScheme && (
                    // `overflow-clip` keeps the rounded corners without stopping the save bar from sticking to the page.
                    <SettingsCard
                        className="overflow-clip"
                        title={activeScheme.name}
                        badges={activeScheme.is_default && <Badge variant="primary">{t('ui.defaultLabel')}</Badge>}
                        description={activeScheme.description}
                        action={
                            canManage &&
                            !activeScheme.is_default && (
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="ghost"
                                    aria-label={t('ui.deleteScheme')}
                                    title={t('ui.deleteScheme')}
                                    className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                    onClick={() =>
                                        setDeleteTarget({
                                            title: `${t('ui.deleteScheme')}: ${activeScheme.name}`,
                                            url: `/organizations/permission-schemes/${activeScheme.id}`,
                                        })
                                    }
                                >
                                    <Trash2 className="h-4 w-4" />
                                </Button>
                            )
                        }
                    >
                        <SettingsTable className="[&_td]:py-2">
                            <table>
                                <thead>
                                    <tr>
                                        <th className="sticky left-0 z-10 min-w-40 bg-[var(--bg-surface)] sm:min-w-60">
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
                                                <th key={role.id} className="min-w-28 text-center">
                                                    <div className="flex flex-col items-center gap-1.5">
                                                        <div className="flex items-center gap-0.5">
                                                            <span>{role.name}</span>
                                                            {canManage && !role.is_system && (
                                                                <button
                                                                    type="button"
                                                                    aria-label={t('ui.deleteRole')}
                                                                    title={t('ui.deleteRole')}
                                                                    onClick={() =>
                                                                        setDeleteTarget({
                                                                            title: `${t('ui.deleteRole')}: ${role.name}`,
                                                                            url: `/organizations/project-roles/${role.id}`,
                                                                        })
                                                                    }
                                                                    className="inline-flex size-6 cursor-pointer items-center justify-center rounded hover:text-[var(--danger-fg)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                                                                >
                                                                    <Trash2 className="size-3" />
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
                                                                    setRolePermissions(role.id, permissions, Boolean(v))
                                                                }
                                                                aria-label={`${role.name} — select all`}
                                                            />
                                                        )}
                                                    </div>
                                                </th>
                                            );
                                        })}
                                        <th className="min-w-52">{t('orgs.matrixOtherGrants')}</th>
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
                        </SettingsTable>

                        {canManage && (
                            <div
                                className={cn(diffSummary.hasChanges && 'sticky bottom-0 z-20')}
                                data-testid={diffSummary.hasChanges ? 'matrix-unsaved-bar' : undefined}
                            >
                                <SettingsSaveBar
                                    dirty={diffSummary.hasChanges}
                                    processing={savingMatrix}
                                    onDiscard={discardMatrix}
                                    onSave={saveMatrix}
                                    data-testid="save-permission-matrix-btn"
                                >
                                    {diffSummary.hasChanges && (
                                        <span className="text-xs text-[var(--text-muted)]">
                                            {t('orgs.matrixUnsavedCount', {
                                                added: String(diffSummary.added),
                                                removed: String(diffSummary.removed),
                                            })}
                                        </span>
                                    )}
                                </SettingsSaveBar>
                            </div>
                        )}
                    </SettingsCard>
                )}
            </div>

            <Dialog open={roleModalOpen} onOpenChange={setRoleModalOpen}>
                <DialogContent
                    className="max-w-md"
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('orgs.createRole')}</DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submitCreateRole} className="space-y-4">
                        <SettingsField id="role-name" label={t('common.name')} error={roleForm.errors.name}>
                            <Input
                                id="role-name"
                                value={roleForm.data.name}
                                onChange={(e) => roleForm.setData('name', e.target.value)}
                                placeholder="Tester, QA Lead, Client..."
                                required
                                data-testid="create-role-name-input"
                            />
                        </SettingsField>

                        <SettingsField
                            id="role-copy-from"
                            label={`${t('orgs.copyPermissionsFrom')} (${t('integrations.directory.optionalTag')})`}
                        >
                            <Select
                                value={roleForm.data.copy_from_role_id}
                                onValueChange={(v) => roleForm.setData('copy_from_role_id', v)}
                            >
                                <SelectTrigger id="role-copy-from" data-testid="copy-role-select">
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
                        </SettingsField>

                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setRoleModalOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={roleForm.processing} data-testid="submit-create-role-btn">
                                {t('orgs.createRole')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={schemeModalOpen} onOpenChange={setSchemeModalOpen}>
                <DialogContent
                    className="max-w-md"
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('orgs.createScheme')}</DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submitCreateScheme} className="space-y-4">
                        <SettingsField id="scheme-name" label={t('common.name')} error={schemeForm.errors.name}>
                            <Input
                                id="scheme-name"
                                value={schemeForm.data.name}
                                onChange={(e) => schemeForm.setData('name', e.target.value)}
                                placeholder={t('ui.permissionSchemeExample')}
                                required
                            />
                        </SettingsField>
                        <SettingsField
                            id="scheme-desc"
                            label={`${t('common.description')} (${t('integrations.directory.optionalTag')})`}
                            error={schemeForm.errors.description}
                        >
                            <Input
                                id="scheme-desc"
                                value={schemeForm.data.description}
                                onChange={(e) => schemeForm.setData('description', e.target.value)}
                            />
                        </SettingsField>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setSchemeModalOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={schemeForm.processing}>
                                {t('orgs.createScheme')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <ConfirmDialog
                open={deleteTarget !== null}
                onOpenChange={(open) => !open && setDeleteTarget(null)}
                title={deleteTarget?.title ?? ''}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={confirmDelete}
            />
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
            <tr className="bg-[var(--bg-surface)]">
                <td className="sticky left-0 z-10 bg-[var(--bg-surface)] text-xs font-semibold text-[var(--text-secondary)]">
                    {section.label}
                </td>
                {roles.map((role) => {
                    const count = section.keys.filter((k) => hasRolePermission(role.id, k)).length;
                    const all = count === section.keys.length;
                    const some = count > 0 && !all;

                    return (
                        <td key={role.id} className="text-center">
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
                <td />
            </tr>

            {/* Individual permission rows */}
            {section.keys.map((perm) => {
                const extras = extraGrantsByPermission.get(perm) ?? [];
                return (
                    <tr key={perm} className="group">
                        <td className="sticky left-0 z-10 bg-[var(--bg-elevated)] text-[13px] text-[var(--text-primary)] group-hover:bg-[var(--bg-surface)]">
                            {permissionLabel(perm)}
                        </td>

                        {roles.map((role) => {
                            const checked = hasRolePermission(role.id, perm);
                            return (
                                <td key={role.id} className="text-center">
                                    <Checkbox
                                        checked={checked}
                                        disabled={!canManage}
                                        aria-label={`${role.name} — ${permissionLabel(perm)}`}
                                        onCheckedChange={(v) => setRolePermissions(role.id, [perm], Boolean(v))}
                                        data-testid={`matrix-${perm}-role-${role.id}`}
                                    />
                                </td>
                            );
                        })}

                        <td>
                            <div className="flex flex-wrap items-center gap-1.5">
                                {extras.map((g) => (
                                    <Badge key={grantKey(g)} variant="outline" className="py-0.5 font-normal">
                                        <span>{formatExtraGrantee(g)}</span>
                                        {canManage && (
                                            <button
                                                type="button"
                                                aria-label={t('common.remove')}
                                                onClick={() => removeExtraGrant(g)}
                                                className="-mr-1.5 inline-flex size-6 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:text-[var(--danger-fg)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                                            >
                                                <X className="size-3" />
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
                                                className="size-7"
                                                title={t('orgs.addGrant')}
                                                aria-label={`${t('orgs.addGrant')}: ${permissionLabel(perm)}`}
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
