import { router, useForm } from '@inertiajs/react';
import { Plus, Shield, Tag, Trash2, UserPlus, Users } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';
import type { IssueTypeDto } from '@/types/issue';
import type { GroupDto, Project, ProjectCategory, ProjectRole, RoleAssignmentDto } from '@/types/org';

export function IssueTypesAndCategoriesSection({
    project,
    categories,
    issueTypes,
    canAdminister,
}: {
    project: Project;
    categories: ProjectCategory[];
    issueTypes: IssueTypeDto[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const [catName, setCatName] = useState('');
    const [typeName, setTypeName] = useState('');
    const [typeLevel, setTypeLevel] = useState('1');

    const scopedIssueTypeIds = project.issue_type_ids?.length ? project.issue_type_ids : null;
    const projectUsesType = (id: number) => !scopedIssueTypeIds || scopedIssueTypeIds.includes(id);

    const toggleProjectIssueType = (id: number) => {
        const current = scopedIssueTypeIds ?? issueTypes.map((it) => it.id);
        const next = current.includes(id) ? current.filter((x) => x !== id) : [...current, id];
        router.patch(
            `/projects/${project.id}/settings`,
            { issue_type_ids: next },
            {
                preserveScroll: true,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    if (typeof first === 'string') toast.error(first);
                },
            },
        );
    };

    const addCategory = (e: React.FormEvent) => {
        e.preventDefault();
        if (!catName.trim()) return;
        router.post(
            '/organizations/project-categories',
            { name: catName.trim() },
            { preserveScroll: true, onSuccess: () => setCatName('') },
        );
    };

    const addIssueType = (e: React.FormEvent) => {
        e.preventDefault();
        if (!typeName.trim()) return;
        const level = Number(typeLevel);
        router.post(
            '/organizations/issue-types',
            {
                name: typeName.trim(),
                hierarchy_level: level,
                is_subtask: level === 0,
            },
            { preserveScroll: true, onSuccess: () => setTypeName('') },
        );
    };

    return (
        <div className="grid gap-6 lg:grid-cols-2">
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Tag className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('projects.issueTypesTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('projects.issueTypesScopeHint')}</CardDescription>
                </CardHeader>
                <CardContent className="space-y-4">
                    {canAdminister && (
                        <form onSubmit={addIssueType} className="flex flex-wrap gap-2">
                            <Input
                                value={typeName}
                                onChange={(e) => setTypeName(e.target.value)}
                                placeholder={t('projects.issueTypeNamePlaceholder')}
                                className="h-8 flex-1 text-xs"
                            />
                            <Select value={typeLevel} onValueChange={setTypeLevel}>
                                <SelectTrigger className="h-8 w-36 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="5">L5 · Initiative</SelectItem>
                                    <SelectItem value="4">L4 · Theme</SelectItem>
                                    <SelectItem value="3">L3 · Feature</SelectItem>
                                    <SelectItem value="2">{t('projects.epicLevel')}</SelectItem>
                                    <SelectItem value="1">{t('projects.standardLevel')}</SelectItem>
                                    <SelectItem value="0">{t('projects.subtaskLevel')}</SelectItem>
                                </SelectContent>
                            </Select>
                            <Button type="submit" size="sm" className="h-8 text-xs">
                                <Plus className="size-3.5" />
                                <span>{t('common.add')}</span>
                            </Button>
                        </form>
                    )}

                    <div className="flex flex-wrap gap-2">
                        {issueTypes.map((it) => (
                            <Badge
                                key={it.id}
                                variant="outline"
                                className={`gap-1.5 py-1.5 ${projectUsesType(it.id) ? '' : 'opacity-50'}`}
                            >
                                {canAdminister ? (
                                    <input
                                        type="checkbox"
                                        className="h-3.5 w-3.5 cursor-pointer accent-[var(--accent-fg)]"
                                        checked={projectUsesType(it.id)}
                                        onChange={() => toggleProjectIssueType(it.id)}
                                        aria-label={t('projects.useIssueTypeInProject', { name: it.name })}
                                        data-testid={`project-issue-type-${it.slug}`}
                                    />
                                ) : null}
                                <IssueTypeIcon slug={it.slug} icon={it.icon} color={it.color} size={13} />
                                <span>{it.name}</span>
                                {canAdminister && !it.is_system && (
                                    <button
                                        type="button"
                                        aria-label={t('ui.removeIssueType')}
                                        title={t('ui.removeIssueType')}
                                        onClick={() => router.delete(`/organizations/issue-types/${it.id}`)}
                                        className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                    >
                                        ×
                                    </button>
                                )}
                            </Badge>
                        ))}
                    </div>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Tag className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('projects.categoriesTitle')}</span>
                    </CardTitle>
                </CardHeader>
                <CardContent className="space-y-4">
                    {canAdminister && (
                        <form onSubmit={addCategory} className="flex gap-2">
                            <Input
                                value={catName}
                                onChange={(e) => setCatName(e.target.value)}
                                placeholder={t('projects.categoryNamePlaceholder')}
                                className="h-8 text-xs"
                            />
                            <Button type="submit" size="sm" className="h-8 text-xs">
                                <Plus className="size-3.5" />
                                <span>{t('common.add')}</span>
                            </Button>
                        </form>
                    )}

                    <div className="flex flex-wrap gap-2">
                        {categories.map((c) => (
                            <Badge key={c.id} variant="outline" className="gap-1.5 py-1.5">
                                <span>{c.name}</span>
                                {canAdminister && (
                                    <button
                                        type="button"
                                        aria-label={t('ui.removeCategory')}
                                        title={t('ui.removeCategory')}
                                        onClick={() => router.delete(`/organizations/project-categories/${c.id}`)}
                                        className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                    >
                                        ×
                                    </button>
                                )}
                            </Badge>
                        ))}
                    </div>
                </CardContent>
            </Card>
        </div>
    );
}

export function AccessAndPermissionsSection({
    project,
    roles,
    groups,
    users,
    roleAssignments,
    grantedPermissions,
    canAdminister,
}: {
    project: Project;
    roles: ProjectRole[];
    groups: GroupDto[];
    users: UserSummary[];
    roleAssignments: RoleAssignmentDto[];
    grantedPermissions: string[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();

    const roleForm = useForm({
        project_role_id: roles[0]?.id ? String(roles[0].id) : '',
        subject_type: 'user' as 'user' | 'group',
        subject_id: users[0]?.id ? String(users[0].id) : '',
    });

    const submitRole = (e: React.FormEvent) => {
        e.preventDefault();
        if (!roleForm.data.project_role_id || !roleForm.data.subject_id) return;
        router.post(
            `/projects/${project.id}/roles`,
            {
                project_role_id: Number(roleForm.data.project_role_id),
                subject_type: roleForm.data.subject_type,
                subject_id: Number(roleForm.data.subject_id),
            },
            { preserveScroll: true },
        );
    };

    return (
        <div className="space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Users className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('projects.accessRolesTitle')}</span>
                    </CardTitle>
                </CardHeader>
                <CardContent className="space-y-4">
                    {canAdminister && (
                        <form onSubmit={submitRole} className="grid gap-2.5 sm:grid-cols-4">
                            <Select
                                value={roleForm.data.project_role_id}
                                onValueChange={(val) => roleForm.setData('project_role_id', val)}
                            >
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {roles.map((r) => (
                                        <SelectItem key={r.id} value={String(r.id)}>
                                            {r.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>

                            <Select
                                value={roleForm.data.subject_type}
                                onValueChange={(val: 'user' | 'group') => {
                                    const defaultId =
                                        val === 'user'
                                            ? users[0]?.id
                                                ? String(users[0].id)
                                                : ''
                                            : groups[0]?.id
                                              ? String(groups[0].id)
                                              : '';
                                    roleForm.setData((prev) => ({
                                        ...prev,
                                        subject_type: val,
                                        subject_id: defaultId,
                                    }));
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

                            <Select
                                value={roleForm.data.subject_id}
                                onValueChange={(val) => roleForm.setData('subject_id', val)}
                            >
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {roleForm.data.subject_type === 'user'
                                        ? users.map((u) => (
                                              <SelectItem key={u.id} value={String(u.id)}>
                                                  {u.name}
                                              </SelectItem>
                                          ))
                                        : groups.map((g) => (
                                              <SelectItem key={g.id} value={String(g.id)}>
                                                  {g.name}
                                              </SelectItem>
                                          ))}
                                </SelectContent>
                            </Select>

                            <Button type="submit" size="sm">
                                <UserPlus className="size-4" />
                                <span>{t('projects.assignRole')}</span>
                            </Button>
                        </form>
                    )}

                    {roleAssignments.length === 0 ? (
                        <p className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] py-6 text-center text-sm text-[var(--text-muted)]">
                            {t('projects.noAssignments')}
                        </p>
                    ) : (
                        <div className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-subtle)]">
                            {roleAssignments.map((a) => (
                                <div key={a.id} className="flex items-center justify-between px-4 py-2.5 text-sm">
                                    <div className="flex flex-wrap items-center gap-2.5">
                                        <Badge variant="primary">{a.role_name}</Badge>
                                        <Badge variant="outline">{a.subject_type}</Badge>
                                        <span className="font-medium text-[var(--text-primary)]">
                                            {a.subject_label}
                                        </span>
                                    </div>
                                    {canAdminister && (
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            aria-label={t('ui.removeRoleAssignment')}
                                            title={t('ui.removeRoleAssignment')}
                                            onClick={() =>
                                                router.delete(`/projects/${project.id}/roles`, {
                                                    data: { assignment_id: a.id },
                                                    preserveScroll: true,
                                                })
                                            }
                                        >
                                            <Trash2 className="size-4 text-[var(--danger-fg)]" />
                                        </Button>
                                    )}
                                </div>
                            ))}
                        </div>
                    )}
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Shield className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('projects.effectivePermissions')}</span>
                    </CardTitle>
                </CardHeader>
                <CardContent className="flex flex-wrap gap-1.5">
                    {grantedPermissions.map((perm) => (
                        <Badge key={perm} variant="success" className="font-mono text-[11px]">
                            {perm}
                        </Badge>
                    ))}
                </CardContent>
            </Card>
        </div>
    );
}
