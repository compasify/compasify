import { Link, router, useForm, usePage } from '@inertiajs/react';
import { Check, Copy, ExternalLink, FileCheck2, Lock, Upload } from 'lucide-react';
import { type ReactNode, useRef, useState } from 'react';
import { toast } from 'sonner';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import {
    SettingsBody,
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
    SettingsSaveBar,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { type TranslationKey, useTranslation } from '@/i18n';
import { isModuleEnabled } from '@/lib/modules';
import type { SharedPageProps, UserSummary } from '@/types/auth';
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
        <div className="space-y-6">
            <SettingsCard title={t('projects.details.iconTitle')} description={t('projects.details.iconDesc')}>
                <SettingsBody className="flex flex-wrap items-center gap-x-5 gap-y-4 space-y-0">
                    <ProjectAvatar
                        projectId={project.id}
                        projectKey={project.key}
                        name={project.name}
                        color={project.avatar_color}
                        avatarUrl={project.avatar_url}
                        avatarPath={project.avatar_path}
                        size="lg"
                    />
                    {canAdminister && (
                        <div className="min-w-0 flex-1 basis-60 space-y-3">
                            <div className="flex flex-wrap items-center gap-2">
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
                                >
                                    <Upload className="size-3.5" />
                                    {uploadingAvatar ? t('common.saving') : t('projects.details.changeIcon')}
                                </Button>
                                <span className="text-xs text-[var(--text-muted)]">
                                    {t('projects.details.iconHint')}
                                </span>
                            </div>
                            <div className="flex flex-wrap items-center gap-1.5 max-sm:gap-2.5">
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
                                            aria-pressed={selected}
                                            onClick={() => selectAvatarColor(hex)}
                                            className={`flex size-6 cursor-pointer items-center justify-center rounded-md border transition-transform hover:scale-105 focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none max-sm:size-10 ${
                                                selected
                                                    ? 'border-[var(--text-primary)] ring-2 ring-[var(--accent-primary)]/40'
                                                    : 'border-[var(--border-default)]'
                                            }`}
                                            style={{ backgroundColor: hex }}
                                        >
                                            {selected && <Check className="size-3.5 text-white drop-shadow" />}
                                        </button>
                                    );
                                })}
                            </div>
                        </div>
                    )}
                </SettingsBody>
            </SettingsCard>

            <form onSubmit={submit}>
                <SettingsCard>
                    <SettingsBody className="pt-5">
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField id="ps-name" label={`${t('projects.nameLabel')} *`} error={form.errors.name}>
                                <Input
                                    id="ps-name"
                                    disabled={!canAdminister}
                                    value={form.data.name}
                                    onChange={(e) => form.setData('name', e.target.value)}
                                    required
                                />
                            </SettingsField>

                            <SettingsField id="ps-key" label={t('projects.details.keyLabel')}>
                                <div className="relative">
                                    <Input
                                        id="ps-key"
                                        value={project.key}
                                        readOnly
                                        disabled
                                        className="pr-10 font-mono uppercase"
                                    />
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant="ghost"
                                        className="absolute top-0.5 right-0.5"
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
                            </SettingsField>

                            <SettingsField
                                id="ps-lead"
                                label={t('projects.leadLabel')}
                                hint={t('projects.details.leadHelper')}
                                error={form.errors.lead_id}
                            >
                                <Select
                                    disabled={!canAdminister}
                                    value={form.data.lead_id || '__none__'}
                                    onValueChange={(val) => form.setData('lead_id', val)}
                                >
                                    <SelectTrigger id="ps-lead">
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
                            </SettingsField>

                            <SettingsField
                                id="ps-default-assignee"
                                label={t('projects.defaultAssigneeLabel')}
                                error={form.errors.default_assignee}
                            >
                                <Select
                                    disabled={!canAdminister}
                                    value={form.data.default_assignee}
                                    onValueChange={(val: 'unassigned' | 'project_lead') =>
                                        form.setData('default_assignee', val)
                                    }
                                >
                                    <SelectTrigger id="ps-default-assignee">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="unassigned">{t('projects.unassigned')}</SelectItem>
                                        <SelectItem value="project_lead">{t('projects.projectLead')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </SettingsField>

                            <SettingsField
                                id="ps-category"
                                label={t('projects.categoryLabel')}
                                error={form.errors.category_id}
                            >
                                <Select
                                    disabled={!canAdminister}
                                    value={form.data.category_id}
                                    onValueChange={(val) => form.setData('category_id', val)}
                                >
                                    <SelectTrigger id="ps-category">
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
                            </SettingsField>

                            <SettingsField id="ps-template" label={t('projects.templateLabel')}>
                                <Input
                                    id="ps-template"
                                    value={project.template === 'scrum' ? t('projects.scrum') : t('projects.kanban')}
                                    readOnly
                                    disabled
                                />
                            </SettingsField>
                        </div>

                        <SettingsField
                            id="ps-desc"
                            label={t('projects.descriptionLabel')}
                            error={form.errors.description}
                        >
                            <Textarea
                                id="ps-desc"
                                disabled={!canAdminister}
                                value={form.data.description}
                                onChange={(e) => form.setData('description', e.target.value)}
                                rows={3}
                            />
                        </SettingsField>
                    </SettingsBody>

                    {canAdminister && (
                        <SettingsSaveBar
                            dirty={isDirty}
                            processing={form.processing}
                            onDiscard={() => form.setData(initial)}
                        />
                    )}
                </SettingsCard>
            </form>
        </div>
    );
}

