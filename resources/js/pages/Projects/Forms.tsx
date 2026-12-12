import { Head, Link, router } from '@inertiajs/react';
import { ClipboardList, Copy, ExternalLink, Eye, Pencil, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import { FormBuilder } from '@/components/forms/FormBuilder';
import { FormRenderer } from '@/components/forms/FormRenderer';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { ProjectFormDto, ProjectFormsPageProps } from '@/types/views';

export default function ProjectForms({
    project,
    forms,
    submissions,
    issueTypes,
    priorities,
    users,
    labels,
    components,
    versions,
    customFields,
    canAdminister,
    canCreateIssues,
}: ProjectFormsPageProps) {
    const { t } = useTranslation();
    const [builderOpen, setBuilderOpen] = useState(false);
    const [editingForm, setEditingForm] = useState<ProjectFormDto | null>(null);
    const [previewForm, setPreviewForm] = useState<ProjectFormDto | null>(null);
    const [deleteFormTarget, setDeleteFormTarget] = useState<ProjectFormDto | null>(null);

    const openCreate = () => {
        setEditingForm(null);
        setBuilderOpen(true);
    };

    const openEdit = (form: ProjectFormDto) => {
        setEditingForm(form);
        setBuilderOpen(true);
    };

    const toggleFormFlag = (
        form: ProjectFormDto,
        field: 'is_active' | 'internal_enabled' | 'public_enabled' | 'allow_attachments' | 'route_to_inbox',
        value: boolean,
    ) => {
        router.patch(
            `/projects/${project.id}/forms/${form.id}`,
            { [field]: value },
            {
                preserveScroll: true,
                onSuccess: () => toast.success(t('views.forms.formUpdated')),
                onError: () => toast.error(t('errors.serverErrorTitle')),
            },
        );
    };

    const confirmDelete = () => {
        if (!deleteFormTarget) return;
        router.delete(`/projects/${project.id}/forms/${deleteFormTarget.id}`, {
            preserveScroll: true,
            onSuccess: () => toast.success(t('views.forms.formDeleted')),
            onError: () => toast.error(t('errors.serverErrorTitle')),
            onFinish: () => setDeleteFormTarget(null),
        });
    };

    const copyLink = async (relativePath: string) => {
        const fullUrl = typeof window !== 'undefined' ? `${window.location.origin}${relativePath}` : relativePath;
        if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
            try {
                await navigator.clipboard.writeText(fullUrl);
                toast.success(t('docs.share.linkCopied'));
                return;
            } catch {
                // fallback below
            }
        }
        toast.info(fullUrl);
    };

    const resolveIssueType = (form: ProjectFormDto) => {
        const found = form.issue_type ?? issueTypes.find((it) => it.id === form.issue_type_id);
        return (
            found ?? {
                name: 'Issue',
                icon: 'task',
                color: '#0C66E4',
                slug: 'task',
            }
        );
    };

    return (
        <ProjectLayout project={project} tabs activeTab="forms">
            <Head title={`${project.key} · ${t('views.forms.title')}`} />

            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="project-forms-title">
                            {t('views.forms.title')}
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('views.forms.subtitle')}</p>
                    </div>
                    {canAdminister && (
                        <Button
                            type="button"
                            size="sm"
                            onClick={openCreate}
                            className="gap-1.5"
                            data-testid="create-form-btn"
                        >
                            <Plus className="h-4 w-4" />
                            <span>{t('views.forms.newForm')}</span>
                        </Button>
                    )}
                </div>

                {forms.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('views.forms.noForms')}
                        description={t('views.forms.subtitle')}
                        actionLabel={canAdminister ? t('views.forms.newForm') : undefined}
                        onAction={canAdminister ? openCreate : undefined}
                    />
                ) : (
                    <div className="grid gap-4 md:grid-cols-2">
                        {forms.map((form) => {
                            const issueType = resolveIssueType(form);
                            const internalPath = `/projects/${project.id}/forms/${form.id}/submit`;
                            const publicPath = `/intake/${form.public_token}`;
                            return (
                                <Card key={form.id} data-testid={`project-form-card-${form.id}`}>
                                    <CardHeader className="pb-3">
                                        <div className="flex items-start justify-between gap-3">
                                            <div className="min-w-0 space-y-1">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <ClipboardList className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                                                    <CardTitle className="truncate text-base">{form.title}</CardTitle>
                                                </div>
                                                {form.description && (
                                                    <p className="line-clamp-2 text-xs text-[var(--text-muted)]">
                                                        {form.description}
                                                    </p>
                                                )}
                                            </div>
                                            <Badge variant={form.is_active ? 'success' : 'outline'}>
                                                {form.is_active ? t('common.enabled') : t('common.disabled')}
                                            </Badge>
                                        </div>

                                        <div className="flex flex-wrap items-center gap-2 pt-2">
                                            <Badge variant="outline" className="gap-1 text-[11px]">
                                                <IssueTypeIcon
                                                    slug={issueType.slug}
                                                    icon={issueType.icon}
                                                    color={issueType.color}
                                                    size={12}
                                                />
                                                <span>{issueType.name}</span>
                                            </Badge>
                                            <Badge variant="outline" className="text-[11px]">
                                                {form.submission_count ?? 0} {t('views.forms.submissionsTitle')}
                                            </Badge>
                                            <Badge variant="outline" className="text-[11px]">
                                                {form.route_to_inbox
                                                    ? t('views.forms.routedInbox')
                                                    : t('views.forms.routedBacklog')}
                                            </Badge>
                                        </div>
                                    </CardHeader>

                                    <CardContent className="space-y-4">
                                        {canAdminister && (
                                            <div className="grid gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 text-xs sm:grid-cols-2">
                                                <label className="flex items-center justify-between gap-2">
                                                    <span>{t('views.forms.isActive')}</span>
                                                    <Switch
                                                        checked={form.is_active}
                                                        onCheckedChange={(v) => toggleFormFlag(form, 'is_active', v)}
                                                        data-testid={`form-toggle-active-${form.id}`}
                                                    />
                                                </label>
                                                <label className="flex items-center justify-between gap-2">
                                                    <span>{t('views.forms.allowAttachments')}</span>
                                                    <Switch
                                                        checked={form.allow_attachments}
                                                        onCheckedChange={(v) =>
                                                            toggleFormFlag(form, 'allow_attachments', v)
                                                        }
                                                    />
                                                </label>
                                                <label className="flex items-center justify-between gap-2">
                                                    <span>{t('views.forms.internalLink')}</span>
                                                    <Switch
                                                        checked={form.internal_enabled}
                                                        onCheckedChange={(v) =>
                                                            toggleFormFlag(form, 'internal_enabled', v)
                                                        }
                                                        data-testid={`form-toggle-internal-${form.id}`}
                                                    />
                                                </label>
                                                <label className="flex items-center justify-between gap-2">
                                                    <span>{t('views.forms.publicLink')}</span>
                                                    <Switch
                                                        checked={form.public_enabled}
                                                        onCheckedChange={(v) =>
                                                            toggleFormFlag(form, 'public_enabled', v)
                                                        }
                                                        data-testid={`form-toggle-public-${form.id}`}
                                                    />
                                                </label>
                                            </div>
                                        )}

                                        <div className="space-y-2 text-xs">
                                            <div className="flex items-center justify-between gap-2 rounded border border-[var(--border-subtle)] px-2.5 py-1.5">
                                                <span className="truncate font-medium text-[var(--text-secondary)]">
                                                    {t('views.forms.internalLink')}
                                                </span>
                                                <div className="flex items-center gap-1 shrink-0">
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="sm"
                                                        className="h-7 gap-1 px-2 text-xs"
                                                        onClick={() => void copyLink(internalPath)}
                                                        data-testid={`copy-internal-link-${form.id}`}
                                                    >
                                                        <Copy className="h-3 w-3" />
                                                        <span>{t('views.forms.copyLink')}</span>
                                                    </Button>
                                                    {form.is_active && form.internal_enabled && canCreateIssues && (
                                                        <Button
                                                            asChild
                                                            variant="outline"
                                                            size="sm"
                                                            className="h-7 gap-1 px-2 text-xs"
                                                            data-testid={`open-internal-form-${form.id}`}
                                                        >
                                                            <Link href={internalPath}>
                                                                <ExternalLink className="h-3 w-3" />
                                                                <span>{t('views.forms.openForm')}</span>
                                                            </Link>
                                                        </Button>
                                                    )}
                                                </div>
                                            </div>

                                            <div className="flex items-center justify-between gap-2 rounded border border-[var(--border-subtle)] px-2.5 py-1.5">
                                                <span className="truncate font-medium text-[var(--text-secondary)]">
                                                    {t('views.forms.publicLink')}
                                                </span>
                                                <div className="flex items-center gap-1 shrink-0">
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="sm"
                                                        className="h-7 gap-1 px-2 text-xs"
                                                        onClick={() => void copyLink(publicPath)}
                                                        data-testid={`copy-public-link-${form.id}`}
                                                    >
                                                        <Copy className="h-3 w-3" />
                                                        <span>{t('views.forms.copyLink')}</span>
                                                    </Button>
                                                    {form.is_active && form.public_enabled && (
                                                        <Button
                                                            asChild
                                                            variant="outline"
                                                            size="sm"
                                                            className="h-7 gap-1 px-2 text-xs"
                                                            data-testid={`open-public-form-${form.id}`}
                                                        >
                                                            <a href={publicPath} target="_blank" rel="noreferrer">
                                                                <ExternalLink className="h-3 w-3" />
                                                                <span>{t('views.forms.openForm')}</span>
                                                            </a>
                                                        </Button>
                                                    )}
                                                </div>
                                            </div>
                                        </div>

                                        <div className="flex items-center justify-end gap-1.5 border-t border-[var(--border-subtle)] pt-3">
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                className="h-7 gap-1 text-xs"
                                                onClick={() => setPreviewForm(form)}
                                                data-testid={`preview-form-${form.id}`}
                                            >
                                                <Eye className="h-3.5 w-3.5" />
                                                <span>{t('projects.attachmentsPage.preview')}</span>
                                            </Button>
                                            {canAdminister && (
                                                <>
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="sm"
                                                        className="h-7 gap-1 text-xs"
                                                        onClick={() => openEdit(form)}
                                                        data-testid={`edit-form-${form.id}`}
                                                    >
                                                        <Pencil className="h-3.5 w-3.5" />
                                                        <span>{t('common.edit')}</span>
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon"
                                                        className="h-7 w-7 text-[var(--danger-fg)]"
                                                        onClick={() => setDeleteFormTarget(form)}
                                                        aria-label={t('views.forms.deleteForm')}
                                                        data-testid={`delete-form-${form.id}`}
                                                    >
                                                        <Trash2 className="h-3.5 w-3.5" />
                                                    </Button>
                                                </>
                                            )}
                                        </div>
                                    </CardContent>
                                </Card>
                            );
                        })}
                    </div>
                )}

                <Card>
                    <CardHeader className="border-b border-[var(--border-default)] px-4 py-3">
                        <CardTitle className="text-sm">{t('views.forms.submissionsTitle')}</CardTitle>
                    </CardHeader>
                    {submissions.length === 0 ? (
                        <CardContent className="py-6 text-center text-sm text-[var(--text-muted)]">
                            {t('views.forms.noSubmissions')}
                        </CardContent>
                    ) : (
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('ui.colIssue')}</th>
                                        <th className="px-4 py-2.5">{t('views.forms.formTitle')}</th>
                                        <th className="px-4 py-2.5">{t('common.name')}</th>
                                        <th className="px-4 py-2.5">{t('views.forms.attachments')}</th>
                                        <th className="px-4 py-2.5">{t('ui.colDate')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {submissions.map((sub) => {
                                        const parentForm = forms.find((f) => f.id === sub.project_form_id);
                                        return (
                                            <tr key={sub.id} className="hover:bg-[var(--bg-surface)]">
                                                <td className="px-4 py-2.5">
                                                    <div className="flex items-center gap-2">
                                                        {sub.issue_key ? (
                                                            <Link
                                                                href={`/browse/${sub.issue_key}`}
                                                                className="font-mono text-xs font-semibold text-[var(--accent-fg)] hover:underline"
                                                            >
                                                                {sub.issue_key}
                                                            </Link>
                                                        ) : (
                                                            <span className="text-xs text-[var(--text-muted)]">—</span>
                                                        )}
                                                        <Badge variant="outline" className="text-[10px]">
                                                            {sub.routed_to === 'inbox'
                                                                ? t('views.forms.routedInbox')
                                                                : t('views.forms.routedBacklog')}
                                                        </Badge>
                                                    </div>
                                                </td>
                                                <td className="px-4 py-2.5 text-xs">
                                                    <div className="flex items-center gap-2">
                                                        <span className="font-medium">
                                                            {parentForm?.title ?? `#${sub.project_form_id}`}
                                                        </span>
                                                        <Badge
                                                            variant={sub.channel === 'public' ? 'primary' : 'outline'}
                                                            className="text-[10px]"
                                                        >
                                                            {sub.channel === 'public'
                                                                ? t('views.forms.channelPublic')
                                                                : t('views.forms.channelInternal')}
                                                        </Badge>
                                                    </div>
                                                </td>
                                                <td className="px-4 py-2.5 text-xs text-[var(--text-secondary)]">
                                                    {sub.submitter_name || sub.submitter_email || '—'}
                                                </td>
                                                <td className="px-4 py-2.5 text-xs text-[var(--text-muted)]">
                                                    {sub.attachment_count}
                                                </td>
                                                <td className="px-4 py-2.5 text-xs text-[var(--text-muted)]">
                                                    {sub.created_at.slice(0, 10)}
                                                </td>
                                            </tr>
                                        );
                                    })}
                                </tbody>
                            </table>
                        </div>
                    )}
                </Card>
            </div>

            <FormBuilder
                open={builderOpen}
                onOpenChange={setBuilderOpen}
                projectId={project.id}
                form={editingForm}
                issueTypes={issueTypes}
                priorities={priorities}
                users={users}
                labels={labels}
                components={components}
                versions={versions}
                customFields={customFields}
            />

            <Dialog open={previewForm !== null} onOpenChange={(o) => !o && setPreviewForm(null)}>
                <DialogContent className="max-w-2xl max-h-[90vh] overflow-y-auto">
                    <DialogHeader>
                        <DialogTitle>{t('projects.attachmentsPage.preview')}</DialogTitle>
                    </DialogHeader>
                    {previewForm && (
                        <FormRenderer
                            formTitle={previewForm.title}
                            formDescription={previewForm.description}
                            allowAttachments={previewForm.allow_attachments}
                            confirmationMessage={previewForm.confirmation_message}
                            fieldsConfig={previewForm.fields_config}
                            issueType={resolveIssueType(previewForm)}
                            projectInfo={{
                                name: project.name,
                                key: project.key,
                                avatar_color: project.avatar_color,
                            }}
                            channel="internal"
                            submitUrl={`/projects/${project.id}/forms/${previewForm.id}/submit`}
                            metadata={{
                                priorities,
                                users,
                                labels,
                                components,
                                versions,
                                customFields,
                            }}
                            previewMode
                        />
                    )}
                </DialogContent>
            </Dialog>

            <AlertDialog open={deleteFormTarget !== null} onOpenChange={(o) => !o && setDeleteFormTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('views.forms.deleteForm')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('common.confirmDeleteDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDelete}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
