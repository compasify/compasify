import { router } from '@inertiajs/react';
import { ArrowDown, ArrowUp, GripVertical, Plus, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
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
import type { UserSummary } from '@/types/auth';
import type { ComponentDto, IssueTypeDto, LabelDto, PriorityDto, VersionDto } from '@/types/issue';
import type { CustomFieldDto } from '@/types/search';
import type { FormFieldConfig, ProjectFormDto } from '@/types/views';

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

export function FormBuilder({
    open,
    onOpenChange,
    projectId,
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
    projectId: number;
    form: ProjectFormDto | null;
    issueTypes: IssueTypeDto[];
    priorities: PriorityDto[];
    users: UserSummary[];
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
    const [dragIdx, setDragIdx] = useState<number | null>(null);
    const [submitting, setSubmitting] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    useEffect(() => {
        if (!open) return;
        setErrors({});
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
            setTitle('');
            setDescription('');
            setIssueTypeId(validIssueTypes[0] ? String(validIssueTypes[0].id) : '');
            setDefaultReporterId('__none__');
            setConfirmationMessage('');
            setAllowAttachments(true);
            setInternalEnabled(true);
            setPublicEnabled(false);
            setRouteToInbox(false);
            setIsActive(true);
            setFields(makeStarterFields(t));
        }
    }, [open, form, validIssueTypes, t]);

    const usedKeys = useMemo(() => new Set(fields.map((f) => f.field_key)), [fields]);

    const availableStandardOptions = useMemo(
        () => standardOptions.filter((opt) => !usedKeys.has(opt.key)),
        [standardOptions, usedKeys],
    );

    const availableCustomFields = useMemo(
        () => customFields.filter((cf) => !usedKeys.has(`cf_${cf.id}`)),
        [customFields, usedKeys],
    );

    const addStandardField = (key: string) => {
        if (!key || usedKeys.has(key)) return;
        const opt = standardOptions.find((o) => o.key === key);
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
        const cf = customFields.find((c) => c.id === cfId);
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
        setFields((prev) => reindexFields(prev.filter((_, i) => i !== index)));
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
            router.patch(`/projects/${projectId}/forms/${form.id}`, requestPayload, options);
        } else {
            router.post(`/projects/${projectId}/forms`, requestPayload, options);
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
                        value={typeof field.default_value === 'string' ? field.default_value.slice(0, 10) : ''}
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

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-3xl max-h-[90vh] overflow-y-auto" data-testid="form-builder-dialog">
                <DialogHeader>
                    <DialogTitle>{form ? t('views.forms.editForm') : t('views.forms.newForm')}</DialogTitle>
                    <DialogDescription>{t('views.forms.subtitle')}</DialogDescription>
                </DialogHeader>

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
                                                    {opt.internalOnly ? ` (${t('views.forms.channelInternal')})` : ''}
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

                        <div className="space-y-2.5">
                            {fields.map((field, idx) => (
                                <div
                                    key={field.id || field.field_key}
                                    draggable
                                    onDragStart={() => setDragIdx(idx)}
                                    onDragOver={(e) => e.preventDefault()}
                                    onDrop={() => handleDrop(idx)}
                                    className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 space-y-2.5"
                                    data-testid={`form-builder-field-${field.field_key}`}
                                >
                                    <div className="flex items-center justify-between gap-2">
                                        <div className="flex items-center gap-2">
                                            <GripVertical className="h-4 w-4 text-[var(--text-muted)] cursor-grab" />
                                            <Badge variant="outline" className="font-mono text-[10px]">
                                                {field.field_key}
                                            </Badge>
                                            <Badge
                                                variant={field.source === 'custom' ? 'primary' : 'outline'}
                                                className="text-[10px]"
                                            >
                                                {field.source === 'custom' ? t('common.custom') : t('common.system')}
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
                                    </div>

                                    <div className="flex flex-wrap items-center gap-4 pt-1">
                                        <label className="inline-flex items-center gap-2 text-xs cursor-pointer">
                                            <Checkbox
                                                checked={field.required}
                                                onCheckedChange={(checked) =>
                                                    updateField(idx, { required: Boolean(checked) })
                                                }
                                            />
                                            <span>{t('views.forms.required')}</span>
                                        </label>
                                        <label className="inline-flex items-center gap-2 text-xs cursor-pointer">
                                            <Checkbox
                                                checked={field.hidden}
                                                onCheckedChange={(checked) =>
                                                    updateField(idx, { hidden: Boolean(checked) })
                                                }
                                            />
                                            <span>{t('views.forms.hidden')}</span>
                                        </label>
                                    </div>
                                </div>
                            ))}
                        </div>
                    </div>

                    <div className="flex justify-end gap-2 border-t border-[var(--border-default)] pt-4">
                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={submitting} data-testid="form-builder-submit">
                            {submitting ? t('common.saving') : form ? t('common.save') : t('common.create')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
