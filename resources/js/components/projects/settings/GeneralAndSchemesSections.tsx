import { useForm } from '@inertiajs/react';
import { Lock, Settings, Shield } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';
import type { WorkflowSchemeDto } from '@/types/board';
import type { NotificationSchemeDto, PermissionSchemeDto, Project, ProjectCategory } from '@/types/org';
import type { FieldScreenSchemeDto, IssueSecuritySchemeDto } from '@/types/search';

export function GeneralSettingsSection({
    project,
    users,
    categories,
    canAdminister,
}: {
    project: Project;
    users: UserSummary[];
    categories: ProjectCategory[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();

    const initial = {
        name: project.name,
        description: project.description ?? '',
        lead_id: project.lead_id ? String(project.lead_id) : '__none__',
        default_assignee: project.default_assignee,
        category_id: project.category_id ? String(project.category_id) : 'none',
    };

    const form = useForm(initial);

    const isDirty =
        form.data.name !== initial.name ||
        form.data.description !== initial.description ||
        form.data.lead_id !== initial.lead_id ||
        form.data.default_assignee !== initial.default_assignee ||
        form.data.category_id !== initial.category_id;

    function submit(e: React.FormEvent) {
        e.preventDefault();
        form.transform((data) => ({
            ...data,
            lead_id: data.lead_id && data.lead_id !== '__none__' ? Number(data.lead_id) : null,
            category_id: data.category_id !== 'none' ? Number(data.category_id) : null,
        }));
        form.patch(`/projects/${project.id}/settings`, { preserveScroll: true });
    }

    return (
        <form onSubmit={submit} className="space-y-6">
            <Card>
                <CardHeader>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Settings className="size-4 text-[var(--accent-fg)]" />
                            <span>{project.name}</span>
                        </CardTitle>
                        <div className="flex items-center gap-1.5">
                            <Badge variant="outline" className="font-mono text-[11px]">
                                {project.key}
                            </Badge>
                            <Badge variant="primary" className="capitalize">
                                {project.template}
                            </Badge>
                        </div>
                    </div>
                    <CardDescription>{t('projects.settingsHeaders.generalSubtitle')}</CardDescription>
                </CardHeader>

                <CardContent className="space-y-4">
                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label htmlFor="ps-name" className="text-xs">
                                {t('projects.nameLabel')}
                            </Label>
                            <Input
                                id="ps-name"
                                disabled={!canAdminister}
                                value={form.data.name}
                                onChange={(e) => form.setData('name', e.target.value)}
                                required
                            />
                        </div>

                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.leadLabel')}</Label>
                            <Select
                                disabled={!canAdminister}
                                value={form.data.lead_id || '__none__'}
                                onValueChange={(val) => form.setData('lead_id', val)}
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

                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.defaultAssigneeLabel')}</Label>
                            <Select
                                disabled={!canAdminister}
                                value={form.data.default_assignee}
                                onValueChange={(val: 'unassigned' | 'project_lead') =>
                                    form.setData('default_assignee', val)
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

                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.categoryLabel')}</Label>
                            <Select
                                disabled={!canAdminister}
                                value={form.data.category_id}
                                onValueChange={(val) => form.setData('category_id', val)}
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
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor="ps-desc" className="text-xs">
                            {t('projects.descriptionLabel')}
                        </Label>
                        <Textarea
                            id="ps-desc"
                            disabled={!canAdminister}
                            value={form.data.description}
                            onChange={(e) => form.setData('description', e.target.value)}
                            rows={3}
                        />
                    </div>

                    {Object.values(form.errors).map((error, index) => (
                        <p key={index} role="alert" className="text-xs text-[var(--danger-fg)]">
                            {error}
                        </p>
                    ))}
                </CardContent>

                {canAdminister && (
                    <div className="flex flex-wrap items-center justify-between gap-3 rounded-b-lg border-t border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-5 py-3">
                        <span className="text-xs text-[var(--text-muted)]">
                            {isDirty ? t('systemSettings.actions.unsavedHint') : '\u00A0'}
                        </span>
                        <div className="flex items-center gap-2">
                            {isDirty && (
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => form.setData(initial)}
                                    disabled={form.processing}
                                >
                                    {t('systemSettings.actions.discard')}
                                </Button>
                            )}
                            <Button type="submit" size="sm" disabled={form.processing || !isDirty}>
                                {form.processing ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </div>
                )}
            </Card>
        </form>
    );
}

export function SchemesSettingsSection({
    project,
    schemes,
    notificationSchemes,
    workflowSchemes,
    fieldScreenSchemes,
    issueSecuritySchemes,
    canManageSchemes,
}: {
    project: Project;
    schemes: PermissionSchemeDto[];
    notificationSchemes: NotificationSchemeDto[];
    workflowSchemes: WorkflowSchemeDto[];
    fieldScreenSchemes: FieldScreenSchemeDto[];
    issueSecuritySchemes: IssueSecuritySchemeDto[];
    canManageSchemes: boolean;
}) {
    const { t } = useTranslation();

    const initial = {
        permission_scheme_id: String(project.permission_scheme_id),
        notification_scheme_id: project.notification_scheme_id ? String(project.notification_scheme_id) : 'none',
        workflow_scheme_id: project.workflow_scheme_id ? String(project.workflow_scheme_id) : 'none',
        field_screen_scheme_id: project.field_screen_scheme_id ? String(project.field_screen_scheme_id) : 'none',
        issue_security_scheme_id: project.issue_security_scheme_id ? String(project.issue_security_scheme_id) : 'none',
    };

    const form = useForm(initial);

    const isDirty =
        form.data.permission_scheme_id !== initial.permission_scheme_id ||
        form.data.notification_scheme_id !== initial.notification_scheme_id ||
        form.data.workflow_scheme_id !== initial.workflow_scheme_id ||
        form.data.field_screen_scheme_id !== initial.field_screen_scheme_id ||
        form.data.issue_security_scheme_id !== initial.issue_security_scheme_id;

    function submit(e: React.FormEvent) {
        e.preventDefault();
        form.transform((data) => ({
            permission_scheme_id: Number(data.permission_scheme_id),
            notification_scheme_id: data.notification_scheme_id !== 'none' ? Number(data.notification_scheme_id) : null,
            workflow_scheme_id: data.workflow_scheme_id !== 'none' ? Number(data.workflow_scheme_id) : null,
            field_screen_scheme_id: data.field_screen_scheme_id !== 'none' ? Number(data.field_screen_scheme_id) : null,
            issue_security_scheme_id:
                data.issue_security_scheme_id !== 'none' ? Number(data.issue_security_scheme_id) : null,
        }));
        form.patch(`/projects/${project.id}/settings`, { preserveScroll: true });
    }

    return (
        <form onSubmit={submit} className="space-y-6">
            {!canManageSchemes && (
                <div className="flex items-start gap-2.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-3 text-xs text-[var(--text-secondary)]">
                    <Lock className="mt-0.5 size-4 shrink-0 text-[var(--text-muted)]" />
                    <span>{t('projects.settingsHeaders.schemesReadonlyNote')}</span>
                </div>
            )}

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Shield className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('projects.settingsHeaders.schemesTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('projects.settingsHeaders.schemesSubtitle')}</CardDescription>
                </CardHeader>

                <CardContent className="space-y-4">
                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.permissionSchemeLabel')}</Label>
                            <Select
                                disabled={!canManageSchemes}
                                value={form.data.permission_scheme_id}
                                onValueChange={(val) => form.setData('permission_scheme_id', val)}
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

                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.notificationSchemeLabel')}</Label>
                            <Select
                                disabled={!canManageSchemes}
                                value={form.data.notification_scheme_id}
                                onValueChange={(val) => form.setData('notification_scheme_id', val)}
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

                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('agile.workflows.schemeLabel')}</Label>
                            <Select
                                disabled={!canManageSchemes}
                                value={form.data.workflow_scheme_id}
                                onValueChange={(val) => form.setData('workflow_scheme_id', val)}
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

                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('nav.fieldScreens')}</Label>
                            <Select
                                disabled={!canManageSchemes}
                                value={form.data.field_screen_scheme_id}
                                onValueChange={(val) => form.setData('field_screen_scheme_id', val)}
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

                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('nav.securitySchemes')}</Label>
                            <Select
                                disabled={!canManageSchemes}
                                value={form.data.issue_security_scheme_id}
                                onValueChange={(val) => form.setData('issue_security_scheme_id', val)}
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

                    {Object.values(form.errors).map((error, index) => (
                        <p key={index} role="alert" className="text-xs text-[var(--danger-fg)]">
                            {error}
                        </p>
                    ))}
                </CardContent>

                {canManageSchemes && (
                    <div className="flex flex-wrap items-center justify-between gap-3 rounded-b-lg border-t border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-5 py-3">
                        <span className="text-xs text-[var(--text-muted)]">
                            {isDirty ? t('systemSettings.actions.unsavedHint') : '\u00A0'}
                        </span>
                        <div className="flex items-center gap-2">
                            {isDirty && (
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => form.setData(initial)}
                                    disabled={form.processing}
                                >
                                    {t('systemSettings.actions.discard')}
                                </Button>
                            )}
                            <Button type="submit" size="sm" disabled={form.processing || !isDirty}>
                                {form.processing ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </div>
                )}
            </Card>
        </form>
    );
}
