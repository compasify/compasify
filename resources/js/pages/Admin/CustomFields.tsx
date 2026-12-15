import { Head, router, usePage } from '@inertiajs/react';
import { Plus, SlidersHorizontal, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { IssueTypeDto } from '@/types/issue';
import type { CustomFieldDto, CustomFieldType } from '@/types/search';
import type { Organization, Project } from '@/types/org';

interface CustomFieldsPageProps extends SharedPageProps {
    organization: Organization;
    customFields: CustomFieldDto[];
    projects: Project[];
    issueTypes: IssueTypeDto[];
    canManage: boolean;
}

const CUSTOM_FIELD_TYPES: CustomFieldType[] = [
    'short_text',
    'paragraph',
    'number',
    'date',
    'datetime',
    'single_select',
    'multi_select',
    'checkbox',
    'radio',
    'user_picker',
    'multi_user_picker',
    'url',
    'labels',
];

export default function AdminCustomFields() {
    const { t } = useTranslation();
    const { customFields, projects, issueTypes, canManage } = usePage<CustomFieldsPageProps>().props;

    const [open, setOpen] = useState(false);
    const [editing, setEditing] = useState<CustomFieldDto | null>(null);
    const [name, setName] = useState('');
    const [fieldKey, setFieldKey] = useState('');
    const [fieldType, setFieldType] = useState<CustomFieldType>('short_text');
    const [description, setDescription] = useState('');
    const [optionsCsv, setOptionsCsv] = useState('');
    const [ctxProjectIds, setCtxProjectIds] = useState<number[]>([]);
    const [ctxTypeIds, setCtxTypeIds] = useState<number[]>([]);
    const [ctxRequired, setCtxRequired] = useState(false);

    const openCreate = () => {
        setEditing(null);
        setName('');
        setFieldKey('');
        setFieldType('short_text');
        setDescription('');
        setOptionsCsv('');
        setCtxProjectIds([]);
        setCtxTypeIds([]);
        setCtxRequired(false);
        setOpen(true);
    };

    const openEdit = (cf: CustomFieldDto) => {
        setEditing(cf);
        setName(cf.name);
        setFieldKey(cf.field_key);
        setFieldType(cf.field_type);
        setDescription(cf.description ?? '');
        setOptionsCsv(Array.isArray(cf.options) ? cf.options.join(', ') : '');
        const firstCtx = cf.contexts?.[0];
        setCtxProjectIds(firstCtx?.project_ids ?? []);
        setCtxTypeIds(firstCtx?.issue_type_ids ?? []);
        setCtxRequired(firstCtx?.is_required ?? false);
        setOpen(true);
    };

    const handleSubmit = () => {
        if (!name.trim()) return;
        const options = optionsCsv
            .split(',')
            .map((s) => s.trim())
            .filter(Boolean);
        const contexts = [
            {
                project_ids: ctxProjectIds.length > 0 ? ctxProjectIds : null,
                issue_type_ids: ctxTypeIds.length > 0 ? ctxTypeIds : null,
                default_value: null,
                is_required: ctxRequired,
            },
        ];

        if (editing) {
            router.patch(
                `/admin/custom-fields/${editing.id}`,
                {
                    name: name.trim(),
                    description: description.trim() || null,
                    options,
                    contexts,
                },
                { onSuccess: () => setOpen(false) },
            );
        } else {
            router.post(
                '/admin/custom-fields',
                {
                    name: name.trim(),
                    field_key: fieldKey.trim() || null,
                    field_type: fieldType,
                    description: description.trim() || null,
                    options,
                    contexts,
                },
                { onSuccess: () => setOpen(false) },
            );
        }
    };

    return (
        <OrgAdminLayout>
            <Head title={t('search.admin.customFieldsTitle')} />

            <div className="mx-auto max-w-5xl space-y-5 px-4 py-6 sm:px-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="text-xl font-semibold text-[var(--text-primary)]">
                            {t('search.admin.customFieldsTitle')}
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('search.admin.customFieldsSubtitle')}</p>
                    </div>
                    {canManage && (
                        <Button size="sm" onClick={openCreate} className="gap-1.5 text-xs">
                            <Plus className="h-3.5 w-3.5" />
                            {t('search.admin.newCustomField')}
                        </Button>
                    )}
                </div>

                <div className="divide-y divide-[var(--border-subtle)] rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xs">
                    {customFields.length === 0 ? (
                        <EmptyState
                            variant="generic"
                            title={t('ui.noCustomFields')}
                            description={t('search.admin.customFieldsSubtitle')}
                            actionLabel={canManage ? t('search.admin.newCustomField') : undefined}
                            onAction={canManage ? openCreate : undefined}
                            className="border-0"
                        />
                    ) : (
                        customFields.map((cf) => (
                            <div key={cf.id} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
                                <div className="space-y-1">
                                    <div className="flex items-center gap-2">
                                        <SlidersHorizontal className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                        <span className="text-sm font-semibold text-[var(--text-primary)]">
                                            {cf.name}
                                        </span>
                                        <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-muted)]">
                                            cf[{cf.id}] · {cf.field_key}
                                        </span>
                                        <span className="rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--accent-fg)]">
                                            {cf.field_type}
                                        </span>
                                    </div>
                                    {cf.description && (
                                        <p className="text-xs text-[var(--text-secondary)]">{cf.description}</p>
                                    )}
                                    <div className="text-[11px] text-[var(--text-muted)]">
                                        {t('ui.contextsCount', { count: cf.contexts?.length ?? 0 })}
                                        {cf.contexts?.some((c) => c.is_required) && ` · ${t('ui.requiredBadge')}`}
                                    </div>
                                </div>

                                {canManage && (
                                    <div className="flex items-center gap-1.5">
                                        <Button
                                            size="sm"
                                            variant="outline"
                                            onClick={() => openEdit(cf)}
                                            className="h-7 text-xs"
                                        >
                                            {t('common.edit')}
                                        </Button>
                                        <Button
                                            size="sm"
                                            variant="ghost"
                                            aria-label={t('common.delete')}
                                            title={t('common.delete')}
                                            className="h-7 w-7 p-0 text-rose-500"
                                            onClick={() =>
                                                router.delete(`/admin/custom-fields/${cf.id}`, { preserveScroll: true })
                                            }
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                )}
                            </div>
                        ))
                    )}
                </div>
            </div>

            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>
                            {editing ? `${t('common.edit')}: ${editing.name}` : t('search.admin.newCustomField')}
                        </DialogTitle>
                    </DialogHeader>
                    <div className="space-y-3 text-xs">
                        <div className="grid grid-cols-2 gap-2">
                            <div>
                                <label className="mb-1 block font-medium">{t('search.admin.fieldName')}</label>
                                <Input value={name} onChange={(e) => setName(e.target.value)} />
                            </div>
                            {!editing && (
                                <div>
                                    <label className="mb-1 block font-medium">{t('search.admin.fieldKey')}</label>
                                    <Input
                                        value={fieldKey}
                                        onChange={(e) => setFieldKey(e.target.value)}
                                        placeholder="severity"
                                        className="font-mono"
                                    />
                                </div>
                            )}
                        </div>

                        {!editing && (
                            <div>
                                <label className="mb-1 block font-medium">{t('search.admin.fieldType')}</label>
                                <Select value={fieldType} onValueChange={(val) => setFieldType(val as CustomFieldType)}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {CUSTOM_FIELD_TYPES.map((ft) => (
                                            <SelectItem key={ft} value={ft}>
                                                {ft}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        <div>
                            <label className="mb-1 block font-medium">{t('common.description')}</label>
                            <Input value={description} onChange={(e) => setDescription(e.target.value)} />
                        </div>

                        {(fieldType === 'single_select' ||
                            fieldType === 'multi_select' ||
                            fieldType === 'checkbox' ||
                            fieldType === 'radio') && (
                            <div>
                                <label className="mb-1 block font-medium">{t('search.admin.optionsLabel')}</label>
                                <Input
                                    value={optionsCsv}
                                    onChange={(e) => setOptionsCsv(e.target.value)}
                                    placeholder={t('ui.customFieldOptionsExample')}
                                />
                            </div>
                        )}

                        <div className="space-y-2 rounded-lg bg-[var(--bg-subtle)] p-3">
                            <div className="font-semibold">
                                {t('search.admin.contexts')} {t('ui.emptyMeansGlobal')}
                            </div>
                            <div className="flex flex-wrap gap-1.5">
                                {projects.map((p) => {
                                    const checked = ctxProjectIds.includes(p.id);
                                    return (
                                        <label
                                            key={p.id}
                                            className="inline-flex items-center gap-1 rounded bg-[var(--bg-surface)] px-2 py-0.5"
                                        >
                                            <input
                                                type="checkbox"
                                                checked={checked}
                                                onChange={(e) =>
                                                    setCtxProjectIds((prev) =>
                                                        e.target.checked
                                                            ? [...prev, p.id]
                                                            : prev.filter((x) => x !== p.id),
                                                    )
                                                }
                                            />
                                            <span>{p.key}</span>
                                        </label>
                                    );
                                })}
                            </div>
                            <div className="flex flex-wrap gap-1.5">
                                {issueTypes.map((it) => {
                                    const checked = ctxTypeIds.includes(it.id);
                                    return (
                                        <label
                                            key={it.id}
                                            className="inline-flex items-center gap-1 rounded bg-[var(--bg-surface)] px-2 py-0.5"
                                        >
                                            <input
                                                type="checkbox"
                                                checked={checked}
                                                onChange={(e) =>
                                                    setCtxTypeIds((prev) =>
                                                        e.target.checked
                                                            ? [...prev, it.id]
                                                            : prev.filter((x) => x !== it.id),
                                                    )
                                                }
                                            />
                                            <span>{it.name}</span>
                                        </label>
                                    );
                                })}
                            </div>
                            <label className="flex items-center gap-2 pt-1">
                                <input
                                    type="checkbox"
                                    checked={ctxRequired}
                                    onChange={(e) => setCtxRequired(e.target.checked)}
                                />
                                <span>{t('search.admin.required')}</span>
                            </label>
                        </div>

                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button size="sm" onClick={handleSubmit}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </OrgAdminLayout>
    );
}
