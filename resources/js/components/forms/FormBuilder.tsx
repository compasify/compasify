import { router } from '@inertiajs/react';
import { ArrowDown, ArrowUp, GripVertical, Plus, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { FormRenderer } from '@/components/forms/FormRenderer';
import { IssueTypeIcon, PriorityIcon } from '@/components/icons/JiraIcons';
import { CustomFieldInput } from '@/components/issues/CustomFieldRenderer';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { ComponentDto, IssueTypeDto, LabelDto, PriorityDto, VersionDto } from '@/types/issue';
import type { Project } from '@/types/org';
import type { CustomFieldDto } from '@/types/search';
import type { FormFieldConfig, FormPerson, ProjectFormDto } from '@/types/views';
import { formDate, isApplicableFormField, isPeopleField } from './formFields';

interface StandardFieldOption {
    key: string;
    label: string;
    internalOnly?: boolean;
}

function getStandardFieldOptions(
    t: (key: Parameters<ReturnType<typeof useTranslation>['t']>[0]) => string,
): StandardFieldOption[] {
    return [
        { key: 'summary', label: t('globalCreate.summaryLabel') },
        { key: 'description', label: t('issues.description') },
        { key: 'priority_id', label: t('issues.priority') },
        { key: 'assignee_id', label: t('issues.assignee'), internalOnly: true },
        { key: 'start_date', label: t('issues.startDate') },
        { key: 'due_date', label: t('issues.dueDate') },
        { key: 'story_points', label: t('issues.storyPoints') },
        { key: 'labels', label: t('issues.labels') },
        { key: 'component_ids', label: t('issues.components') },
        { key: 'fix_version_ids', label: t('issues.fixVersions') },
        { key: 'reporter_name', label: t('common.name') },
        { key: 'reporter_email', label: t('common.email') },
    ];
}

function makeStarterFields(
    t: (key: Parameters<ReturnType<typeof useTranslation>['t']>[0]) => string,
): FormFieldConfig[] {
    return [
        {
            id: 'std_summary',
            source: 'standard',
            field_key: 'summary',
            custom_field_id: null,
            label: t('globalCreate.summaryLabel'),
            help_text: null,
            required: true,
            hidden: false,
            default_value: null,
            order: 0,
        },
        {
            id: 'std_description',
            source: 'standard',
            field_key: 'description',
            custom_field_id: null,
            label: t('issues.description'),
            help_text: null,
            required: false,
            hidden: false,
            default_value: null,
            order: 1,
        },
        {
            id: 'std_priority_id',
            source: 'standard',
            field_key: 'priority_id',
            custom_field_id: null,
            label: t('issues.priority'),
            help_text: null,
            required: false,
            hidden: false,
            default_value: null,
            order: 2,
        },
    ];
}

function toScalarString(v: unknown): string {
    if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') return String(v);
    return '';
}

function reindexFields(items: FormFieldConfig[]): FormFieldConfig[] {
    return items.map((item, idx) => ({ ...item, order: idx }));
}

const presets = {
    feature: ['story', 'labels', 'due_date'],
    bug: ['bug', 'component_ids', 'fix_version_ids'],
    incident: ['incident', 'start_date', 'component_ids'],
    review: ['task', 'due_date', 'labels'],
    change: ['task', 'start_date', 'due_date', 'component_ids'],
} as const;
const conditionSourceKeys = [
    'summary',
    'description',
    'priority_id',
    'start_date',
    'due_date',
    'story_points',
    'labels',
    'reporter_name',
    'reporter_email',
];
export type FormPreset = keyof typeof presets | 'blank';

export function FormBuilder({
    preset = 'blank',
    open,
    onOpenChange,
    project,
    form,
    issueTypes,
    priorities,
    users,
    labels,
    components,
    versions,
    customFields,
    onSaved,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    project: Pick<Project, 'id' | 'name' | 'key' | 'avatar_color'>;
    form: ProjectFormDto | null;
    preset?: FormPreset;
    issueTypes: IssueTypeDto[];
    priorities: PriorityDto[];
    users: FormPerson[];
    labels: LabelDto[];
    components: ComponentDto[];
    versions: VersionDto[];
    customFields: CustomFieldDto[];
    onSaved?: () => void;
}) {
    const { t } = useTranslation();
    const validIssueTypes = useMemo(
        () => issueTypes.filter((it) => !it.is_subtask && it.hierarchy_level > 0),
        [issueTypes],
    );
    const standardOptions = useMemo(() => getStandardFieldOptions(t), [t]);

    const [title, setTitle] = useState('');
    const [description, setDescription] = useState('');
    const [issueTypeId, setIssueTypeId] = useState<string>('');
    const [defaultReporterId, setDefaultReporterId] = useState<string>('__none__');
    const [confirmationMessage, setConfirmationMessage] = useState('');
    const [allowAttachments, setAllowAttachments] = useState(true);
    const [internalEnabled, setInternalEnabled] = useState(true);
    const [publicEnabled, setPublicEnabled] = useState(false);
    const [routeToInbox, setRouteToInbox] = useState(false);
    const [isActive, setIsActive] = useState(true);
    const [fields, setFields] = useState<FormFieldConfig[]>([]);
    const [preview, setPreview] = useState<'internal' | 'public' | null>(null);
    const [dragIdx, setDragIdx] = useState<number | null>(null);
    const [submitting, setSubmitting] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    useEffect(() => {
        if (!open) return;
        setErrors({});
        setPreview(null);
        setDragIdx(null);
        if (form) {
            setTitle(form.title);
            setDescription(form.description ?? '');
            setIssueTypeId(String(form.issue_type_id));
            setDefaultReporterId(form.default_reporter_id ? String(form.default_reporter_id) : '__none__');
            setConfirmationMessage(form.confirmation_message ?? '');
            setAllowAttachments(form.allow_attachments);
            setInternalEnabled(form.internal_enabled);
            setPublicEnabled(form.public_enabled);
            setRouteToInbox(form.route_to_inbox);
            setIsActive(form.is_active);
            setFields(reindexFields([...(form.fields_config ?? [])].sort((a, b) => a.order - b.order)));
        } else {
            const [slug, ...extras] = preset === 'blank' ? ['task'] : presets[preset];
            const issueType =
                validIssueTypes.find((it) => it.slug === slug) ??
                validIssueTypes.find((it) => it.slug === 'task') ??
                validIssueTypes[0];
            setTitle(preset === 'blank' ? '' : t(`projectUi.${preset}`));
            const hint = preset === 'blank' ? '' : t(`projectUi.${preset}Hint`);
            setDescription(hint);
            setIssueTypeId(String(issueType?.id ?? ''));
            setDefaultReporterId('__none__');
            setConfirmationMessage('');
            setAllowAttachments(true);
            setInternalEnabled(true);
            setPublicEnabled(false);
            setRouteToInbox(false);
            setIsActive(true);
            const starter = makeStarterFields(t);
            if (hint) {
                starter[1].required = true;
                starter[1].help_text = hint;
            }
            for (const key of extras) {
                const opt = standardOptions.find((o) => o.key === key);
                if (!opt) continue;
                starter.push({
                    ...starter[2],
                    id: `std_${key}`,
                    field_key: opt.key,
                    label: opt.label,
                    order: starter.length,
                });
            }
            setFields(starter);
        }
    }, [open, form, validIssueTypes, t, preset, standardOptions]);

    const usedKeys = useMemo(() => new Set(fields.map((f) => f.field_key)), [fields]);

    const availableStandardOptions = useMemo(
        () => standardOptions.filter((opt) => !usedKeys.has(opt.key) && (internalEnabled || !opt.internalOnly)),
        [internalEnabled, standardOptions, usedKeys],
    );

    const applicableCustomFields = customFields.filter((field) =>
        isApplicableFormField(field, project.id, Number(issueTypeId)),
    );
    const availableCustomFields = applicableCustomFields.filter(
        (field) => !usedKeys.has(`cf_${field.id}`) && (internalEnabled || !isPeopleField(field.field_type)),
    );

    const addStandardField = (key: string) => {
        if (!key || usedKeys.has(key)) return;
        const opt = availableStandardOptions.find((o) => o.key === key);
        if (!opt) return;
        setFields((prev) =>
            reindexFields([
                ...prev,
                {
                    id: `std_${key}`,
                    source: 'standard',
                    field_key: key,
                    custom_field_id: null,
                    label: opt.label,
                    help_text: null,
                    required: key === 'summary',
                    hidden: false,
                    default_value: null,
                    order: prev.length,
                },
            ]),
        );
    };

    const addCustomField = (cfIdStr: string) => {
        const cfId = Number(cfIdStr);
        if (!cfId || usedKeys.has(`cf_${cfId}`)) return;
        const cf = availableCustomFields.find((c) => c.id === cfId);
        if (!cf) return;
        setFields((prev) =>
            reindexFields([
                ...prev,
                {
                    id: `cf_${cf.id}`,
                    source: 'custom',
                    field_key: `cf_${cf.id}`,
                    custom_field_id: cf.id,
                    label: cf.name,
                    help_text: cf.description ?? null,
                    required: Boolean(cf.is_required),
                    hidden: false,
                    default_value: cf.default_value ?? null,
                    order: prev.length,
                },
            ]),
        );
    };

    const updateField = (index: number, patch: Partial<FormFieldConfig>) => {
        setFields((prev) => prev.map((f, i) => (i === index ? { ...f, ...patch } : f)));
    };

    const removeField = (index: number) => {
        setFields((prev) => {
            const removed = prev[index];
            return reindexFields(
                prev
                    .filter((_, i) => i !== index)
                    .map((item) =>
                        item.show_when?.field_key === removed.field_key ? { ...item, show_when: null } : item,
                    ),
            );
        });
    };

    const moveField = (index: number, delta: -1 | 1) => {
        const target = index + delta;
        if (target < 0 || target >= fields.length) return;
        setFields((prev) => {
            const copy = [...prev];
            const [item] = copy.splice(index, 1);
            copy.splice(target, 0, item);
            return reindexFields(copy);
        });
    };

    const handleDrop = (targetIdx: number) => {
        if (dragIdx === null || dragIdx === targetIdx) {
            setDragIdx(null);
            return;
        }
        setFields((prev) => {
            const copy = [...prev];
            const [item] = copy.splice(dragIdx, 1);
            copy.splice(targetIdx, 0, item);
            return reindexFields(copy);
        });
        setDragIdx(null);
    };

    const handleSubmit = (e: React.FormEvent) => {
        e.preventDefault();
        if (!title.trim() || !issueTypeId || submitting) return;

        setSubmitting(true);
        setErrors({});

        const payload = {
            title: title.trim(),
            description: description.trim() || null,
            issue_type_id: Number(issueTypeId),
            default_reporter_id: defaultReporterId === '__none__' ? null : Number(defaultReporterId),
            confirmation_message: confirmationMessage.trim() || null,
            allow_attachments: allowAttachments,
            internal_enabled: internalEnabled,
            public_enabled: publicEnabled,
            route_to_inbox: routeToInbox,
            is_active: isActive,
            fields_config: reindexFields(fields),
        };

        const options = {
            preserveScroll: true,
            onSuccess: () => {
                toast.success(form ? t('views.forms.formUpdated') : t('views.forms.formCreated'));
                onOpenChange(false);
                onSaved?.();
            },
            onError: (errs: Record<string, string>) => {
                setErrors(errs);
                const first = Object.values(errs)[0];
                if (typeof first === 'string' && first) {
                    toast.error(first);
                }
            },
            onFinish: () => setSubmitting(false),
        };

        const requestPayload = payload as unknown as Record<string, never>;
        if (form) {
            router.patch(`/projects/${project.id}/forms/${form.id}`, requestPayload, options);
        } else {
            router.post(`/projects/${project.id}/forms`, requestPayload, options);
        }
    };

    const renderDefaultValueInput = (field: FormFieldConfig, index: number) => {
        if (field.source === 'custom') {
            const cf = customFields.find((c) => c.id === field.custom_field_id || `cf_${c.id}` === field.field_key);
            if (!cf) {
                return (
                    <Input
                        value={typeof field.default_value === 'string' ? field.default_value : ''}
                        onChange={(e) => updateField(index, { default_value: e.target.value || null })}
                        placeholder={t('views.forms.defaultValue')}
                        className="h-8 text-xs"
                    />
                );
            }
            return (
                <CustomFieldInput
                    field={cf}
                    value={field.default_value ?? null}
                    onChange={(next) => updateField(index, { default_value: next })}
                    users={users}
                />
            );
        }

        switch (field.field_key) {
            case 'priority_id':
                return (
                    <Select
                        value={toScalarString(field.default_value) || '__none__'}
                        onValueChange={(val) =>
                            updateField(index, { default_value: val === '__none__' ? null : Number(val) })
                        }
                    >
                        <SelectTrigger className="h-8 text-xs">
                            <SelectValue placeholder={t('ui.selectPriority')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="__none__">{t('common.none')}</SelectItem>
                            {priorities.map((p) => (
                                <SelectItem key={p.id} value={String(p.id)}>
                                    <span className="inline-flex items-center gap-1.5">
                                        <PriorityIcon slug={p.slug} color={p.color} size={13} />
                                        <span>{p.name}</span>
                                    </span>
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                );

            case 'assignee_id':
                return (
                    <Select
                        value={toScalarString(field.default_value) || '__none__'}
                        onValueChange={(val) =>
                            updateField(index, { default_value: val === '__none__' ? null : Number(val) })
                        }
                    >
                        <SelectTrigger className="h-8 text-xs">
                            <SelectValue placeholder={t('ui.selectAssignee')} />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="__none__">{t('common.none')}</SelectItem>
                            {users.map((u) => (
                                <SelectItem key={u.id} value={String(u.id)}>
                                    {u.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                );

            case 'start_date':
            case 'due_date':
                return (
                    <Input
                        type="date"
                        value={formDate(field.default_value)}
                        onChange={(e) => updateField(index, { default_value: e.target.value || null })}
                        className="h-8 text-xs"
                    />
                );

            case 'story_points':
                return (
                    <Input
                        type="number"
                        min={0}
                        step="0.5"
                        value={
                            typeof field.default_value === 'number' || typeof field.default_value === 'string'
                                ? String(field.default_value)
                                : ''
                        }
                        onChange={(e) =>
                            updateField(index, {
                                default_value: e.target.value === '' ? null : Number(e.target.value),
                            })
                        }
                        className="h-8 text-xs"
                    />
                );

            case 'labels': {
                const selected = Array.isArray(field.default_value) ? field.default_value.map(String) : [];
                return (
                    <div className="flex flex-wrap gap-1.5">
                        {labels.map((lbl) => {
                            const active = selected.includes(lbl.name);
                            return (
                                <button
                                    key={lbl.id}
                                    type="button"
                                    onClick={() =>
                                        updateField(index, {
                                            default_value: active
                                                ? selected.filter((x) => x !== lbl.name)
                                                : [...selected, lbl.name],
                                        })
                                    }
                                    className={`rounded border px-2 py-0.5 text-[11px] transition-colors cursor-pointer ${
                                        active
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'border-[var(--border-default)] text-[var(--text-secondary)]'
                                    }`}
                                >
                                    {lbl.name}
                                </button>
                            );
                        })}
                        {labels.length === 0 && (
                            <Input
                                value={selected.join(', ')}
                                onChange={(e) =>
                                    updateField(index, {
                                        default_value: e.target.value
                                            .split(',')
                                            .map((s) => s.trim())
                                            .filter(Boolean),
                                    })
                                }
                                placeholder={t('globalCreate.labelsPlaceholder')}
                                className="h-8 text-xs"
                            />
                        )}
                    </div>
                );
            }

            case 'component_ids': {
                const selected = Array.isArray(field.default_value) ? field.default_value.map(Number) : [];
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
                                            updateField(index, {
                                                default_value: active
                                                    ? selected.filter((x) => x !== comp.id)
                                                    : [...selected, comp.id],
                                            })
                                        }
                                        className={`rounded border px-2 py-0.5 text-[11px] transition-colors cursor-pointer ${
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
                const selected = Array.isArray(field.default_value) ? field.default_value.map(Number) : [];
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
                                            updateField(index, {
                                                default_value: active
                                                    ? selected.filter((x) => x !== ver.id)
                                                    : [...selected, ver.id],
                                            })
                                        }
                                        className={`rounded border px-2 py-0.5 text-[11px] transition-colors cursor-pointer ${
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

            case 'description':
                return (
                    <Textarea
                        rows={2}
                        value={typeof field.default_value === 'string' ? field.default_value : ''}
                        onChange={(e) => updateField(index, { default_value: e.target.value || null })}
                        placeholder={t('views.forms.defaultValue')}
                        className="text-xs"
                    />
                );

            default:
                return (
                    <Input
                        value={typeof field.default_value === 'string' ? field.default_value : ''}
                        onChange={(e) => updateField(index, { default_value: e.target.value || null })}
                        placeholder={t('views.forms.defaultValue')}
                        className="h-8 text-xs"
                    />
                );
        }
    };

    const previewIssueType = validIssueTypes.find((item) => item.id === Number(issueTypeId));

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-3xl max-h-[90vh] overflow-y-auto" data-testid="form-builder-dialog">
                <DialogHeader>
                    <DialogTitle>{form ? t('views.forms.editForm') : t('views.forms.newForm')}</DialogTitle>
                    <DialogDescription>{t('views.forms.subtitle')}</DialogDescription>
                </DialogHeader>

                {preview && previewIssueType ? (
                    <div className="space-y-4">
                        <div className="flex flex-wrap gap-2">
                            <Button type="button" variant="outline" onClick={() => setPreview(null)}>
                                {t('common.edit')}
                            </Button>
                            {(['internal', 'public'] as const).map((channel) => (
                                <Button
                                    key={channel}
                                    type="button"
                                    variant={channel === preview ? 'default' : 'outline'}
                                    onClick={() => setPreview(channel)}
                                >
                                    {t(
                                        channel === 'internal'
                                            ? 'views.forms.channelInternal'
                                            : 'views.forms.channelPublic',
                                    )}
                                </Button>
                            ))}
                        </div>
                        <FormRenderer
                            key={preview}
                            formTitle={title}
                            formDescription={description}
                            allowAttachments={allowAttachments}
                            confirmationMessage={confirmationMessage}
                            fieldsConfig={fields}
                            projectInfo={project}
                            issueType={previewIssueType}
                            channel={preview}
                            submitUrl=""
                            metadata={{
                                priorities,
                                users,
                                labels,
                                components,
                                versions,
                                customFields: applicableCustomFields,
                            }}
                            previewMode
                        />
                    </div>
                ) : (
                    <form onSubmit={handleSubmit} className="space-y-5">
                        <div className="grid gap-4 sm:grid-cols-2">
                            <div className="space-y-1.5 sm:col-span-2">
                                <Label htmlFor="form-builder-title">{t('views.forms.formTitle')}</Label>
                                <Input
                                    id="form-builder-title"
                                    value={title}
                                    onChange={(e) => setTitle(e.target.value)}
                                    required
                                    data-testid="form-builder-title-input"
                                />
                                {errors.title && <p className="text-xs text-[var(--danger-fg)]">{errors.title}</p>}
                            </div>

                            <div className="space-y-1.5">
                                <Label>{t('views.forms.issueType')}</Label>
                                <Select value={issueTypeId} onValueChange={setIssueTypeId}>
                                    <SelectTrigger data-testid="form-builder-issue-type">
                                        <SelectValue placeholder={t('common.selectPlaceholder')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {validIssueTypes.map((it) => (
                                            <SelectItem key={it.id} value={String(it.id)}>
                                                <span className="inline-flex items-center gap-2">
                                                    <IssueTypeIcon
                                                        slug={it.slug}
                                                        icon={it.icon}
                                                        color={it.color}
                                                        size={14}
                                                    />
                                                    <span>{it.name}</span>
                                                </span>
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                {errors.issue_type_id && (
                                    <p className="text-xs text-[var(--danger-fg)]">{errors.issue_type_id}</p>
                                )}
                            </div>

                            <div className="space-y-1.5">
                                <Label>{t('views.forms.defaultReporter')}</Label>
                                <Select value={defaultReporterId} onValueChange={setDefaultReporterId}>
                                    <SelectTrigger data-testid="form-builder-default-reporter">
                                        <SelectValue placeholder={t('ui.selectUser')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__none__">{t('common.none')}</SelectItem>
                                        {users.map((u) => (
                                            <SelectItem key={u.id} value={String(u.id)}>
                                                {u.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>

                            <div className="space-y-1.5 sm:col-span-2">
                                <Label htmlFor="form-builder-desc">{t('views.forms.description')}</Label>
                                <Textarea
                                    id="form-builder-desc"
                                    rows={2}
                                    value={description}
                                    onChange={(e) => setDescription(e.target.value)}
                                    data-testid="form-builder-description-input"
                                />
                            </div>

                            <div className="space-y-1.5 sm:col-span-2">
                                <Label htmlFor="form-builder-confirm">{t('views.forms.confirmationMessage')}</Label>
                                <Input
                                    id="form-builder-confirm"
                                    value={confirmationMessage}
                                    onChange={(e) => setConfirmationMessage(e.target.value)}
                                    data-testid="form-builder-confirmation-input"
                                />
                            </div>
                        </div>

                        <div className="grid gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 sm:grid-cols-2">
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>{t('views.forms.isActive')}</span>
                                <Switch
                                    checked={isActive}
                                    onCheckedChange={setIsActive}
                                    data-testid="form-builder-active-switch"
                                />
                            </label>
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>{t('views.forms.allowAttachments')}</span>
                                <Switch
                                    checked={allowAttachments}
                                    onCheckedChange={setAllowAttachments}
                                    data-testid="form-builder-attachments-switch"
                                />
                            </label>
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>{t('views.forms.internalEnabled')}</span>
                                <Switch
                                    checked={internalEnabled}
                                    onCheckedChange={setInternalEnabled}
                                    data-testid="form-builder-internal-switch"
                                />
                            </label>
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>{t('views.forms.publicEnabled')}</span>
                                <Switch
                                    checked={publicEnabled}
                                    onCheckedChange={setPublicEnabled}
                                    data-testid="form-builder-public-switch"
                                />
                            </label>
                            <label className="flex items-center justify-between gap-2 text-xs sm:col-span-2">
                                <span>{t('views.forms.routeToInbox')}</span>
                                <Switch
                                    checked={routeToInbox}
                                    onCheckedChange={setRouteToInbox}
                                    data-testid="form-builder-inbox-switch"
                                />
                            </label>
                        </div>

                        <div className="space-y-3">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <h3 className="text-sm font-semibold">{t('views.forms.fieldsBuilder')}</h3>
                                <div className="flex flex-wrap items-center gap-2">
                                    <Select value="" onValueChange={addStandardField}>
                                        <SelectTrigger
                                            className="h-8 w-[190px] text-xs"
                                            data-testid="form-builder-add-standard"
                                        >
                                            <span className="inline-flex items-center gap-1.5">
                                                <Plus className="h-3.5 w-3.5" />
                                                <span>{t('views.forms.addStandardField')}</span>
                                            </span>
                                        </SelectTrigger>
                                        <SelectContent>
                                            {availableStandardOptions.length === 0 ? (
                                                <SelectItem value="__empty__" disabled>
                                                    {t('common.noResults')}
                                                </SelectItem>
                                            ) : (
                                                availableStandardOptions.map((opt) => (
                                                    <SelectItem key={opt.key} value={opt.key}>
                                                        {opt.label}
                                                        {opt.internalOnly
                                                            ? ` (${t('views.forms.channelInternal')})`
                                                            : ''}
                                                    </SelectItem>
                                                ))
                                            )}
                                        </SelectContent>
                                    </Select>

                                    <Select value="" onValueChange={addCustomField}>
                                        <SelectTrigger
                                            className="h-8 w-[190px] text-xs"
                                            data-testid="form-builder-add-custom"
                                        >
                                            <span className="inline-flex items-center gap-1.5">
                                                <Plus className="h-3.5 w-3.5" />
                                                <span>{t('views.forms.addCustomField')}</span>
                                            </span>
                                        </SelectTrigger>
                                        <SelectContent>
                                            {availableCustomFields.length === 0 ? (
                                                <SelectItem value="__empty__" disabled>
                                                    {t('common.noResults')}
                                                </SelectItem>
                                            ) : (
                                                availableCustomFields.map((cf) => (
                                                    <SelectItem key={cf.id} value={String(cf.id)}>
                                                        {cf.name}
                                                        {isPeopleField(cf.field_type)
                                                            ? ` (${t('views.forms.channelInternal')})`
                                                            : ''}
                                                    </SelectItem>
                                                ))
                                            )}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            {errors.fields_config && (
                                <p className="text-xs text-[var(--danger-fg)]">{errors.fields_config}</p>
                            )}

                            {(availableStandardOptions.length > 0 || availableCustomFields.length > 0) && (
                                <div className="flex flex-wrap items-center gap-1.5 rounded-md border border-dashed border-[var(--border-default)] bg-[var(--bg-subtle)]/40 p-2">
                                    <span className="text-[11px] font-medium text-[var(--text-muted)] mr-1">
                                        {t('views.forms.dragPaletteHint')}:
                                    </span>
                                    {availableStandardOptions.map((opt) => (
                                        <button
                                            key={`palette-std-${opt.key}`}
                                            type="button"
                                            draggable
                                            onDragStart={(e) => {
                                                e.dataTransfer.setData('text/x-compasify-field', `std:${opt.key}`);
                                                e.dataTransfer.effectAllowed = 'copy';
                                            }}
                                            onClick={() => addStandardField(opt.key)}
                                            className="inline-flex items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--bg-canvas)] px-2 py-0.5 text-[11px] text-[var(--text-secondary)] hover:border-[var(--accent-primary)] hover:text-[var(--accent-fg)] cursor-grab"
                                        >
                                            <Plus className="h-3 w-3" />
                                            <span>{opt.label}</span>
                                        </button>
                                    ))}
                                    {availableCustomFields.map((cf) => (
                                        <button
                                            key={`palette-cf-${cf.id}`}
                                            type="button"
                                            draggable
                                            onDragStart={(e) => {
                                                e.dataTransfer.setData('text/x-compasify-field', `cf:${cf.id}`);
                                                e.dataTransfer.effectAllowed = 'copy';
                                            }}
                                            onClick={() => addCustomField(String(cf.id))}
                                            className="inline-flex items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--bg-canvas)] px-2 py-0.5 text-[11px] text-[var(--text-secondary)] hover:border-[var(--accent-primary)] hover:text-[var(--accent-fg)] cursor-grab"
                                        >
                                            <Plus className="h-3 w-3" />
                                            <span>{cf.name}</span>
                                        </button>
                                    ))}
                                </div>
                            )}

                            <div
                                className="space-y-2.5"
                                onDragOver={(e) => {
                                    if (e.dataTransfer.types.includes('text/x-compasify-field')) {
                                        e.preventDefault();
                                        e.dataTransfer.dropEffect = 'copy';
                                    }
                                }}
                                onDrop={(e) => {
                                    const token = e.dataTransfer.getData('text/x-compasify-field');
                                    if (!token) return;
                                    e.preventDefault();
                                    if (token.startsWith('std:')) addStandardField(token.slice(4));
                                    else if (token.startsWith('cf:')) addCustomField(token.slice(3));
                                }}
                            >
                                {fields.map((field, idx) => {
                                    const condition = field.show_when;
                                    const custom = customFields.find(
                                        (item) =>
                                            item.id === field.custom_field_id || `cf_${item.id}` === field.field_key,
                                    );
                                    const internalOnly =
                                        field.field_key === 'assignee_id' ||
                                        (custom && isPeopleField(custom.field_type));
                                    const usedAsCondition = fields.some(
                                        (item) => item.show_when?.field_key === field.field_key,
                                    );
                                    const candidates = fields.filter((item) => {
                                        if (item === field || item.hidden || item.show_when) return false;
                                        if (item.source === 'custom') {
                                            const cf = customFields.find(
                                                (c) => c.id === item.custom_field_id || `cf_${c.id}` === item.field_key,
                                            );
                                            return !cf || !isPeopleField(cf.field_type);
                                        }
                                        return conditionSourceKeys.includes(item.field_key);
                                    });
                                    const conditionSourceCustom = condition
                                        ? customFields.find((c) => `cf_${c.id}` === condition.field_key)
                                        : undefined;
                                    return (
                                        <div
                                            key={field.id || field.field_key}
                                            onDragOver={(e) => {
                                                if (dragIdx !== null) e.preventDefault();
                                            }}
                                            onDrop={() => handleDrop(idx)}
                                            className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 space-y-2.5"
                                            data-testid={`form-builder-field-${field.field_key}`}
                                        >
                                            <div className="flex items-center justify-between gap-2">
                                                <div className="flex items-center gap-2">
                                                    <span
                                                        draggable
                                                        onDragStart={(event) => {
                                                            event.dataTransfer.setData('text/plain', field.field_key);
                                                            event.dataTransfer.effectAllowed = 'move';
                                                            setDragIdx(idx);
                                                        }}
                                                        onDragEnd={() => setDragIdx(null)}
                                                    >
                                                        <GripVertical className="h-4 w-4 text-[var(--text-muted)] cursor-grab" />
                                                    </span>
                                                    <Badge variant="outline" className="font-mono text-[10px]">
                                                        {field.field_key}
                                                    </Badge>
                                                    {internalOnly && (
                                                        <Badge variant="outline" className="text-[10px]">
                                                            {t('views.forms.channelInternal')}
                                                        </Badge>
                                                    )}
                                                    <Badge
                                                        variant={field.source === 'custom' ? 'primary' : 'outline'}
                                                        className="text-[10px]"
                                                    >
                                                        {field.source === 'custom'
                                                            ? t('common.custom')
                                                            : t('common.system')}
                                                    </Badge>
                                                </div>

                                                <div className="flex items-center gap-1">
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        className="h-7 w-7"
                                                        disabled={idx === 0}
                                                        onClick={() => moveField(idx, -1)}
                                                        aria-label={t('ui.moveUp')}
                                                    >
                                                        <ArrowUp className="h-3.5 w-3.5" />
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        className="h-7 w-7"
                                                        disabled={idx === fields.length - 1}
                                                        onClick={() => moveField(idx, 1)}
                                                        aria-label={t('ui.moveDown')}
                                                    >
                                                        <ArrowDown className="h-3.5 w-3.5" />
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        className="h-7 w-7 text-[var(--danger-fg)]"
                                                        disabled={field.field_key === 'summary'}
                                                        onClick={() => removeField(idx)}
                                                        aria-label={t('common.remove')}
                                                    >
                                                        <Trash2 className="h-3.5 w-3.5" />
                                                    </Button>
                                                </div>
                                            </div>

                                            <div className="grid gap-2.5 sm:grid-cols-2">
                                                <div className="space-y-1">
                                                    <Label className="text-xs">{t('views.forms.fieldLabel')}</Label>
                                                    <Input
                                                        value={field.label}
                                                        onChange={(e) => updateField(idx, { label: e.target.value })}
                                                        required
                                                        className="h-8 text-xs"
                                                    />
                                                </div>
                                                <div className="space-y-1">
                                                    <Label className="text-xs">{t('views.forms.helpText')}</Label>
                                                    <Input
                                                        value={field.help_text ?? ''}
                                                        onChange={(e) =>
                                                            updateField(idx, { help_text: e.target.value || null })
                                                        }
                                                        className="h-8 text-xs"
                                                    />
                                                </div>
                                                <div className="space-y-1 sm:col-span-2">
                                                    <Label className="text-xs">{t('views.forms.defaultValue')}</Label>
                                                    {renderDefaultValueInput(field, idx)}
                                                </div>
                                                {!field.hidden &&
                                                    !usedAsCondition &&
                                                    field.field_key !== 'summary' &&
                                                    candidates.length > 0 && (
                                                        <>
                                                            <div className="space-y-1 text-xs">
                                                                <Label className="text-xs">
                                                                    {t('views.forms.showWhen')}
                                                                </Label>
                                                                <Select
                                                                    value={condition?.field_key || '__always__'}
                                                                    onValueChange={(val) => {
                                                                        const field_key =
                                                                            val === '__always__' ? '' : val;
                                                                        updateField(idx, {
                                                                            show_when: field_key
                                                                                ? { field_key, equals: '' }
                                                                                : null,
                                                                        });
                                                                    }}
                                                                >
                                                                    <SelectTrigger className="h-8 text-xs">
                                                                        <SelectValue />
                                                                    </SelectTrigger>
                                                                    <SelectContent>
                                                                        <SelectItem value="__always__">
                                                                            {t('views.forms.alwaysVisible')}
                                                                        </SelectItem>
                                                                        {candidates.map((candidate) => (
                                                                            <SelectItem
                                                                                key={candidate.field_key}
                                                                                value={candidate.field_key}
                                                                            >
                                                                                {candidate.label}
                                                                            </SelectItem>
                                                                        ))}
                                                                    </SelectContent>
                                                                </Select>
                                                            </div>
                                                            {condition && (
                                                                <label className="space-y-1 text-xs">
                                                                    <span>{t('views.forms.conditionEquals')}</span>
                                                                    {condition.field_key === 'priority_id' ? (
                                                                        <Select
                                                                            value={condition.equals || '__none__'}
                                                                            onValueChange={(val) =>
                                                                                updateField(idx, {
                                                                                    show_when: {
                                                                                        ...condition,
                                                                                        equals:
                                                                                            val === '__none__'
                                                                                                ? ''
                                                                                                : val,
                                                                                    },
                                                                                })
                                                                            }
                                                                        >
                                                                            <SelectTrigger className="h-8 text-xs">
                                                                                <SelectValue />
                                                                            </SelectTrigger>
                                                                            <SelectContent>
                                                                                <SelectItem value="__none__">
                                                                                    {t('ui.selectPriority')}
                                                                                </SelectItem>
                                                                                {priorities.map((item) => (
                                                                                    <SelectItem
                                                                                        key={item.id}
                                                                                        value={String(item.id)}
                                                                                    >
                                                                                        {item.name}
                                                                                    </SelectItem>
                                                                                ))}
                                                                            </SelectContent>
                                                                        </Select>
                                                                    ) : conditionSourceCustom?.field_type ===
                                                                      'checkbox' ? (
                                                                        <Select
                                                                            value={condition.equals || '__none__'}
                                                                            onValueChange={(val) =>
                                                                                updateField(idx, {
                                                                                    show_when: {
                                                                                        ...condition,
                                                                                        equals:
                                                                                            val === '__none__'
                                                                                                ? ''
                                                                                                : val,
                                                                                    },
                                                                                })
                                                                            }
                                                                        >
                                                                            <SelectTrigger className="h-8 text-xs">
                                                                                <SelectValue />
                                                                            </SelectTrigger>
                                                                            <SelectContent>
                                                                                <SelectItem value="__none__">
                                                                                    {t('common.select')}
                                                                                </SelectItem>
                                                                                <SelectItem value="true">
                                                                                    true
                                                                                </SelectItem>
                                                                                <SelectItem value="false">
                                                                                    false
                                                                                </SelectItem>
                                                                            </SelectContent>
                                                                        </Select>
                                                                    ) : conditionSourceCustom &&
                                                                      conditionSourceCustom.options.length > 0 ? (
                                                                        <Select
                                                                            value={condition.equals || '__none__'}
                                                                            onValueChange={(val) =>
                                                                                updateField(idx, {
                                                                                    show_when: {
                                                                                        ...condition,
                                                                                        equals:
                                                                                            val === '__none__'
                                                                                                ? ''
                                                                                                : val,
                                                                                    },
                                                                                })
                                                                            }
                                                                        >
                                                                            <SelectTrigger className="h-8 text-xs">
                                                                                <SelectValue />
                                                                            </SelectTrigger>
                                                                            <SelectContent>
                                                                                <SelectItem value="__none__">
                                                                                    {t('common.select')}
                                                                                </SelectItem>
                                                                                {conditionSourceCustom.options.map(
                                                                                    (opt) => (
                                                                                        <SelectItem
                                                                                            key={opt}
                                                                                            value={opt}
                                                                                        >
                                                                                            {opt}
                                                                                        </SelectItem>
                                                                                    ),
                                                                                )}
                                                                            </SelectContent>
                                                                        </Select>
                                                                    ) : (
                                                                        <Input
                                                                            required
                                                                            maxLength={500}
                                                                            className="h-8 text-xs"
                                                                            value={condition.equals}
                                                                            type={
                                                                                condition.field_key.endsWith('_date') ||
                                                                                conditionSourceCustom?.field_type ===
                                                                                    'date'
                                                                                    ? 'date'
                                                                                    : 'text'
                                                                            }
                                                                            onChange={(event) =>
                                                                                updateField(idx, {
                                                                                    show_when: {
                                                                                        ...condition,
                                                                                        equals: event.target.value,
                                                                                    },
                                                                                })
                                                                            }
                                                                        />
                                                                    )}
                                                                </label>
                                                            )}
                                                        </>
                                                    )}
                                            </div>

                                            <div className="flex flex-wrap items-center gap-4 pt-1">
                                                <label className="inline-flex items-center gap-2 text-xs cursor-pointer">
                                                    <Checkbox
                                                        checked={field.field_key === 'summary' || field.required}
                                                        disabled={field.field_key === 'summary'}
                                                        onCheckedChange={(checked) =>
                                                            updateField(idx, { required: Boolean(checked) })
                                                        }
                                                    />
                                                    <span>{t('views.forms.required')}</span>
                                                </label>
                                                <label className="inline-flex items-center gap-2 text-xs cursor-pointer">
                                                    <Checkbox
                                                        checked={field.hidden}
                                                        disabled={usedAsCondition || Boolean(condition)}
                                                        onCheckedChange={(checked) =>
                                                            updateField(idx, { hidden: Boolean(checked) })
                                                        }
                                                    />
                                                    <span>{t('views.forms.hidden')}</span>
                                                </label>
                                            </div>
                                        </div>
                                    );
                                })}
                            </div>
                        </div>

                        <div className="flex justify-end gap-2 border-t border-[var(--border-default)] pt-4">
                            <Button
                                type="button"
                                variant="outline"
                                disabled={!previewIssueType}
                                onClick={() => setPreview(internalEnabled || !publicEnabled ? 'internal' : 'public')}
                            >
                                {t('projects.attachmentsPage.preview')}
                            </Button>
                            <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting} data-testid="form-builder-submit">
                                {submitting ? t('common.saving') : form ? t('common.save') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                )}
            </DialogContent>
        </Dialog>
    );
}
