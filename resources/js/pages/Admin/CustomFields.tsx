import { Head, router, usePage } from '@inertiajs/react';
import { Plus, SlidersHorizontal, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    SettingsCard,
    SettingsField,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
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
    const [deleteTarget, setDeleteTarget] = useState<CustomFieldDto | null>(null);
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

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/custom-fields/${deleteTarget.id}`, { preserveScroll: true });
        setDeleteTarget(null);
    };

    return (
        <OrgAdminLayout>
            <Head title={t('search.admin.customFieldsTitle')} />
            <SettingsPageHeader
                icon={SlidersHorizontal}
                title={t('search.admin.customFieldsTitle')}
                subtitle={t('search.admin.customFieldsSubtitle')}
            />

            {customFields.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('ui.noCustomFields')}
                    description={t('search.admin.customFieldsSubtitle')}
                    actionLabel={canManage ? t('search.admin.newCustomField') : undefined}
                    onAction={canManage ? openCreate : undefined}
                />
            ) : (
                <SettingsCard
                    title={t('search.admin.allCustomFields')}
                    count={customFields.length}
                    action={
                        canManage && (
                            <Button type="button" size="sm" onClick={openCreate}>
                                <Plus className="h-4 w-4" />
                                {t('search.admin.newCustomField')}
                            </Button>
                        )
                    }
                >
                    <SettingsRows>
                        {customFields.map((cf) => (
                            <SettingsRow
                                key={cf.id}
                                icon={SlidersHorizontal}
                                title={cf.name}
                                meta={
                                    <>
                                        <span className="text-xs font-normal text-[var(--text-muted)]">
                                            {t(`search.admin.fieldTypes.${cf.field_type}`)}
                                        </span>
                                        {cf.contexts?.some((c) => c.is_required) && (
                                            <Badge>{t('ui.requiredBadge')}</Badge>
                                        )}
                                    </>
                                }
                                description={
                                    <>
                                        {cf.description && (
                                            <p className="text-[var(--text-secondary)]">{cf.description}</p>
                                        )}
                                        <p>
                                            <span className="font-mono">
                                                cf[{cf.id}] · {cf.field_key}
                                            </span>{' '}
                                            · {t('ui.contextsCount', { count: cf.contexts?.length ?? 0 })}
                                        </p>
                                    </>
                                }
                                actions={
                                    canManage && (
                                        <>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                aria-label={`${t('common.edit')}: ${cf.name}`}
                                                onClick={() => openEdit(cf)}
                                            >
                                                {t('common.edit')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={`${t('common.delete')}: ${cf.name}`}
                                                title={t('common.delete')}
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                onClick={() => setDeleteTarget(cf)}
                                            >
                                                <Trash2 className="h-4 w-4" />
                                            </Button>
                                        </>
                                    )
                                }
                            />
                        ))}
                    </SettingsRows>
                </SettingsCard>
            )}

            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing ? `${t('common.edit')}: ${editing.name}` : t('search.admin.newCustomField')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    <div className="space-y-4">
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField
                                id="custom-field-name"
                                label={t('search.admin.fieldName')}
                                className={editing ? 'sm:col-span-2' : undefined}
                            >
                                <Input id="custom-field-name" value={name} onChange={(e) => setName(e.target.value)} />
                            </SettingsField>
                            {!editing && (
                                <SettingsField id="custom-field-key" label={t('search.admin.fieldKey')}>
                                    <Input
                                        id="custom-field-key"
                                        value={fieldKey}
                                        onChange={(e) => setFieldKey(e.target.value)}
                                        placeholder="severity"
                                        className="font-mono"
                                    />
                                </SettingsField>
                            )}
                        </div>

                        {!editing && (
                            <SettingsField id="custom-field-type" label={t('search.admin.fieldType')}>
                                <Select value={fieldType} onValueChange={(val) => setFieldType(val as CustomFieldType)}>
                                    <SelectTrigger id="custom-field-type">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {CUSTOM_FIELD_TYPES.map((ft) => (
                                            <SelectItem key={ft} value={ft}>
                                                {t(`search.admin.fieldTypes.${ft}`)}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        )}

                        <SettingsField id="custom-field-description" label={t('common.description')}>
                            <Input
                                id="custom-field-description"
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                            />
                        </SettingsField>

                        {(fieldType === 'single_select' ||
                            fieldType === 'multi_select' ||
                            fieldType === 'checkbox' ||
                            fieldType === 'radio') && (
                            <SettingsField id="custom-field-options" label={t('search.admin.optionsLabel')}>
                                <Input
                                    id="custom-field-options"
                                    value={optionsCsv}
                                    onChange={(e) => setOptionsCsv(e.target.value)}
                                    placeholder={t('ui.customFieldOptionsExample')}
                                />
                            </SettingsField>
                        )}

                        <div className="space-y-3 border-t border-[var(--border-subtle)] pt-4">
                            <p className="text-xs font-semibold text-[var(--text-secondary)]">
                                {t('search.admin.contexts')}{' '}
                                <span className="font-normal text-[var(--text-muted)]">{t('ui.emptyMeansGlobal')}</span>
                            </p>
                            <ContextChoices
                                label={t('nav.projects')}
                                items={projects.map((p) => ({ id: p.id, label: p.key }))}
                                selected={ctxProjectIds}
                                onChange={setCtxProjectIds}
                            />
                            <ContextChoices
                                label={t('projects.issueTypesTitle')}
                                items={issueTypes.map((it) => ({ id: it.id, label: it.name }))}
                                selected={ctxTypeIds}
                                onChange={setCtxTypeIds}
                            />
                        </div>

                        <label className="flex cursor-pointer items-center gap-2 border-t border-[var(--border-subtle)] pt-4 text-sm">
                            <Checkbox checked={ctxRequired} onCheckedChange={(v) => setCtxRequired(Boolean(v))} />
                            <span>{t('search.admin.required')}</span>
                        </label>

                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="button" onClick={handleSubmit}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <ConfirmDialog
                open={deleteTarget !== null}
                onOpenChange={(next) => !next && setDeleteTarget(null)}
                title={deleteTarget ? `${t('common.delete')}: ${deleteTarget.name}` : ''}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={confirmDelete}
            />
        </OrgAdminLayout>
    );
}

function ContextChoices({
    label,
    items,
    selected,
    onChange,
}: {
    label: string;
    items: { id: number; label: string }[];
    selected: number[];
    onChange: (ids: number[]) => void;
}) {
    if (items.length === 0) return null;

    return (
        <div role="group" aria-label={label}>
            <p className="text-xs text-[var(--text-muted)]">{label}</p>
            <div className="mt-1 flex flex-wrap gap-x-4">
                {items.map((item) => (
                    <label key={item.id} className="inline-flex cursor-pointer items-center gap-2 py-1.5 text-sm">
                        <Checkbox
                            checked={selected.includes(item.id)}
                            onCheckedChange={(v) =>
                                onChange(v ? [...selected, item.id] : selected.filter((id) => id !== item.id))
                            }
                        />
                        <span>{item.label}</span>
                    </label>
                ))}
            </div>
        </div>
    );
}
