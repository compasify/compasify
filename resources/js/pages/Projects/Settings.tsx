import { Head, router, useForm } from '@inertiajs/react';
import { Archive, ArchiveRestore, BookmarkPlus, Plus, Shield, Tag, Trash2, UserPlus } from 'lucide-react';
import { useState } from 'react';
import { IssueTypeIcon, ProjectAvatar } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { WorkflowSchemeDto } from '@/types/board';
import type { IssueTypeDto } from '@/types/issue';
import type { FieldScreenSchemeDto, IssueSecuritySchemeDto } from '@/types/m3';
import type {
    GroupDto,
    NotificationSchemeDto,
    PermissionSchemeDto,
    Project,
    ProjectCategory,
    ProjectRole,
    RoleAssignmentDto,
} from '@/types/org';

export default function ProjectSettings({
    project,
    schemes,
    categories,
    notificationSchemes,
    workflowSchemes = [],
    fieldScreenSchemes = [],
    issueSecuritySchemes = [],
    issueTypes,
    roles,
    groups,
    users,
    roleAssignments,
    canAdminister,
    grantedPermissions,
}: {
    project: Project;
    schemes: PermissionSchemeDto[];
    categories: ProjectCategory[];
    notificationSchemes: NotificationSchemeDto[];
    workflowSchemes?: WorkflowSchemeDto[];
    fieldScreenSchemes?: FieldScreenSchemeDto[];
    issueSecuritySchemes?: IssueSecuritySchemeDto[];
    issueTypes: IssueTypeDto[];
    roles: ProjectRole[];
    groups: GroupDto[];
    users: UserSummary[];
    roleAssignments: RoleAssignmentDto[];
    canAdminister: boolean;
    grantedPermissions: string[];
}) {
    const { t } = useTranslation();

    const settingsForm = useForm({
        name: project.name,
        description: project.description ?? '',
        lead_id: project.lead_id ? String(project.lead_id) : '__none__',
        default_assignee: project.default_assignee,
        permission_scheme_id: String(project.permission_scheme_id),
        category_id: project.category_id ? String(project.category_id) : 'none',
        notification_scheme_id: project.notification_scheme_id ? String(project.notification_scheme_id) : 'none',
        workflow_scheme_id: project.workflow_scheme_id ? String(project.workflow_scheme_id) : 'none',
        field_screen_scheme_id: project.field_screen_scheme_id ? String(project.field_screen_scheme_id) : 'none',
        issue_security_scheme_id: project.issue_security_scheme_id ? String(project.issue_security_scheme_id) : 'none',
    });

    const roleForm = useForm({
        project_role_id: roles[0]?.id ? String(roles[0].id) : '',
        subject_type: 'user' as 'user' | 'group',
        subject_id: users[0]?.id ? String(users[0].id) : '',
    });

    const [catName, setCatName] = useState('');
    const [typeName, setTypeName] = useState('');
    const [typeLevel, setTypeLevel] = useState('1');
    const [saveTemplateOpen, setSaveTemplateOpen] = useState(false);

    const templateForm = useForm({
        name: t('m5Extra.projectTemplateDefault', { name: project.name }),
        description: project.description ?? '',
        category: 'custom',
    });

    const submitSaveTemplate = (e: React.FormEvent) => {
        e.preventDefault();
        templateForm.post(`/projects/${project.id}/templates`, {
            preserveScroll: true,
            onSuccess: () => setSaveTemplateOpen(false),
        });
    };

    const submitSettings = (e: React.FormEvent) => {
        e.preventDefault();
        settingsForm.transform((data) => ({
            ...data,
            lead_id: data.lead_id && data.lead_id !== '__none__' ? Number(data.lead_id) : null,
            permission_scheme_id: Number(data.permission_scheme_id),
            category_id: data.category_id !== 'none' ? Number(data.category_id) : null,
            notification_scheme_id: data.notification_scheme_id !== 'none' ? Number(data.notification_scheme_id) : null,
            workflow_scheme_id: data.workflow_scheme_id !== 'none' ? Number(data.workflow_scheme_id) : null,
            field_screen_scheme_id: data.field_screen_scheme_id !== 'none' ? Number(data.field_screen_scheme_id) : null,
            issue_security_scheme_id:
                data.issue_security_scheme_id !== 'none' ? Number(data.issue_security_scheme_id) : null,
        }));
        settingsForm.patch(`/projects/${project.id}/settings`);
    };

    const submitRole = (e: React.FormEvent) => {
        e.preventDefault();
        if (!roleForm.data.project_role_id || !roleForm.data.subject_id) return;
        router.post(`/projects/${project.id}/roles`, {
            project_role_id: Number(roleForm.data.project_role_id),
            subject_type: roleForm.data.subject_type,
            subject_id: Number(roleForm.data.subject_id),
        });
    };

    const toggleArchive = () => {
        if (project.archived_at) {
            router.delete(`/projects/${project.id}/archive`, { preserveScroll: true });
        } else {
            router.post(`/projects/${project.id}/archive`, {}, { preserveScroll: true });
        }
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
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('projects.settingsTitle')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex items-center gap-3">
                        <ProjectAvatar
                            projectKey={project.key}
                            name={project.name}
                            color={project.avatar_color}
                            size="lg"
                        />
                        <div>
                            <div className="flex items-center gap-2">
                                <h1 className="text-2xl font-bold tracking-tight">{t('projects.settingsTitle')}</h1>
                                {project.archived_at && <Badge variant="warning">{t('projects.archivedBadge')}</Badge>}
                            </div>
                            <p className="text-sm text-[var(--text-muted)]">
                                {project.name} ({project.key})
                            </p>
                        </div>
                    </div>
                    {canAdminister && (
                        <div className="flex flex-wrap items-center gap-2">
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={() => setSaveTemplateOpen(true)}
                                data-testid="save-as-template-btn"
                                className="gap-1.5"
                            >
                                <BookmarkPlus className="h-4 w-4" />
                                <span>{t('templates.saveAsTemplate')}</span>
                            </Button>
                            <Button
                                type="button"
                                variant={project.archived_at ? 'outline' : 'secondary'}
                                size="sm"
                                onClick={toggleArchive}
                                data-testid="archive-project-btn"
                                className="gap-1.5"
                            >
                                {project.archived_at ? (
                                    <>
                                        <ArchiveRestore className="h-4 w-4" />
                                        <span>{t('projects.restoreProject')}</span>
                                    </>
                                ) : (
                                    <>
                                        <Archive className="h-4 w-4" />
                                        <span>{t('projects.archiveProject')}</span>
                                    </>
                                )}
                            </Button>
                        </div>
                    )}
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle>{project.name}</CardTitle>
                        <CardDescription>
                            <Badge variant="primary">{project.template}</Badge>
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <form onSubmit={submitSettings} className="space-y-4">
                            <div className="grid gap-4 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label htmlFor="ps-name">{t('projects.nameLabel')}</Label>
                                    <Input
                                        id="ps-name"
                                        disabled={!canAdminister}
                                        value={settingsForm.data.name}
                                        onChange={(e) => settingsForm.setData('name', e.target.value)}
                                        required
                                    />
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.leadLabel')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.lead_id || '__none__'}
                                        onValueChange={(val) => settingsForm.setData('lead_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue placeholder={t('projects.unassigned')} />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__none__">{t('projects.unassigned')}</SelectItem>
                                            {users.map((u) => (
                                                <SelectItem key={u.id} value={String(u.id)}>
                                                    {u.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.defaultAssigneeLabel')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.default_assignee}
                                        onValueChange={(val: 'unassigned' | 'project_lead') =>
                                            settingsForm.setData('default_assignee', val)
                                        }
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="unassigned">{t('projects.unassigned')}</SelectItem>
                                            <SelectItem value="project_lead">{t('projects.projectLead')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.categoryLabel')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.category_id}
                                        onValueChange={(val) => settingsForm.setData('category_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('projects.noCategory')}</SelectItem>
                                            {categories.map((c) => (
                                                <SelectItem key={c.id} value={String(c.id)}>
                                                    {c.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.permissionSchemeLabel')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.permission_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('permission_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {schemes.map((s) => (
                                                <SelectItem key={s.id} value={String(s.id)}>
                                                    {s.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.notificationSchemeLabel')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.notification_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('notification_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {notificationSchemes.map((ns) => (
                                                <SelectItem key={ns.id} value={String(ns.id)}>
                                                    {ns.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('m2.workflows.schemeLabel')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.workflow_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('workflow_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {workflowSchemes.map((ws) => (
                                                <SelectItem key={ws.id} value={String(ws.id)}>
                                                    {ws.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('nav.fieldScreens')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.field_screen_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('field_screen_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {fieldScreenSchemes.map((fs) => (
                                                <SelectItem key={fs.id} value={String(fs.id)}>
                                                    {fs.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('nav.securitySchemes')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.issue_security_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('issue_security_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {issueSecuritySchemes.map((ss) => (
                                                <SelectItem key={ss.id} value={String(ss.id)}>
                                                    {ss.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            <div className="space-y-1">
                                <Label htmlFor="ps-desc">{t('projects.descriptionLabel')}</Label>
                                <Textarea
                                    id="ps-desc"
                                    disabled={!canAdminister}
                                    value={settingsForm.data.description}
                                    onChange={(e) => settingsForm.setData('description', e.target.value)}
                                    rows={2}
                                />
                            </div>

                            {canAdminister && (
                                <Button type="submit" disabled={settingsForm.processing}>
                                    {settingsForm.processing ? t('common.saving') : t('common.save')}
                                </Button>
                            )}
                        </form>
                    </CardContent>
                </Card>

                <div className="grid gap-6 md:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Tag className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.categoriesTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {canAdminister && (
                                <form onSubmit={addCategory} className="flex gap-2">
                                    <Input
                                        value={catName}
                                        onChange={(e) => setCatName(e.target.value)}
                                        placeholder={t('projects.categoryNamePlaceholder')}
                                        className="h-8 text-xs"
                                    />
                                    <Button type="submit" size="sm" className="h-8 text-xs">
                                        <Plus className="h-3.5 w-3.5" />
                                        <span>{t('common.add')}</span>
                                    </Button>
                                </form>
                            )}
                            <div className="flex flex-wrap gap-1.5">
                                {categories.map((c) => (
                                    <Badge key={c.id} variant="outline" className="gap-1.5 py-1">
                                        <span>{c.name}</span>
                                        {canAdminister && (
                                            <button
                                                type="button"
                                                aria-label={t('m5Extra.removeCategory')}
                                                title={t('m5Extra.removeCategory')}
                                                onClick={() =>
                                                    router.delete(`/organizations/project-categories/${c.id}`)
                                                }
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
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
                            <CardTitle className="text-base">{t('projects.issueTypesTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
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
                                            <SelectItem value="2">{t('projects.epicLevel')}</SelectItem>
                                            <SelectItem value="1">{t('projects.standardLevel')}</SelectItem>
                                            <SelectItem value="0">{t('projects.subtaskLevel')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                    <Button type="submit" size="sm" className="h-8 text-xs">
                                        {t('common.add')}
                                    </Button>
                                </form>
                            )}
                            <div className="flex flex-wrap gap-1.5">
                                {issueTypes.map((it) => (
                                    <Badge key={it.id} variant="outline" className="gap-1.5 py-1">
                                        <IssueTypeIcon slug={it.slug} icon={it.icon} color={it.color} size={13} />
                                        <span>{it.name}</span>
                                        {canAdminister && !it.is_system && (
                                            <button
                                                type="button"
                                                aria-label={t('m5Extra.removeIssueType')}
                                                title={t('m5Extra.removeIssueType')}
                                                onClick={() => router.delete(`/organizations/issue-types/${it.id}`)}
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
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

                <Card>
                    <CardHeader>
                        <CardTitle>{t('projects.accessRolesTitle')}</CardTitle>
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
                                    <UserPlus className="h-4 w-4" />
                                    <span>{t('projects.assignRole')}</span>
                                </Button>
                            </form>
                        )}

                        {roleAssignments.length === 0 ? (
                            <p className="text-sm text-[var(--text-muted)]">{t('projects.noAssignments')}</p>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)]">
                                {roleAssignments.map((a) => (
                                    <div key={a.id} className="flex items-center justify-between py-2.5 text-sm">
                                        <div className="flex items-center gap-2.5">
                                            <Badge variant="primary">{a.role_name}</Badge>
                                            <Badge variant="outline">{a.subject_type}</Badge>
                                            <span>{a.subject_label}</span>
                                        </div>
                                        {canAdminister && (
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('m5Extra.removeRoleAssignment')}
                                                title={t('m5Extra.removeRoleAssignment')}
                                                onClick={() =>
                                                    router.delete(`/projects/${project.id}/roles`, {
                                                        data: { assignment_id: a.id },
                                                    })
                                                }
                                            >
                                                <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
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
                            <Shield className="h-4 w-4 text-[var(--accent-fg)]" />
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

            <Dialog open={saveTemplateOpen} onOpenChange={setSaveTemplateOpen}>
                <DialogContent data-testid="save-template-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('templates.saveTemplateTitle')}</DialogTitle>
                        <DialogDescription>{t('templates.saveTemplateSubtitle')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitSaveTemplate} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label htmlFor="tpl-name">{t('templates.templateNameLabel')}</Label>
                            <Input
                                id="tpl-name"
                                data-testid="save-template-name-input"
                                value={templateForm.data.name}
                                onChange={(e) => templateForm.setData('name', e.target.value)}
                                required
                            />
                            {templateForm.errors.name && (
                                <p className="text-xs text-[var(--danger-fg)]">{templateForm.errors.name}</p>
                            )}
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="tpl-cat">{t('templates.templateCategoryLabel')}</Label>
                            <Select
                                value={templateForm.data.category}
                                onValueChange={(v) => templateForm.setData('category', v)}
                            >
                                <SelectTrigger id="tpl-cat">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="custom">{t('templates.categories.custom')}</SelectItem>
                                    <SelectItem value="software">{t('templates.categories.software')}</SelectItem>
                                    <SelectItem value="work_management">
                                        {t('templates.categories.work_management')}
                                    </SelectItem>
                                    <SelectItem value="product_design">
                                        {t('templates.categories.product_design')}
                                    </SelectItem>
                                    <SelectItem value="it_ops">{t('templates.categories.it_ops')}</SelectItem>
                                    <SelectItem value="marketing_hr">
                                        {t('templates.categories.marketing_hr')}
                                    </SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="tpl-desc">{t('templates.templateDescLabel')}</Label>
                            <Textarea
                                id="tpl-desc"
                                value={templateForm.data.description}
                                onChange={(e) => templateForm.setData('description', e.target.value)}
                                rows={3}
                            />
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setSaveTemplateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={templateForm.processing} data-testid="save-template-submit">
                                {templateForm.processing ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
