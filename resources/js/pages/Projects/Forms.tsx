import { Head, Link, router } from '@inertiajs/react';
import {
    ClipboardList,
    Copy,
    Download,
    ExternalLink,
    Eye,
    Pencil,
    Trash2,
    File,
    Bug,
    Zap,
    TriangleAlert,
    ListChecks,
    ArrowRightLeft,
    ChevronDown,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { FormBuilder, type FormPreset } from '@/components/forms/FormBuilder';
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
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { FormSubmissionDto, ProjectFormDto, ProjectFormsPageProps } from '@/types/views';
import { isApplicableFormField } from '@/components/forms/formFields';

function displayAnswer(value: unknown): string {
    if (Array.isArray(value)) return value.map(displayAnswer).join(', ');
    if (typeof value === 'string') return value;
    return value == null ? '—' : (JSON.stringify(value) ?? '—');
}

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
    const { t, locale } = useTranslation();
    const [preset, setPreset] = useState<FormPreset>('blank');
    const [templates, setTemplates] = useState(true);
    const search = useProjectSearch();
    const visible = forms.filter(
        (f) => search.includes(f.is_active ? 'enabled' : 'disabled') && search.matches(f.title, f.description),
    );
    const [builderOpen, setBuilderOpen] = useState(false);
    const [editingForm, setEditingForm] = useState<ProjectFormDto | null>(null);
    const [previewForm, setPreviewForm] = useState<ProjectFormDto | null>(null);
    const [responseId, setResponseId] = useState<number | null>(null);
    const [deleteFormTarget, setDeleteFormTarget] = useState<ProjectFormDto | null>(null);
    const [submissionFormFilter, setSubmissionFormFilter] = useState<string>('all');
    const [submissionChannelFilter, setSubmissionChannelFilter] = useState<'all' | 'internal' | 'public'>('all');
    const [submissionSearch, setSubmissionSearch] = useState('');
    const response: FormSubmissionDto | undefined = submissions.find((submission) => submission.id === responseId);
    const responseForm = forms.find((form) => form.id === response?.project_form_id);

    const filteredSubmissions = useMemo(() => {
        const needle = submissionSearch.trim().toLowerCase();
        return submissions.filter((sub) => {
            if (submissionFormFilter !== 'all' && String(sub.project_form_id) !== submissionFormFilter) return false;
            if (submissionChannelFilter !== 'all' && sub.channel !== submissionChannelFilter) return false;
            if (needle) {
                const haystack = [
                    sub.issue_key ?? '',
                    sub.submitter_name ?? '',
                    sub.submitter_email ?? '',
                    forms.find((f) => f.id === sub.project_form_id)?.title ?? '',
                ]
                    .join(' ')
                    .toLowerCase();
                if (!haystack.includes(needle)) return false;
            }
            return true;
        });
    }, [submissions, submissionFormFilter, submissionChannelFilter, submissionSearch, forms]);

    const exportSubmissionsCsv = () => {
        const escapeCsv = (val: string) => (/[",\n\r]/.test(val) ? `"${val.replaceAll('"', '""')}"` : val);
        const header = ['ID', 'Issue', 'Form', 'Channel', 'Submitter', 'Email', 'Attachments', 'Date', 'Payload'];
        const rows = filteredSubmissions.map((sub) => {
            const formTitle = forms.find((f) => f.id === sub.project_form_id)?.title ?? `#${sub.project_form_id}`;
            return [
                String(sub.id),
                sub.issue_key ?? '',
                formTitle,
                sub.channel,
                sub.submitter_name ?? '',
                sub.submitter_email ?? '',
                String(sub.attachment_count),
                sub.created_at,
                JSON.stringify(sub.payload ?? {}),
            ]
                .map(escapeCsv)
                .join(',');
        });
        const blob = new Blob([[header.join(','), ...rows].join('\n')], { type: 'text/csv;charset=utf-8' });
        const url = URL.createObjectURL(blob);
        const link = document.createElement('a');
        link.href = url;
        link.download = `${project.key}-form-submissions.csv`;
        link.click();
        URL.revokeObjectURL(url);
    };

    const openCreate = (choice: FormPreset) => {
        setPreset(choice);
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
                {canAdminister && (
                    <section className="space-y-3">
                        <div className="flex items-center justify-between">
                            <h2 className="font-semibold">{t('projectUi.create')}</h2>
                            <Button
                                variant="ghost"
                                size="sm"
                                aria-expanded={templates}
                                onClick={() => setTemplates(!templates)}
                            >
                                {t(templates ? 'projectUi.hideTemplates' : 'projectUi.showTemplates')}
                                <ChevronDown className={templates ? 'size-4 rotate-180' : 'size-4'} />
                            </Button>
                        </div>
                        <div
                            className={
                                templates
                                    ? 'flex flex-wrap gap-2 rounded-lg border border-[var(--border-default)] p-4'
                                    : 'flex'
                            }
                        >
                            {(
                                [
                                    ['blank', File],
                                    ['feature', Zap],
                                    ['bug', Bug],
                                    ['incident', TriangleAlert],
                                    ['review', ListChecks],
                                    ['change', ArrowRightLeft],
                                ] as const
                            ).map(
                                ([key, Icon]) =>
                                    (templates || key === 'blank') && (
                                        <Button
                                            key={key}
                                            variant={key === 'blank' ? 'default' : 'outline'}
                                            size="sm"
                                            data-testid={key === 'blank' ? 'create-form-btn' : `form-template-${key}`}
                                            onClick={() => openCreate(key)}
                                        >
                                            <Icon className="size-4" />
                                            {t(`projectUi.${key}`)}
                                        </Button>
                                    ),
                            )}
                        </div>
                    </section>
                )}
                <div className="flex flex-wrap items-center justify-end empty:hidden gap-3">
                    <h2 className="mr-auto font-semibold">{t('projectUi.recent')}</h2>
                    {forms.length > 0 && (
                        <ProjectSearch
                            {...search.controls}
                            empty={!visible.length}
                            options={{ enabled: t('common.enabled'), disabled: t('common.disabled') }}
                        />
                    )}
                </div>

                {forms.length === 0 ? (
                    <p className="text-sm text-[var(--text-muted)]">{t('views.forms.noForms')}</p>
                ) : visible.length === 0 ? (
                    <p className="py-8 text-center text-sm text-[var(--text-muted)]">{t('common.noResults')}</p>
                ) : (
                    <div className="grid items-start gap-4 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4">
                        {visible
                            .sort((a, b) => Date.parse(b.updated_at) - Date.parse(a.updated_at))
                            .map((form) => {
                                const issueType = resolveIssueType(form);
                                const internalPath = `/projects/${project.id}/forms/${form.id}/submit`;
                                const publicPath = `/intake/${form.public_token}`;
                                const canOpenInternal =
                                    !project.archived_at && form.is_active && form.internal_enabled && canCreateIssues;
                                const canOpenPublic = !project.archived_at && form.is_active && form.public_enabled;
                                const coverClass = 'mb-3 flex h-36 w-full items-center justify-center rounded-md';
                                const coverStyle = {
                                    backgroundColor: ['#c084fc', '#60a5fa', '#2dd4bf', '#fbbf24'][form.id % 4],
                                };
                                const cover = (
                                    <span
                                        className="flex h-28 w-24 flex-col gap-2 rounded bg-white p-3 shadow-md"
                                        aria-hidden
                                    >
                                        {form.fields_config.slice(0, 4).map((field) => (
                                            <span key={field.id} className="block h-2 rounded bg-slate-200 odd:w-2/3" />
                                        ))}
                                        <span className="mt-auto ml-auto h-2 w-8 rounded bg-slate-300" />
                                    </span>
                                );
                                return (
                                    <Card key={form.id} data-testid={`project-form-card-${form.id}`}>
                                        <CardHeader className="pb-3">
                                            {canAdminister ? (
                                                <button
                                                    type="button"
                                                    aria-label={form.title}
                                                    onClick={() => openEdit(form)}
                                                    className={`${coverClass} cursor-pointer`}
                                                    style={coverStyle}
                                                >
                                                    {cover}
                                                </button>
                                            ) : canOpenInternal ? (
                                                <Link
                                                    href={internalPath}
                                                    aria-label={form.title}
                                                    className={coverClass}
                                                    style={coverStyle}
                                                >
                                                    {cover}
                                                </Link>
                                            ) : canOpenPublic ? (
                                                <a
                                                    href={publicPath}
                                                    aria-label={form.title}
                                                    className={coverClass}
                                                    style={coverStyle}
                                                >
                                                    {cover}
                                                </a>
                                            ) : (
                                                <div className={coverClass} style={coverStyle}>
                                                    {cover}
                                                </div>
                                            )}
                                            <p className="text-xs text-[var(--text-muted)]">
                                                {t('projectUi.edited', {
                                                    date: new Date(form.updated_at).toLocaleDateString(locale),
                                                })}
                                            </p>
                                            <div className="flex items-start justify-between gap-3">
                                                <div className="min-w-0 space-y-1">
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <ClipboardList className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                                                        <CardTitle className="truncate text-base">
                                                            {form.title}
                                                        </CardTitle>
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
                                            <details open={!canAdminister}>
                                                <summary className="cursor-pointer text-xs font-medium">
                                                    {t('projectUi.settings')}
                                                </summary>
                                                {canAdminister && (
                                                    <div className="grid gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 text-xs sm:grid-cols-2">
                                                        <label className="flex items-center justify-between gap-2">
                                                            <span>{t('views.forms.isActive')}</span>
                                                            <Switch
                                                                checked={form.is_active}
                                                                onCheckedChange={(v) =>
                                                                    toggleFormFlag(form, 'is_active', v)
                                                                }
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
                                                            {canOpenInternal && (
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
                                                            {canOpenPublic && (
                                                                <Button
                                                                    asChild
                                                                    variant="outline"
                                                                    size="sm"
                                                                    className="h-7 gap-1 px-2 text-xs"
                                                                    data-testid={`open-public-form-${form.id}`}
                                                                >
                                                                    <a
                                                                        href={publicPath}
                                                                        target="_blank"
                                                                        rel="noreferrer"
                                                                    >
                                                                        <ExternalLink className="h-3 w-3" />
                                                                        <span>{t('views.forms.openForm')}</span>
                                                                    </a>
                                                                </Button>
                                                            )}
                                                        </div>
                                                    </div>
                                                </div>
                                            </details>
                                            <div className="flex items-center justify-end gap-1.5 border-t border-[var(--border-subtle)] pt-3">
                                                {canAdminister && (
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
                                                )}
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

                {canAdminister && (
                    <Card>
                        <CardHeader className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-default)] px-4 py-3">
                            <CardTitle className="text-sm">
                                {t('views.forms.submissionsTitle')} ({filteredSubmissions.length})
                            </CardTitle>
                            {submissions.length > 0 && (
                                <div className="flex flex-wrap items-center gap-2">
                                    <Input
                                        value={submissionSearch}
                                        onChange={(e) => setSubmissionSearch(e.target.value)}
                                        placeholder={t('common.search')}
                                        className="h-7 w-40 text-xs"
                                    />
                                    <Select value={submissionFormFilter} onValueChange={setSubmissionFormFilter}>
                                        <SelectTrigger className="h-7 w-40 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="all">{t('common.all')}</SelectItem>
                                            {forms.map((f) => (
                                                <SelectItem key={f.id} value={String(f.id)}>
                                                    {f.title}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                    <Select
                                        value={submissionChannelFilter}
                                        onValueChange={(v) =>
                                            setSubmissionChannelFilter(v as 'all' | 'internal' | 'public')
                                        }
                                    >
                                        <SelectTrigger className="h-7 w-32 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="all">{t('common.all')}</SelectItem>
                                            <SelectItem value="internal">{t('views.forms.channelInternal')}</SelectItem>
                                            <SelectItem value="public">{t('views.forms.channelPublic')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        className="h-7 gap-1 text-xs"
                                        disabled={filteredSubmissions.length === 0}
                                        onClick={exportSubmissionsCsv}
                                    >
                                        <Download className="h-3.5 w-3.5" />
                                        <span>CSV</span>
                                    </Button>
                                </div>
                            )}
                        </CardHeader>
                        {filteredSubmissions.length === 0 ? (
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
                                            <th className="px-4 py-2.5 text-right">{t('common.actions')}</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-subtle)]">
                                        {filteredSubmissions.map((sub) => {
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
                                                                <span className="text-xs text-[var(--text-muted)]">
                                                                    —
                                                                </span>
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
                                                                variant={
                                                                    sub.channel === 'public' ? 'primary' : 'outline'
                                                                }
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
                                                    <td className="px-4 py-2.5 text-right">
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="ghost"
                                                            onClick={() => setResponseId(sub.id)}
                                                        >
                                                            {t('views.forms.viewResponse')}
                                                        </Button>
                                                    </td>
                                                </tr>
                                            );
                                        })}
                                    </tbody>
                                </table>
                            </div>
                        )}
                    </Card>
                )}
            </div>

            <FormBuilder
                preset={preset}
                open={builderOpen}
                onOpenChange={setBuilderOpen}
                project={project}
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
                                customFields: customFields.filter((field) =>
                                    isApplicableFormField(field, project.id, previewForm.issue_type_id),
                                ),
                            }}
                            previewMode
                        />
                    )}
                </DialogContent>
            </Dialog>

            <Dialog open={Boolean(response)} onOpenChange={(isOpen) => !isOpen && setResponseId(null)}>
                <DialogContent className="max-h-[90vh] max-w-2xl overflow-y-auto">
                    <DialogHeader>
                        <DialogTitle>
                            {t('views.forms.viewResponse')} · {responseForm?.title ?? `#${response?.project_form_id}`}
                        </DialogTitle>
                    </DialogHeader>
                    {response && Object.keys(response.payload).length > 0 ? (
                        <dl className="divide-y divide-[var(--border-subtle)]">
                            {Object.entries(response.payload).map(([key, value]) => (
                                <div key={key} className="space-y-1 py-2">
                                    <dt className="text-xs font-semibold">
                                        {responseForm?.fields_config.find((field) => field.field_key === key)?.label ??
                                            key}
                                    </dt>
                                    <dd className="text-sm break-words whitespace-pre-wrap">{displayAnswer(value)}</dd>
                                </div>
                            ))}
                        </dl>
                    ) : (
                        <p className="text-sm text-[var(--text-muted)]">{t('common.noResults')}</p>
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