const SYNC_STATUS_KEYS: Record<string, TranslationKey> = {
    previewed: 'projects.policies.syncStatus.previewed',
    applied: 'projects.policies.syncStatus.applied',
    rolled_back: 'projects.policies.syncStatus.rolled_back',
};

function SchemeField({
    id,
    label,
    value,
    error,
    disabled,
    options,
    allowNone = true,
    onChange,
}: {
    id: string;
    label: ReactNode;
    value: string;
    error?: string;
    disabled: boolean;
    options: { id: number; name: string }[];
    allowNone?: boolean;
    onChange: (value: string) => void;
}) {
    const { t } = useTranslation();
    return (
        <SettingsField id={id} label={label} error={error}>
            <Select disabled={disabled} value={value} onValueChange={onChange}>
                <SelectTrigger id={id}>
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    {allowNone && <SelectItem value="none">{t('common.none')}</SelectItem>}
                    {options.map((option) => (
                        <SelectItem key={option.id} value={String(option.id)}>
                            {option.name}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
        </SettingsField>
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
            {isModuleEnabled(enabledModules, '/admin/governance-bundles') && (
                <SettingsCard
                    data-testid="project-policies-card"
                    title={t('projects.policies.title')}
                    count={governanceBundles.length || undefined}
                    description={t('projects.policies.subtitle')}
                    action={
                        canManageSchemes && (
                            <Button variant="outline" size="sm" asChild>
                                <Link href="/admin/governance-bundles">
                                    {t('projects.policies.manageLink')}
                                    <ExternalLink className="size-3.5" />
                                </Link>
                            </Button>
                        )
                    }
                >
                    {governanceBundles.length === 0 ? (
                        <SettingsEmpty>
                            <span className="block font-medium text-[var(--text-primary)]">
                                {t('projects.policies.emptyTitle')}
                            </span>
                            <span className="mt-1 block text-xs">{t('projects.policies.emptyDesc')}</span>
                        </SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {governanceBundles.map((bundle) => (
                                <SettingsRow
                                    key={bundle.id}
                                    icon={FileCheck2}
                                    title={bundle.name}
                                    meta={
                                        <span className="text-xs font-normal text-[var(--text-muted)]">
                                            v{bundle.version}
                                        </span>
                                    }
                                    description={bundle.description}
                                    actions={
                                        (bundle.last_sync_status || bundle.last_synced_at) && (
                                            <>
                                                {bundle.last_synced_at && (
                                                    <span className="text-xs text-[var(--text-muted)]">
                                                        {new Date(bundle.last_synced_at).toLocaleDateString()}
                                                    </span>
                                                )}
                                                {bundle.last_sync_status && (
                                                    <Badge
                                                        variant={
                                                            bundle.last_sync_status === 'applied'
                                                                ? 'success'
                                                                : 'default'
                                                        }
                                                    >
                                                        {SYNC_STATUS_KEYS[bundle.last_sync_status]
                                                            ? t(SYNC_STATUS_KEYS[bundle.last_sync_status])
                                                            : bundle.last_sync_status}
                                                    </Badge>
                                                )}
                                            </>
                                        )
                                    }
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>
            )}

            <form onSubmit={submit}>
                <SettingsCard title={t('projects.settingsHeaders.schemeBindingsTitle')}>
                    <SettingsBody>
                        {!canManageSchemes && (
                            <SettingsNote icon={Lock}>{t('projects.settingsHeaders.schemesReadonlyNote')}</SettingsNote>
                        )}
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SchemeField
                                id="ps-permission-scheme"
                                label={t('projects.permissionSchemeLabel')}
                                value={form.data.permission_scheme_id}
                                error={form.errors.permission_scheme_id}
                                disabled={!canManageSchemes}
                                options={schemes}
                                allowNone={false}
                                onChange={(value) => form.setData('permission_scheme_id', value)}
                            />
                            <SchemeField
                                id="ps-notification-scheme"
                                label={t('projects.notificationSchemeLabel')}
                                value={form.data.notification_scheme_id}
                                error={form.errors.notification_scheme_id}
                                disabled={!canManageSchemes}
                                options={notificationSchemes}
                                onChange={(value) => form.setData('notification_scheme_id', value)}
                            />
                            <SchemeField
                                id="ps-workflow-scheme"
                                label={t('agile.workflows.schemeLabel')}
                                value={form.data.workflow_scheme_id}
                                error={form.errors.workflow_scheme_id}
                                disabled={!canManageSchemes}
                                options={workflowSchemes}
                                onChange={(value) => form.setData('workflow_scheme_id', value)}
                            />
                            <SchemeField
                                id="ps-field-screen-scheme"
                                label={t('nav.fieldScreens')}
                                value={form.data.field_screen_scheme_id}
                                error={form.errors.field_screen_scheme_id}
                                disabled={!canManageSchemes}
                                options={fieldScreenSchemes}
                                onChange={(value) => form.setData('field_screen_scheme_id', value)}
                            />
                            <SchemeField
                                id="ps-security-scheme"
                                label={t('nav.securitySchemes')}
                                value={form.data.issue_security_scheme_id}
                                error={form.errors.issue_security_scheme_id}
                                disabled={!canManageSchemes}
                                options={issueSecuritySchemes}
                                onChange={(value) => form.setData('issue_security_scheme_id', value)}
                            />
                        </div>
                    </SettingsBody>

                    {canManageSchemes && (
                        <SettingsSaveBar
                            dirty={isDirty}
                            processing={form.processing}
                            onDiscard={() => form.setData(initial)}
                        />
                    )}
                </SettingsCard>
            </form>
        </div>
    );
}
