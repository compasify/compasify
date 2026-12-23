import { Link, router, useForm, usePage } from '@inertiajs/react';
import { Check, Copy, ExternalLink, FileCheck2, Lock, Settings, Shield, Upload } from 'lucide-react';
import { useRef, useState } from 'react';
import { toast } from 'sonner';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import { isModuleEnabled } from '@/lib/modules';
import type { UserSummary } from '@/types/auth';
import type { WorkflowSchemeDto } from '@/types/board';
import type {
    NotificationSchemeDto,
    PermissionSchemeDto,
    Project,
    ProjectCategory,
    ProjectGovernanceBundleDto,
} from '@/types/org';
import type { FieldScreenSchemeDto, IssueSecuritySchemeDto } from '@/types/search';

const AVATAR_COLOR_SWATCHES = [
    '#0C66E4',
    '#0055CC',
    '#1D7AFC',
    '#00875A',
    '#216E4E',
    '#E56910',
    '#CA3521',
    '#6E5DC6',
    '#AE4787',
    '#44546F',
];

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
    const avatarInputRef = useRef<HTMLInputElement | null>(null);
    const [uploadingAvatar, setUploadingAvatar] = useState(false);
    const [copiedKey, setCopiedKey] = useState(false);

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

    function handleAvatarUpload(e: React.ChangeEvent<HTMLInputElement>) {
        const file = e.target.files?.[0];
        if (!file) return;
        setUploadingAvatar(true);
        const body = new FormData();
        body.append('avatar', file);
        router.post(`/projects/${project.id}/avatar`, body, {
            preserveScroll: true,
            forceFormData: true,
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
            },
            onFinish: () => {
                setUploadingAvatar(false);
                if (avatarInputRef.current) avatarInputRef.current.value = '';
            },
        });
    }

    function selectAvatarColor(color: string) {
        if (!canAdminister) return;
        router.patch(`/projects/${project.id}/settings`, { avatar_color: color }, { preserveScroll: true });
    }

    function copyKey() {
        if (typeof navigator !== 'undefined' && navigator.clipboard) {
            void navigator.clipboard.writeText(project.key).then(() => {
                setCopiedKey(true);
                setTimeout(() => setCopiedKey(false), 1500);
            });
        }
    }

    return (
        <form onSubmit={submit} className="space-y-6">
            {/* Avatar & Icon Card (Jira Details top section) */}
            <Card>
                <CardHeader>
                    <CardTitle className="text-base">{t('projects.details.iconTitle')}</CardTitle>
                    <CardDescription>{t('projects.details.iconDesc')}</CardDescription>
                </CardHeader>
                <CardContent className="flex flex-wrap items-center gap-5">
                    <ProjectAvatar
                        projectId={project.id}
                        projectKey={project.key}
                        name={project.name}
                        color={project.avatar_color}
                        avatarUrl={project.avatar_url}
                        avatarPath={project.avatar_path}
                        size="lg"
                    />
                    <div className="min-w-0 flex-1 space-y-3">
                        <div className="flex flex-wrap items-center gap-2">
                            {canAdminister && (
                                <>
                                    <input
                                        ref={avatarInputRef}
                                        type="file"
                                        accept="image/*"
                                        className="hidden"
                                        onChange={handleAvatarUpload}
                                        data-testid="project-avatar-file-input"
                                    />
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        disabled={uploadingAvatar}
                                        onClick={() => avatarInputRef.current?.click()}
                                        className="gap-1.5"
                                    >
                                        <Upload className="size-3.5" />
                                        <span>
                                            {uploadingAvatar ? t('common.saving') : t('projects.details.changeIcon')}
                                        </span>
                                    </Button>
                                </>
                            )}
                            <span className="text-xs text-[var(--text-muted)]">{t('projects.details.iconHint')}</span>
                        </div>

                        {canAdminister && (
                            <div className="flex flex-wrap items-center gap-1.5">
                                {AVATAR_COLOR_SWATCHES.map((hex) => {
                                    const selected =
                                        !project.avatar_path &&
                                        project.avatar_color?.toLowerCase() === hex.toLowerCase();
                                    return (
                                        <button
                                            key={hex}
                                            type="button"
                                            title={hex}
                                            aria-label={`Color ${hex}`}
                                            onClick={() => selectAvatarColor(hex)}
                                            className={`flex size-6 cursor-pointer items-center justify-center rounded-md border transition-transform hover:scale-105 ${
                                                selected
                                                    ? 'border-[var(--text-primary)] ring-2 ring-[var(--accent-primary)]/40'
                                                    : 'border-black/15'
                                            }`}
                                            style={{ backgroundColor: hex }}
                                        >
                                            {selected && <Check className="size-3.5 text-white drop-shadow" />}
                                        </button>
                                    );
                                })}
                            </div>
                        )}
                    </div>
                </CardContent>
            </Card>

            {/* Core Identity Card */}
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
                                {t('projects.nameLabel')} *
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
                            <Label htmlFor="ps-key" className="text-xs">
                                {t('projects.details.keyLabel')}
                            </Label>
                            <div className="flex items-center gap-2">
                                <Input
                                    id="ps-key"
                                    value={project.key}
                                    readOnly
                                    disabled
                                    className="font-mono uppercase"
                                />
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="outline"
                                    onClick={copyKey}
                                    aria-label={t('common.copy')}
                                    title={t('common.copy')}
                                >
                                    {copiedKey ? (
                                        <Check className="size-3.5 text-[var(--success-fg)]" />
                                    ) : (
                                        <Copy className="size-3.5" />
                                    )}
                                </Button>
                            </div>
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
                            <p className="text-[11px] text-[var(--text-muted)]">{t('projects.details.leadHelper')}</p>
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

                        <div className="space-y-1.5 sm:col-span-2">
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
    governanceBundles = [],
    canManageSchemes,
}: {
    project: Project;
    schemes: PermissionSchemeDto[];
    notificationSchemes: NotificationSchemeDto[];
    workflowSchemes: WorkflowSchemeDto[];
    fieldScreenSchemes: FieldScreenSchemeDto[];
    issueSecuritySchemes: IssueSecuritySchemeDto[];
    governanceBundles?: ProjectGovernanceBundleDto[];
    canManageSchemes: boolean;
}) {
    const { t } = useTranslation();
    const { enabledModules } = usePage<SharedPageProps>().props;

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
        <div className="space-y-6">
            {/* Applied Space Policies / Governance Bundles (Jira Policies section) */}
            {isModuleEnabled(enabledModules, '/admin/governance-bundles') && (
                <Card data-testid="project-policies-card">
                    <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
                        <div className="space-y-1">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <FileCheck2 className="size-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.policies.title')}</span>
                            </CardTitle>
                            <CardDescription>{t('projects.policies.subtitle')}</CardDescription>
                        </div>
                        {canManageSchemes && (
                            <Button variant="outline" size="sm" asChild>
                                <Link href="/admin/governance-bundles" className="gap-1.5">
                                    <span>{t('projects.policies.manageLink')}</span>
                                    <ExternalLink className="size-3.5" />
                                </Link>
                            </Button>
                        )}
                    </CardHeader>
                    <CardContent>
                        {governanceBundles.length === 0 ? (
                            <div className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-6 text-center">
                                <p className="text-sm font-medium text-[var(--text-primary)]">
                                    {t('projects.policies.emptyTitle')}
                                </p>
                                <p className="mt-1 text-xs text-[var(--text-muted)]">
                                    {t('projects.policies.emptyDesc')}
                                </p>
                            </div>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-subtle)]">
                                {governanceBundles.map((bundle) => (
                                    <div
                                        key={bundle.id}
                                        className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
                                    >
                                        <div className="min-w-0 space-y-0.5">
                                            <div className="flex items-center gap-2">
                                                <span className="text-sm font-medium text-[var(--text-primary)]">
                                                    {bundle.name}
                                                </span>
                                                <Badge variant="outline" className="font-mono text-[10px]">
                                                    v{bundle.version}
                                                </Badge>
                                                {bundle.last_sync_status && (
                                                    <Badge
                                                        variant={
                                                            bundle.last_sync_status === 'synced' ? 'success' : 'outline'
                                                        }
                                                        className="capitalize text-[10px]"
                                                    >
                                                        {bundle.last_sync_status}
                                                    </Badge>
                                                )}
                                            </div>
                                            {bundle.description && (
                                                <p className="text-xs text-[var(--text-muted)]">{bundle.description}</p>
                                            )}
                                        </div>
                                        {bundle.last_synced_at && (
                                            <span className="text-[11px] text-[var(--text-muted)]">
                                                {new Date(bundle.last_synced_at).toLocaleDateString()}
                                            </span>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            )}

            {/* Organization Schemes Bindings */}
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
        </div>
    );
}
