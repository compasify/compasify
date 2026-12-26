import { Link } from '@inertiajs/react';
import { CheckCircle2, Paperclip, Send, Upload, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon, PriorityIcon, ProjectAvatar } from '@/components/icons/JiraIcons';
import { CustomFieldInput } from '@/components/issues/CustomFieldRenderer';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { buildUploadHeaders } from '@/lib/http';
import type { FormChannel, FormFieldConfig, FormPerson, PublicFormSafeMetadata } from '@/types/views';
import { formDate, isPeopleField } from './formFields';

export interface FormSubmitSuccessPayload {
    issue: {
        id: number;
        key: string;
        url: string;
    };
    submission_id: number;
    routed_to: 'backlog' | 'inbox';
    confirmation_message?: string | null;
}

function buildInitialValues(fields: FormFieldConfig[]): Record<string, unknown> {
    const initial: Record<string, unknown> = {};
    for (const f of fields) {
        if (f.default_value !== undefined && f.default_value !== null) {
            initial[f.field_key] = f.default_value;
        }
    }
    return initial;
}

function toScalarString(v: unknown): string {
    if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') return String(v);
    return '';
}

function normalizePriority(value: unknown): string | null {
    if (typeof value !== 'string' && typeof value !== 'number') return null;
    const id = String(value).trim();
    return /^\+?\d+$/.test(id) ? id.replace(/^\+?0*(?=\d)/, '') : null;
}

function isEmpty(value: unknown): boolean {
    return value == null || (typeof value === 'string' && !value.trim()) || (Array.isArray(value) && !value.length);
}

function formatFileSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function FormRenderer({
    formTitle,
    formDescription,
    allowAttachments,
    confirmationMessage,
    fieldsConfig,
    issueType,
    projectInfo,
    channel,
    submitUrl,
    metadata,
    previewMode = false,
}: {
    formTitle: string;
    formDescription: string | null;
    allowAttachments: boolean;
    confirmationMessage: string | null;
    fieldsConfig: FormFieldConfig[];
    issueType: { name: string; icon: string; color: string; slug?: string };
    projectInfo: { name: string; key: string; avatar_color: string };
    channel: FormChannel;
    submitUrl: string;
    metadata: PublicFormSafeMetadata & {
        users?: FormPerson[];
    };
    previewMode?: boolean;
}) {
    const { t } = useTranslation();

    const configurableFields = useMemo(
        () =>
            [...fieldsConfig]
                .filter((field) => {
                    if (field.hidden) return false;
                    if (field.source === 'custom') {
                        const custom = metadata.customFields?.find(
                            (item) => item.id === field.custom_field_id || `cf_${item.id}` === field.field_key,
                        );
                        return Boolean(custom && (channel !== 'public' || !isPeopleField(custom.field_type)));
                    }
                    // Nothing to choose from yet, so asking would only show an empty question.
                    if (!field.required && field.field_key === 'component_ids' && !metadata.components?.length) {
                        return false;
                    }
                    if (!field.required && field.field_key === 'fix_version_ids' && !metadata.versions?.length) {
                        return false;
                    }
                    return channel !== 'public' || field.field_key !== 'assignee_id';
                })
                .sort((a, b) => a.order - b.order),
        [fieldsConfig, channel, metadata.customFields, metadata.components, metadata.versions],
    );

    const [values, setValues] = useState<Record<string, unknown>>(() => buildInitialValues(configurableFields));
    const visibleFields = configurableFields.filter(({ show_when: condition }) => {
        if (!condition) return true;
        const source = configurableFields.find((field) => field.field_key === condition.field_key && !field.show_when);
        if (!source) return false;
        const entered = values[source.field_key];
        const effective = isEmpty(entered) ? source.default_value : entered;
        if (condition.field_key === 'priority_id') {
            const priority = normalizePriority(effective);
            return priority !== null && priority === normalizePriority(condition.equals);
        }
        if (condition.field_key === 'start_date' || condition.field_key === 'due_date') {
            const date = formDate(effective);
            return Boolean(date && date === formDate(condition.equals));
        }
        if (typeof effective === 'boolean') {
            return String(effective) === condition.equals.trim().toLowerCase();
        }
        if (Array.isArray(effective)) {
            return effective.some((item) => String(item).trim() === condition.equals.trim());
        }
        return (
            (typeof effective === 'string' || typeof effective === 'number') &&
            String(effective).trim() === condition.equals.trim()
        );
    });
    const [files, setFiles] = useState<File[]>([]);
    const [labelDraft, setLabelDraft] = useState('');
    const [submitting, setSubmitting] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});
    const [submittedResult, setSubmittedResult] = useState<FormSubmitSuccessPayload | null>(null);

    useEffect(() => {
        setValues(buildInitialValues(configurableFields));
        setFiles([]);
        setErrors({});
        setSubmittedResult(null);
    }, [configurableFields]);

    const setFieldValue = (key: string, val: unknown) => {
        setValues((prev) => ({ ...prev, [key]: val }));
        if (errors[key]) {
            setErrors((prev) => {
                const next = { ...prev };
                delete next[key];
                return next;
            });
        }
    };

    const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
        const selected = e.target.files ? Array.from(e.target.files) : [];
        if (selected.length > 0) {
            setFiles((prev) => [...prev, ...selected]);
        }
        e.target.value = '';
    };

    const removeFile = (idx: number) => {
        setFiles((prev) => prev.filter((_, i) => i !== idx));
    };

    const resetForm = () => {
        setValues(buildInitialValues(configurableFields));
        setFiles([]);
        setErrors({});
        setSubmittedResult(null);
    };

    const handleSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (previewMode || submitting) return;

        const clientErrors: Record<string, string> = {};
        for (const field of visibleFields) {
            if (!field.required) continue;
            const value = values[field.field_key];
            if ((field.source === 'custom' && value === null) || (isEmpty(value) && isEmpty(field.default_value))) {
                clientErrors[field.field_key] = `${field.label} — ${t('views.forms.required')}`;
            }
        }
        if (Object.keys(clientErrors).length > 0) {
            setErrors(clientErrors);
            return;
        }

        setSubmitting(true);
        setErrors({});

        try {
            const formData = new FormData();
            const answers = Object.fromEntries(visibleFields.map(({ field_key }) => [field_key, values[field_key]]));
            formData.append('values', JSON.stringify(answers));
            for (const file of files) {
                formData.append('attachments[]', file);
            }

            const res = await fetch(submitUrl, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildUploadHeaders(),
                body: formData,
            });

            if (res.ok) {
                const data = (await res.json()) as FormSubmitSuccessPayload;
                setSubmittedResult(data);
                return;
            }

            if (res.status === 422) {
                const errBody = (await res.json().catch(() => null)) as {
                    message?: string;
                    errors?: Record<string, string[] | string>;
                } | null;
                const nextErrors: Record<string, string> = {};
                if (errBody?.errors) {
                    for (const [k, v] of Object.entries(errBody.errors)) {
                        nextErrors[k] = Array.isArray(v) ? v[0] : String(v);
                    }
                }
                setErrors(nextErrors);
                toast.error(errBody?.message || t('errors.serverErrorTitle'));
                return;
            }

            toast.error(t('errors.serverErrorTitle'));
        } catch {
            toast.error(t('errors.serverErrorTitle'));
        } finally {
            setSubmitting(false);
        }
    };

    if (submittedResult) {
        const customConfirm = submittedResult.confirmation_message || confirmationMessage;
        return (
            <div className="space-y-4 py-6 text-center" data-testid="form-submission-confirmation">
                <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-full bg-[var(--status-done-bg)] text-[var(--status-done-fg)]">
                    <CheckCircle2 className="h-6 w-6" />
                </div>
                <div className="space-y-1.5">
                    <h2 className="text-lg font-semibold text-[var(--text-primary)]">
                        {t('views.forms.submittedTitle')}
                    </h2>
                    <p className="text-sm text-[var(--text-secondary)]">
                        {customConfirm
                            ? customConfirm
                            : channel === 'internal'
                              ? t('views.forms.submittedDesc', { key: submittedResult.issue.key })
                              : t('views.forms.submittedPublicDesc')}
                    </p>
                </div>
                <div className="flex flex-wrap items-center justify-center gap-2 pt-2">
                    {channel === 'internal' && (
                        <Button asChild size="sm" data-testid="form-view-created-issue">
                            <Link href={submittedResult.issue.url}>
                                {t('views.forms.viewCreatedIssue', { key: submittedResult.issue.key })}
                            </Link>
                        </Button>
                    )}
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={resetForm}
                        data-testid="form-submit-another"
                    >
                        {t('views.forms.submitAnother')}
                    </Button>
                </div>
            </div>
        );
    }

    const renderFieldInput = (field: FormFieldConfig) => {
        const val = values[field.field_key];

        if (field.source === 'custom') {
            const cf = (metadata.customFields ?? []).find(
                (c) => c.id === field.custom_field_id || `cf_${c.id}` === field.field_key,
            );
            if (!cf) {
                return (
                    <Input
                        value={typeof val === 'string' ? val : ''}
                        onChange={(e) => setFieldValue(field.field_key, e.target.value)}
                    />
                );
            }
            return (
                <CustomFieldInput
                    field={cf}
                    value={val ?? null}
                    onChange={(next) => setFieldValue(field.field_key, next)}
                    users={channel === 'internal' ? (metadata.users ?? []) : []}
                />
            );
        }

        switch (field.field_key) {
            case 'summary':
                return (
                    <Input
                        value={typeof val === 'string' ? val : ''}
                        onChange={(e) => setFieldValue('summary', e.target.value)}
                        placeholder={t('globalCreate.summaryPlaceholder')}
                        required={field.required}
                        data-testid="form-input-summary"
                    />
                );

            case 'description':
                return (
                    <Textarea
                        rows={4}
                        value={typeof val === 'string' ? val : ''}
                        onChange={(e) => setFieldValue('description', e.target.value)}
                        data-testid="form-input-description"
                    />
                );

            case 'priority_id': {
                const priorities = metadata.priorities ?? [];
                return (
                    <Select
                        value={normalizePriority(val) ?? '__none__'}
                        onValueChange={(next) =>
                            setFieldValue('priority_id', next === '__none__' ? null : Number(next))
                        }
                    >
                        <SelectTrigger data-testid="form-input-priority">
                            <SelectValue placeholder={t('ui.selectPriority')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="__none__">{t('common.none')}</SelectItem>
                            {priorities.map((p) => (
                                <SelectItem key={p.id} value={String(p.id)}>
                                    <span className="inline-flex items-center gap-2">
                                        <PriorityIcon slug={p.slug} color={p.color} size={14} />
                                        <span>{p.name}</span>
                                    </span>
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                );
            }

            case 'assignee_id': {
                const users = metadata.users ?? [];
                return (
                    <Select
                        value={toScalarString(val) || '__none__'}
                        onValueChange={(next) =>
                            setFieldValue('assignee_id', next === '__none__' ? null : Number(next))
                        }
                    >
                        <SelectTrigger data-testid="form-input-assignee">
                            <SelectValue placeholder={t('ui.selectAssignee')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="__none__">{t('globalCreate.unassigned')}</SelectItem>
                            {users.map((u) => (
                                <SelectItem key={u.id} value={String(u.id)}>
                                    {u.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                );
            }

            case 'start_date':
            case 'due_date':
                return (
                    <Input
                        type="date"
                        value={formDate(val)}
                        onChange={(e) => setFieldValue(field.field_key, e.target.value || null)}
                        data-testid={`form-input-${field.field_key}`}
                    />
                );

            case 'story_points':
                return (
                    <Input
                        type="number"
                        min={0}
                        step="0.5"
                        value={typeof val === 'number' || typeof val === 'string' ? String(val) : ''}
                        onChange={(e) =>
                            setFieldValue('story_points', e.target.value === '' ? null : Number(e.target.value))
                        }
                        data-testid="form-input-story_points"
                    />
                );

            case 'labels': {
                const selected = Array.isArray(val) ? val.map(String) : [];
                const presetLabels = metadata.labels ?? [];
                const addLabel = () => {
                    const trimmed = labelDraft.trim();
                    if (!trimmed) return;
                    if (!selected.includes(trimmed)) {
                        setFieldValue('labels', [...selected, trimmed]);
                    }
                    setLabelDraft('');
                };
                return (
                    <div className="space-y-2">
                        {presetLabels.length > 0 && (
                            <div className="flex flex-wrap gap-1.5">
                                {presetLabels.map((lbl) => {
                                    const active = selected.includes(lbl.name);
                                    return (
                                        <button
                                            key={lbl.id}
                                            type="button"
                                            onClick={() =>
                                                setFieldValue(
                                                    'labels',
                                                    active
                                                        ? selected.filter((x) => x !== lbl.name)
                                                        : [...selected, lbl.name],
                                                )
                                            }
                                            className={`rounded border px-2 py-0.5 text-xs transition-colors cursor-pointer ${
                                                active
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] text-[var(--text-secondary)]'
                                            }`}
                                        >
                                            {lbl.name}
                                        </button>
                                    );
                                })}
                            </div>
                        )}
                        <div className="flex flex-wrap gap-1">
                            {selected
                                .filter((name) => !presetLabels.some((l) => l.name === name))
                                .map((tag) => (
                                    <Badge key={tag} variant="outline" className="gap-1 text-xs">
                                        {tag}
                                        <button
                                            type="button"
                                            onClick={() =>
                                                setFieldValue(
                                                    'labels',
                                                    selected.filter((x) => x !== tag),
                                                )
                                            }
                                            className="hover:text-[var(--danger-fg)] cursor-pointer"
                                        >
                                            ×
                                        </button>
                                    </Badge>
                                ))}
                        </div>
                        <Input
                            value={labelDraft}
                            onChange={(e) => setLabelDraft(e.target.value)}
                            onKeyDown={(e) => {
                                if (e.key === 'Enter' || e.key === ',') {
                                    e.preventDefault();
                                    addLabel();
                                }
                            }}
                            onBlur={addLabel}
                            placeholder={t('ui.addTagPlaceholder')}
                            className="h-8 text-xs"
                        />
                    </div>
                );
            }

            case 'component_ids': {
                const components = metadata.components ?? [];
                const selected = Array.isArray(val) ? val.map(Number) : [];
                return (
                    <div className="flex flex-wrap gap-1.5">
                        {components.length === 0 ? (
                            <span className="text-xs text-[var(--text-muted)]">{t('common.none')}</span>
                        ) : (
                            components.map((comp) => {
                                const active = selected.includes(comp.id);
                                return (
                                    <button
                                        key={comp.id}
                                        type="button"
                                        onClick={() =>
                                            setFieldValue(
                                                'component_ids',
                                                active ? selected.filter((x) => x !== comp.id) : [...selected, comp.id],
                                            )
                                        }
                                        className={`rounded border px-2.5 py-1 text-xs transition-colors cursor-pointer ${
                                            active
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'border-[var(--border-default)] text-[var(--text-secondary)]'
                                        }`}
                                    >
                                        {comp.name}
                                    </button>
                                );
                            })
                        )}
                    </div>
                );
            }

            case 'fix_version_ids': {
                const versions = metadata.versions ?? [];
                const selected = Array.isArray(val) ? val.map(Number) : [];
                return (
                    <div className="flex flex-wrap gap-1.5">
                        {versions.length === 0 ? (
                            <span className="text-xs text-[var(--text-muted)]">{t('common.none')}</span>
                        ) : (
                            versions.map((ver) => {
                                const active = selected.includes(ver.id);
                                return (
                                    <button
                                        key={ver.id}
                                        type="button"
                                        onClick={() =>
                                            setFieldValue(
                                                'fix_version_ids',
                                                active ? selected.filter((x) => x !== ver.id) : [...selected, ver.id],
                                            )
                                        }
                                        className={`rounded border px-2.5 py-1 text-xs transition-colors cursor-pointer ${
                                            active
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'border-[var(--border-default)] text-[var(--text-secondary)]'
                                        }`}
                                    >
                                        {ver.name}
                                    </button>
                                );
                            })
                        )}
                    </div>
                );
            }

            case 'reporter_email':
                return (
                    <Input
                        type="email"
                        value={typeof val === 'string' ? val : ''}
                        onChange={(e) => setFieldValue('reporter_email', e.target.value)}
                        required={field.required}
                        data-testid="form-input-reporter_email"
                    />
                );

            default:
                return (
                    <Input
                        value={typeof val === 'string' ? val : ''}
                        onChange={(e) => setFieldValue(field.field_key, e.target.value)}
                        required={field.required}
                        data-testid={`form-input-${field.field_key}`}
                    />
                );
        }
    };

    return (
        <div className="space-y-5">
            <div className="space-y-2 border-b border-[var(--border-default)] pb-4">
                <div className="flex flex-wrap items-center gap-2">
                    <ProjectAvatar
                        projectKey={projectInfo.key}
                        name={projectInfo.name}
                        color={projectInfo.avatar_color}
                        size="xs"
                    />
                    <span className="text-xs font-medium text-[var(--text-muted)]">
                        {projectInfo.name} ({projectInfo.key})
                    </span>
                    <Badge variant="outline" className="gap-1 text-[11px]">
                        <IssueTypeIcon slug={issueType.slug} icon={issueType.icon} color={issueType.color} size={12} />
                        <span>{issueType.name}</span>
                    </Badge>
                </div>
                <h1
                    className="text-xl font-bold tracking-tight text-[var(--text-primary)]"
                    data-testid="form-render-title"
                >
                    {formTitle}
                </h1>
                {formDescription && <p className="text-sm text-[var(--text-secondary)]">{formDescription}</p>}
            </div>

            <form onSubmit={handleSubmit} className="space-y-4">
                {visibleFields.map((field) => (
                    <div
                        key={field.id || field.field_key}
                        role="group"
                        aria-labelledby={`form-question-${field.field_key}`}
                        className="space-y-1.5"
                    >
                        <Label id={`form-question-${field.field_key}`} className="flex items-center gap-1 text-sm">
                            <span>{field.label}</span>
                            {field.required && <span className="text-[var(--danger-fg)]">*</span>}
                        </Label>
                        {renderFieldInput(field)}
                        {field.help_text && <p className="text-xs text-[var(--text-muted)]">{field.help_text}</p>}
                        {errors[field.field_key] && (
                            <p className="text-xs text-[var(--danger-fg)]">{errors[field.field_key]}</p>
                        )}
                    </div>
                ))}

                {errors.custom_fields && <p className="text-xs text-[var(--danger-fg)]">{errors.custom_fields}</p>}

                {allowAttachments && (
                    <div className="space-y-2 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5">
                        <div className="flex items-center justify-between gap-2">
                            <div className="space-y-0.5">
                                <Label className="flex items-center gap-1.5 text-sm">
                                    <Paperclip className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                    <span>{t('views.forms.attachments')}</span>
                                </Label>
                                <p className="text-xs text-[var(--text-muted)]">{t('views.forms.attachmentsHint')}</p>
                            </div>
                            <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]">
                                <Upload className="h-3.5 w-3.5" />
                                <span>{t('common.upload')}</span>
                                <input
                                    type="file"
                                    multiple
                                    className="sr-only"
                                    onChange={handleFileChange}
                                    data-testid="form-attachments-input"
                                />
                            </label>
                        </div>

                        {files.length > 0 && (
                            <ul className="space-y-1.5 pt-1">
                                {files.map((file, idx) => (
                                    <li
                                        key={`${file.name}-${idx}`}
                                        className="flex items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1.5 text-xs"
                                    >
                                        <span className="truncate font-medium">{file.name}</span>
                                        <div className="flex items-center gap-2 shrink-0">
                                            <span className="text-[var(--text-muted)]">
                                                {formatFileSize(file.size)}
                                            </span>
                                            <button
                                                type="button"
                                                onClick={() => removeFile(idx)}
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                                aria-label={t('common.remove')}
                                            >
                                                <X className="h-3.5 w-3.5" />
                                            </button>
                                        </div>
                                    </li>
                                ))}
                            </ul>
                        )}
                        {errors.attachments && <p className="text-xs text-[var(--danger-fg)]">{errors.attachments}</p>}
                    </div>
                )}

                <div className="flex justify-end pt-2">
                    <Button
                        type="submit"
                        disabled={submitting || previewMode}
                        className="gap-1.5"
                        data-testid="form-submit-btn"
                    >
                        <Send className="h-3.5 w-3.5" />
                        <span>{submitting ? t('views.forms.submitting') : t('views.forms.submitButton')}</span>
                    </Button>
                </div>
            </form>
        </div>
    );
}
