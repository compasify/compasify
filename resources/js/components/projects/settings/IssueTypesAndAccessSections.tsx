import { Link, router, useForm } from '@inertiajs/react';
import {
    ArrowDown,
    ArrowUp,
    Check,
    ChevronDown,
    ChevronUp,
    ExternalLink,
    Globe,
    Lock,
    Plus,
    Search,
    ShieldAlert,
    Tag,
    Trash2,
    UserPlus,
    X,
} from 'lucide-react';
import { type ReactNode, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import {
    SettingsBody,
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsRow,
    SettingsRows,
    SettingsSaveBar,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { type TranslationKey, useTranslation } from '@/i18n';
import {
    DEFAULT_CONTEXT_FIELDS,
    DEFAULT_HIDDEN_FIELDS,
    DETAILS_SYSTEM_FIELDS,
    normalizeDetailsFieldKey,
} from '@/lib/issueLayout';
import type { UserSummary } from '@/types/auth';
import type { IssueTypeDto } from '@/types/issue';
import type {
    GroupDto,
    Project,
    ProjectAccessLevel,
    ProjectAccessRequestDto,
    ProjectCategory,
    ProjectCustomFieldDto,
    ProjectRole,
    ProjectWorkflowSummaryDto,
    RoleAssignmentDto,
    WorkTypeSettingEntry,
} from '@/types/org';

function normalizeSavedFieldList(raw: readonly string[] | undefined, fallback: readonly string[]): string[] {
    if (!raw) return [...fallback];
    const out: string[] = [];
    const seen = new Set<string>();
    for (const item of raw) {
        const normalized = normalizeDetailsFieldKey(item);
        if (!normalized || seen.has(normalized)) continue;
        seen.add(normalized);
        out.push(normalized);
    }
    return out;
}

function reorderList(list: readonly string[], index: number, delta: -1 | 1): string[] {
    const nextIndex = index + delta;
    if (nextIndex < 0 || nextIndex >= list.length) return [...list];
    const copy = [...list];
    const [moved] = copy.splice(index, 1);
    copy.splice(nextIndex, 0, moved);
    return copy;
}

const LEVEL_KEYS: Record<number, TranslationKey> = {
    5: 'projects.workTypes.initiativeLevel',
    4: 'projects.workTypes.themeLevel',
    3: 'projects.workTypes.featureLevel',
    2: 'projects.epicLevel',
    1: 'projects.standardLevel',
    0: 'projects.subtaskLevel',
};

function LayoutGroup({
    title,
    badges,
    hint,
    children,
    ...props
}: {
    title: string;
    badges?: ReactNode;
    hint?: string;
    children: ReactNode;
    'data-testid'?: string;
}) {
    return (
        <div className="px-5 py-4" {...props}>
            <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-xs font-semibold text-[var(--text-primary)]">{title}</h3>
                {badges}
            </div>
            {hint && <p className="mt-1 text-xs text-[var(--text-muted)]">{hint}</p>}
            <div className="mt-2">{children}</div>
        </div>
    );
}

function LayoutFields({ children }: { children: ReactNode }) {
    return <ul className="divide-y divide-[var(--border-subtle)]">{children}</ul>;
}

function LayoutField({ label, children }: { label: string; children?: ReactNode }) {
    return (
        <li className="flex min-h-10 items-center justify-between gap-2 py-1">
            <span className="min-w-0 text-sm text-[var(--text-primary)] wrap-anywhere">{label}</span>
            {children && <span className="flex shrink-0 items-center gap-0.5">{children}</span>}
        </li>
    );
}

function FieldAction({
    label,
    field,
    disabled,
    danger,
    onClick,
    children,
}: {
    label: string;
    field: string;
    disabled?: boolean;
    danger?: boolean;
    onClick: () => void;
    children: ReactNode;
}) {
    return (
        <Button
            type="button"
            size="icon"
            variant="ghost"
            className={`size-8 text-[var(--text-muted)] max-sm:size-10 ${danger ? 'hover:text-[var(--danger-fg)]' : ''}`}
            disabled={disabled}
            title={label}
            aria-label={`${label}: ${field}`}
            onClick={onClick}
        >
            {children}
        </Button>
    );
}

export function IssueTypesAndCategoriesSection({
    project,
    categories,
    issueTypes,
    roles = [],
    customFields = [],
    workflows = [],
    selectedWorkTypeId,
    onSelectWorkType,
    addModalOpen,
    onAddModalOpenChange,
    canAdminister,
}: {
    project: Project;
    categories: ProjectCategory[];
    issueTypes: IssueTypeDto[];
    roles?: ProjectRole[];
    customFields?: ProjectCustomFieldDto[];
    workflows?: ProjectWorkflowSummaryDto[];
    selectedWorkTypeId?: number | null;
    onSelectWorkType?: (id: number | null) => void;
    addModalOpen?: boolean;
    onAddModalOpenChange?: (open: boolean) => void;
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const [catName, setCatName] = useState('');
    const [typeName, setTypeName] = useState('');
    const [typeLevel, setTypeLevel] = useState('1');
    const [restrictModalOpen, setRestrictModalOpen] = useState(false);
    const [deleteTarget, setDeleteTarget] = useState<{ url: string; name: string } | null>(null);

    const scopedIssueTypeIds = project.issue_type_ids?.length ? project.issue_type_ids : null;
    const projectUsesType = (id: number) => !scopedIssueTypeIds || scopedIssueTypeIds.includes(id);

    const selectedType = useMemo(
        () => issueTypes.find((it) => it.id === selectedWorkTypeId) ?? null,
        [issueTypes, selectedWorkTypeId],
    );

    const savedSettingsMap = project.work_type_settings ?? {};
    const currentTypeKey = selectedType ? String(selectedType.id) : null;
    const savedConfig: WorkTypeSettingEntry = (currentTypeKey ? savedSettingsMap[currentTypeKey] : undefined) ?? {};

    const [draftContext, setDraftContext] = useState<string[] | null>(null);
    const [draftHidden, setDraftHidden] = useState<string[] | null>(null);
    const [draftRoles, setDraftRoles] = useState<number[] | null>(null);
    const [savingLayout, setSavingLayout] = useState(false);

    const contextFields = draftContext ?? normalizeSavedFieldList(savedConfig.context_fields, DEFAULT_CONTEXT_FIELDS);
    const hiddenFields =
        draftHidden ??
        normalizeSavedFieldList(savedConfig.hidden_fields, DEFAULT_HIDDEN_FIELDS).filter(
            (k) => !contextFields.includes(k),
        );
    const restrictedRoleIds = draftRoles ?? savedConfig.restricted_role_ids ?? [];

    const hasUnsavedLayout = draftContext !== null || draftHidden !== null || draftRoles !== null;

    const allFieldChoices = useMemo(() => {
        const systemChoices = DETAILS_SYSTEM_FIELDS.map((f) => ({
            key: f.key,
            label: t(f.labelKey) || f.fallbackLabel,
        }));
        const enabledCustom = customFields
            .filter((cf) => cf.enabled_in_project)
            .map((cf) => ({ key: `cf:${cf.field_key}`, label: cf.name }));
        return [...systemChoices, ...enabledCustom];
    }, [customFields, t]);

    const fieldLabel = (key: string) => allFieldChoices.find((f) => f.key === key)?.label ?? key;

    const paletteFields = allFieldChoices.filter(
        (f) => !contextFields.includes(f.key) && !hiddenFields.includes(f.key),
    );

    const selectType = (id: number | null) => {
        setDraftContext(null);
        setDraftHidden(null);
        setDraftRoles(null);
        onSelectWorkType?.(id);
    };

    const saveWorkTypeLayout = () => {
        if (!currentTypeKey || !canAdminister) return;
        setSavingLayout(true);
        router.patch(
            `/projects/${project.id}/settings`,
            {
                work_type_settings: {
                    [currentTypeKey]: {
                        description_fields: ['summary', 'description'],
                        context_fields: contextFields,
                        hidden_fields: hiddenFields,
                        restricted_role_ids: restrictedRoleIds,
                    },
                } as never,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setDraftContext(null);
                    setDraftHidden(null);
                    setDraftRoles(null);
                    toast.success(t('projects.workTypes.layoutSaved'));
                },
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
                onFinish: () => setSavingLayout(false),
            },
        );
    };

    const toggleProjectIssueType = (id: number) => {
        const current = scopedIssueTypeIds ?? issueTypes.map((it) => it.id);
        const next = current.includes(id) ? current.filter((x) => x !== id) : [...current, id];
        router.patch(
            `/projects/${project.id}/settings`,
            { issue_type_ids: next },
            {
                preserveScroll: true,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    if (typeof first === 'string') toast.error(first);
                },
            },
        );
    };

    const addCategory = (e: React.FormEvent) => {
        e.preventDefault();
        if (!catName.trim()) return;
        router.post(
            '/organizations/project-categories',
            { name: catName.trim() },
            { preserveScroll: true, onSuccess: () => setCatName('') },
        );
    };

    const addIssueType = (e: React.FormEvent) => {
        e.preventDefault();
        if (!typeName.trim()) return;
        const level = Number(typeLevel);
        router.post(
            '/organizations/issue-types',
            {
                name: typeName.trim(),
                hierarchy_level: level,
                is_subtask: level === 0,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setTypeName('');
                    onAddModalOpenChange?.(false);
                },
            },
        );
    };

    const discardLayout = () => {
        setDraftContext(null);
        setDraftHidden(null);
        setDraftRoles(null);
    };

    const levelLabel = (level: number) =>
        LEVEL_KEYS[level] ? t(LEVEL_KEYS[level]) : `${t('projects.workTypes.hierarchyLevel')} ${level}`;

    const activeWorkflowName =
        workflows.find((w) => w.is_default)?.name ?? workflows[0]?.name ?? t('projects.workTypes.defaultWorkflow');

    return (
        <div className="space-y-6">
            {selectedType && (
                <SettingsCard
                    data-testid="work-type-detail-editor"
                    title={
                        <>
                            <IssueTypeIcon
                                slug={selectedType.slug}
                                icon={selectedType.icon}
                                color={selectedType.color}
                                size={18}
                            />
                            {selectedType.name}
                        </>
                    }
                    badges={
                        <span className="text-xs font-normal text-[var(--text-muted)]">
                            {levelLabel(selectedType.hierarchy_level)}
                        </span>
                    }
                    description={selectedType.description || t('projects.workTypes.layoutSubtitle')}
                    action={
                        <Button type="button" variant="ghost" size="sm" onClick={() => selectType(null)}>
                            {t('projects.workTypes.allTypesBtn')}
                        </Button>
                    }
                >
                    <dl className="grid border-t border-[var(--border-subtle)] sm:grid-cols-2 sm:divide-x sm:divide-[var(--border-subtle)]">
                        <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-3">
                            <div className="min-w-0">
                                <dt className="text-xs text-[var(--text-muted)]">
                                    {t('projects.workTypes.activeWorkflowLabel')}
                                </dt>
                                <dd className="mt-0.5 text-sm font-medium text-[var(--text-primary)]">
                                    {activeWorkflowName}
                                </dd>
                            </div>
                            <Button variant="outline" size="sm" asChild>
                                <Link href={`/organizations/workflows?project_id=${project.id}`}>
                                    {t('projects.workTypes.editWorkflow')}
                                    <ExternalLink className="size-3.5" />
                                </Link>
                            </Button>
                        </div>
                        <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-3 max-sm:border-t max-sm:border-[var(--border-subtle)]">
                            <div className="min-w-0">
                                <dt className="text-xs text-[var(--text-muted)]">
                                    {t('projects.workTypes.restrictionsLabel')}
                                </dt>
                                <dd className="mt-0.5 text-sm font-medium text-[var(--text-primary)]">
                                    {restrictedRoleIds.length > 0
                                        ? t('projects.workTypes.restrictedBadge', { count: restrictedRoleIds.length })
                                        : t('projects.workTypes.noRestrictions')}
                                </dd>
                            </div>
                            {canAdminister && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={() => setRestrictModalOpen(true)}
                                    aria-label={`${t('common.edit')}: ${t('projects.workTypes.restrictionsLabel')}`}
                                    data-testid="work-type-restrictions-btn"
                                >
                                    <Lock className="size-3.5" />
                                    {t('common.edit')}
                                </Button>
                            )}
                        </div>
                    </dl>

                    <div className="grid border-t border-[var(--border-subtle)] lg:grid-cols-3 lg:divide-x lg:divide-[var(--border-subtle)]">
                        <div className="divide-y divide-[var(--border-subtle)] lg:col-span-2">
                            <LayoutGroup title={t('projects.workTypes.descriptionFields')}>
                                <LayoutFields>
                                    <LayoutField label={t('search.admin.fieldSummary')}>
                                        <span className="text-xs text-[var(--text-muted)]">{t('common.required')}</span>
                                    </LayoutField>
                                    <LayoutField label={t('issues.description')}>
                                        <Lock
                                            aria-label={t('projects.fields.alwaysOn')}
                                            className="size-3.5 text-[var(--text-muted)]"
                                        />
                                    </LayoutField>
                                </LayoutFields>
                            </LayoutGroup>

                            <LayoutGroup
                                title={t('projects.workTypes.contextFields')}
                                hint={t('projects.workTypes.contextFieldsInfo')}
                                data-testid="work-type-context-fields"
                            >
                                <LayoutFields>
                                    {contextFields.map((key, idx) => (
                                        <LayoutField key={key} label={fieldLabel(key)}>
                                            {canAdminister && (
                                                <>
                                                    <FieldAction
                                                        label={t('issues.detailsSidebar.moveUp')}
                                                        field={fieldLabel(key)}
                                                        disabled={idx === 0}
                                                        onClick={() =>
                                                            setDraftContext(reorderList(contextFields, idx, -1))
                                                        }
                                                    >
                                                        <ChevronUp className="size-4" />
                                                    </FieldAction>
                                                    <FieldAction
                                                        label={t('issues.detailsSidebar.moveDown')}
                                                        field={fieldLabel(key)}
                                                        disabled={idx === contextFields.length - 1}
                                                        onClick={() =>
                                                            setDraftContext(reorderList(contextFields, idx, 1))
                                                        }
                                                    >
                                                        <ChevronDown className="size-4" />
                                                    </FieldAction>
                                                    <FieldAction
                                                        label={t('projects.workTypes.moveToHidden')}
                                                        field={fieldLabel(key)}
                                                        onClick={() => {
                                                            setDraftContext(contextFields.filter((f) => f !== key));
                                                            setDraftHidden([...hiddenFields, key]);
                                                        }}
                                                    >
                                                        <ArrowDown className="size-4" />
                                                    </FieldAction>
                                                    <FieldAction
                                                        danger
                                                        label={t('common.remove')}
                                                        field={fieldLabel(key)}
                                                        onClick={() =>
                                                            setDraftContext(contextFields.filter((f) => f !== key))
                                                        }
                                                    >
                                                        <X className="size-4" />
                                                    </FieldAction>
                                                </>
                                            )}
                                        </LayoutField>
                                    ))}
                                </LayoutFields>
                            </LayoutGroup>

                            <LayoutGroup
                                title={t('projects.workTypes.hideWhenEmpty')}
                                hint={t('projects.workTypes.hideWhenEmptyHint')}
                                data-testid="work-type-hidden-fields"
                            >
                                {hiddenFields.length === 0 ? (
                                    <p className="text-sm text-[var(--text-muted)]">
                                        {t('projects.workTypes.noHiddenFields')}
                                    </p>
                                ) : (
                                    <LayoutFields>
                                        {hiddenFields.map((key, idx) => (
                                            <LayoutField key={key} label={fieldLabel(key)}>
                                                {canAdminister && (
                                                    <>
                                                        <FieldAction
                                                            label={t('issues.detailsSidebar.moveUp')}
                                                            field={fieldLabel(key)}
                                                            disabled={idx === 0}
                                                            onClick={() =>
                                                                setDraftHidden(reorderList(hiddenFields, idx, -1))
                                                            }
                                                        >
                                                            <ChevronUp className="size-4" />
                                                        </FieldAction>
                                                        <FieldAction
                                                            label={t('issues.detailsSidebar.moveDown')}
                                                            field={fieldLabel(key)}
                                                            disabled={idx === hiddenFields.length - 1}
                                                            onClick={() =>
                                                                setDraftHidden(reorderList(hiddenFields, idx, 1))
                                                            }
                                                        >
                                                            <ChevronDown className="size-4" />
                                                        </FieldAction>
                                                        <FieldAction
                                                            label={t('projects.workTypes.moveToContext')}
                                                            field={fieldLabel(key)}
                                                            onClick={() => {
                                                                setDraftHidden(hiddenFields.filter((f) => f !== key));
                                                                setDraftContext([...contextFields, key]);
                                                            }}
                                                        >
                                                            <ArrowUp className="size-4" />
                                                        </FieldAction>
                                                        <FieldAction
                                                            danger
                                                            label={t('common.remove')}
                                                            field={fieldLabel(key)}
                                                            onClick={() =>
                                                                setDraftHidden(hiddenFields.filter((f) => f !== key))
                                                            }
                                                        >
                                                            <X className="size-4" />
                                                        </FieldAction>
                                                    </>
                                                )}
                                            </LayoutField>
                                        ))}
                                    </LayoutFields>
                                )}
                            </LayoutGroup>
                        </div>

                        <div className="max-lg:border-t max-lg:border-[var(--border-subtle)]">
                            <LayoutGroup
                                title={t('projects.workTypes.availableFields')}
                                hint={t('projects.workTypes.availableFieldsHint')}
                            >
                                {paletteFields.length === 0 ? (
                                    <p className="text-sm text-[var(--text-muted)]">
                                        {t('projects.workTypes.allFieldsPlaced')}
                                    </p>
                                ) : (
                                    <LayoutFields>
                                        {paletteFields.map((field) => (
                                            <LayoutField key={field.key} label={field.label}>
                                                {canAdminister && (
                                                    <FieldAction
                                                        label={t('common.add')}
                                                        field={field.label}
                                                        onClick={() => setDraftContext([...contextFields, field.key])}
                                                    >
                                                        <Plus className="size-4" />
                                                    </FieldAction>
                                                )}
                                            </LayoutField>
                                        ))}
                                    </LayoutFields>
                                )}
                            </LayoutGroup>
                        </div>
                    </div>

                    {canAdminister && (
                        <SettingsSaveBar
                            dirty={hasUnsavedLayout}
                            processing={savingLayout}
                            onDiscard={discardLayout}
                            onSave={saveWorkTypeLayout}
                            data-testid="save-work-type-layout-btn"
                        />
                    )}
                </SettingsCard>
            )}

            <SettingsCard
                title={t('projects.issueTypesTitle')}
                count={issueTypes.length}
                description={t('projects.issueTypesScopeHint')}
                action={
                    canAdminister && (
                        <Button type="button" size="sm" onClick={() => onAddModalOpenChange?.(true)}>
                            <Plus className="size-3.5" />
                            {t('projects.workTypes.addWorkType')}
                        </Button>
                    )
                }
            >
                <SettingsRows>
                    {issueTypes.map((it) => {
                        const active = projectUsesType(it.id);
                        return (
                            <SettingsRow
                                key={it.id}
                                inactive={!active}
                                className={
                                    selectedType?.id === it.id
                                        ? 'bg-[var(--accent-subtle)]/40 hover:bg-[var(--accent-subtle)]/40'
                                        : undefined
                                }
                                media={
                                    <>
                                        {canAdminister && (
                                            <label className="-m-3 flex cursor-pointer p-3">
                                                <Checkbox
                                                    checked={active}
                                                    onCheckedChange={() => toggleProjectIssueType(it.id)}
                                                    aria-label={t('projects.useIssueTypeInProject', { name: it.name })}
                                                    data-testid={`project-issue-type-${it.slug}`}
                                                />
                                            </label>
                                        )}
                                        <span className="shrink-0">
                                            <IssueTypeIcon slug={it.slug} icon={it.icon} color={it.color} size={18} />
                                        </span>
                                    </>
                                }
                                title={
                                    <button
                                        type="button"
                                        onClick={() => selectType(it.id)}
                                        className="cursor-pointer text-left hover:text-[var(--accent-fg)]"
                                    >
                                        {it.name}
                                    </button>
                                }
                                meta={
                                    <span className="text-xs font-normal text-[var(--text-muted)]">
                                        {levelLabel(it.hierarchy_level)}
                                    </span>
                                }
                                actions={
                                    <>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            aria-label={`${t('projects.workTypes.configureBtn')}: ${it.name}`}
                                            onClick={() => selectType(it.id)}
                                        >
                                            {t('projects.workTypes.configureBtn')}
                                        </Button>
                                        {canAdminister && !it.is_system && (
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('ui.removeIssueType')}
                                                title={t('ui.removeIssueType')}
                                                onClick={() =>
                                                    setDeleteTarget({
                                                        url: `/organizations/issue-types/${it.id}`,
                                                        name: it.name,
                                                    })
                                                }
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:size-10"
                                            >
                                                <Trash2 className="size-4" />
                                            </Button>
                                        )}
                                    </>
                                }
                            />
                        );
                    })}
                </SettingsRows>
            </SettingsCard>

            <SettingsCard title={t('projects.categoriesTitle')} count={categories.length || undefined}>
                {canAdminister && (
                    <SettingsBody>
                        <form onSubmit={addCategory} className="flex max-w-md gap-2">
                            <Input
                                value={catName}
                                onChange={(e) => setCatName(e.target.value)}
                                placeholder={t('projects.categoryNamePlaceholder')}
                                aria-label={t('projects.categoryLabel')}
                            />
                            <Button type="submit" variant="outline">
                                <Plus className="size-4" />
                                {t('common.add')}
                            </Button>
                        </form>
                    </SettingsBody>
                )}
                {categories.length === 0 ? (
                    <SettingsEmpty>{t('projects.workTypes.noCategories')}</SettingsEmpty>
                ) : (
                    <SettingsRows>
                        {categories.map((c) => (
                            <SettingsRow
                                key={c.id}
                                icon={Tag}
                                title={c.name}
                                actions={
                                    canAdminister && (
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            aria-label={t('ui.removeCategory')}
                                            title={t('ui.removeCategory')}
                                            onClick={() =>
                                                setDeleteTarget({
                                                    url: `/organizations/project-categories/${c.id}`,
                                                    name: c.name,
                                                })
                                            }
                                            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:size-10"
                                        >
                                            <Trash2 className="size-4" />
                                        </Button>
                                    )
                                }
                            />
                        ))}
                    </SettingsRows>
                )}
            </SettingsCard>

            <ConfirmDialog
                open={deleteTarget !== null}
                onOpenChange={(open) => !open && setDeleteTarget(null)}
                title={`${t('common.delete')}: ${deleteTarget?.name ?? ''}`}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => {
                    if (deleteTarget) router.delete(deleteTarget.url);
                    setDeleteTarget(null);
                }}
            />

            <Dialog open={Boolean(addModalOpen)} onOpenChange={(v) => onAddModalOpenChange?.(v)}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('projects.workTypes.addWorkType')}</DialogTitle>
                            <DialogDescription>{t('projects.workTypes.addModalDesc')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={addIssueType} className="space-y-4">
                        <SettingsField id="work-type-name" label={t('projects.access.nameCol')}>
                            <Input
                                id="work-type-name"
                                value={typeName}
                                onChange={(e) => setTypeName(e.target.value)}
                                placeholder={t('projects.issueTypeNamePlaceholder')}
                                required
                            />
                        </SettingsField>
                        <SettingsField id="work-type-level" label={t('projects.workTypes.hierarchyLevel')}>
                            <Select value={typeLevel} onValueChange={setTypeLevel}>
                                <SelectTrigger id="work-type-level">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {[5, 4, 3, 2, 1, 0].map((level) => (
                                        <SelectItem key={level} value={String(level)}>
                                            {levelLabel(level)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => onAddModalOpenChange?.(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.add')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={restrictModalOpen} onOpenChange={setRestrictModalOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {t('projects.workTypes.restrictTitle', { name: selectedType?.name ?? '' })}
                            </DialogTitle>
                            <DialogDescription>{t('projects.workTypes.restrictDesc')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <div className="space-y-4">
                        <div className="divide-y divide-[var(--border-subtle)]">
                            {roles.map((role) => {
                                const checked = restrictedRoleIds.includes(role.id);
                                return (
                                    <label
                                        key={role.id}
                                        className="flex min-h-11 cursor-pointer items-center gap-3 py-2 text-sm text-[var(--text-primary)]"
                                    >
                                        <Checkbox
                                            checked={checked}
                                            onCheckedChange={() =>
                                                setDraftRoles(
                                                    checked
                                                        ? restrictedRoleIds.filter((id) => id !== role.id)
                                                        : [...restrictedRoleIds, role.id],
                                                )
                                            }
                                        />
                                        {role.name}
                                    </label>
                                );
                            })}
                        </div>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" onClick={() => setRestrictModalOpen(false)}>
                                {t('common.done')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </div>
    );
}

const REQUEST_STATUS_KEYS: Record<string, TranslationKey> = {
    pending: 'projects.access.requestStatus.pending',
    approved: 'projects.access.requestStatus.approved',
    denied: 'projects.access.requestStatus.denied',
};

export function AccessAndPermissionsSection({
    project,
    roles,
    groups,
    users,
    roleAssignments,
    accessRequests = [],
    grantedPermissions,
    canAdminister,
}: {
    project: Project;
    roles: ProjectRole[];
    groups: GroupDto[];
    users: UserSummary[];
    roleAssignments: RoleAssignmentDto[];
    accessRequests?: ProjectAccessRequestDto[];
    grantedPermissions: string[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const [tab, setTab] = useState<'users' | 'requests'>('users');
    const [search, setSearch] = useState('');
    const [typeFilter, setTypeFilter] = useState<'all' | 'user' | 'group'>('all');
    const [roleFilter, setRoleFilter] = useState<string>('all');
    const [approveRoleByReq, setApproveRoleByReq] = useState<Record<number, string>>({});
    const [assignOpen, setAssignOpen] = useState(false);
    const [removeTarget, setRemoveTarget] = useState<RoleAssignmentDto | null>(null);

    const accessLevel: ProjectAccessLevel = project.access_level ?? 'open';
    const pendingRequests = accessRequests.filter((r) => r.status === 'pending');

    const roleForm = useForm({
        project_role_id: roles[0]?.id ? String(roles[0].id) : '',
        subject_type: 'user' as 'user' | 'group',
        subject_id: users[0]?.id ? String(users[0].id) : '',
    });

    const changeAccessLevel = (next: ProjectAccessLevel) => {
        if (!canAdminister || next === accessLevel) return;
        router.patch(
            `/projects/${project.id}/share/access`,
            { access_level: next },
            {
                preserveScroll: true,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
            },
        );
    };

    const submitRole = (e: React.FormEvent) => {
        e.preventDefault();
        if (!roleForm.data.project_role_id || !roleForm.data.subject_id) return;
        router.post(
            `/projects/${project.id}/roles`,
            {
                project_role_id: Number(roleForm.data.project_role_id),
                subject_type: roleForm.data.subject_type,
                subject_id: Number(roleForm.data.subject_id),
            },
            {
                preserveScroll: true,
                onSuccess: () => setAssignOpen(false),
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
            },
        );
    };

    const updateRoleInline = (assignmentId: number, nextRoleId: string) => {
        router.patch(
            `/projects/${project.id}/roles/${assignmentId}`,
            { project_role_id: Number(nextRoleId) },
            { preserveScroll: true },
        );
    };

    const approveRequest = (req: ProjectAccessRequestDto) => {
        const chosenRole =
            approveRoleByReq[req.id] ?? (req.requested_role_id ? String(req.requested_role_id) : undefined);
        router.post(
            `/projects/${project.id}/access-requests/${req.id}/approve`,
            { project_role_id: chosenRole ? Number(chosenRole) : null },
            { preserveScroll: true },
        );
    };

    const denyRequest = (reqId: number) => {
        router.post(`/projects/${project.id}/access-requests/${reqId}/deny`, {}, { preserveScroll: true });
    };

    const filteredAssignments = useMemo(() => {
        const q = search.trim().toLowerCase();
        return roleAssignments.filter((a) => {
            if (typeFilter !== 'all' && a.subject_type !== typeFilter) return false;
            if (roleFilter !== 'all' && String(a.project_role_id) !== roleFilter) return false;
            if (!q) return true;
            return a.subject_label.toLowerCase().includes(q) || a.role_name.toLowerCase().includes(q);
        });
    }, [roleAssignments, search, typeFilter, roleFilter]);

    const accessBannerCopy: Record<ProjectAccessLevel, { title: string; desc: string; icon: typeof Globe }> = {
        open: {
            title: t('projects.access.openTitle'),
            desc: t('projects.access.openDesc'),
            icon: Globe,
        },
        limited: {
            title: t('projects.access.limitedTitle'),
            desc: t('projects.access.limitedDesc'),
            icon: ShieldAlert,
        },
        private: {
            title: t('projects.access.privateTitle'),
            desc: t('projects.access.privateDesc'),
            icon: Lock,
        },
    };
    const permissionLabel = (permission: string) => {
        const key = `orgs.permissionLabels.${permission}`;
        const label = t(key as TranslationKey);
        return label === key ? permission.replace(/_/g, ' ') : label;
    };

    return (
        <div className="space-y-6" data-testid="project-access-section">
            <SettingsCard>
                <SettingsRows className="border-t-0">
                    <SettingsRow
                        icon={accessBannerCopy[accessLevel].icon}
                        title={accessBannerCopy[accessLevel].title}
                        description={accessBannerCopy[accessLevel].desc}
                        actions={
                            <Select
                                disabled={!canAdminister}
                                value={accessLevel}
                                onValueChange={(v) => changeAccessLevel(v as ProjectAccessLevel)}
                            >
                                <SelectTrigger
                                    className="w-44"
                                    aria-label={t('projects.settingsHeaders.accessTitle')}
                                    data-testid="project-access-level-select"
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="open">{t('projects.access.levelOpen')}</SelectItem>
                                    <SelectItem value="limited">{t('projects.access.levelLimited')}</SelectItem>
                                    <SelectItem value="private">{t('projects.access.levelPrivate')}</SelectItem>
                                </SelectContent>
                            </Select>
                        }
                    />
                </SettingsRows>
            </SettingsCard>

            <Tabs value={tab} onValueChange={(next) => setTab(next as 'users' | 'requests')}>
                <TabsList className="max-w-full overflow-x-auto">
                    <TabsTrigger
                        value="users"
                        data-testid="access-tab-users"
                        className="whitespace-nowrap max-sm:min-h-10"
                    >
                        {t('projects.access.tabUsers')} ({roleAssignments.length})
                    </TabsTrigger>
                    <TabsTrigger
                        value="requests"
                        data-testid="access-tab-requests"
                        className="whitespace-nowrap max-sm:min-h-10"
                    >
                        {t('projects.access.tabRequests')} ({pendingRequests.length})
                    </TabsTrigger>
                </TabsList>

                <TabsContent value="users">
                    <SettingsCard
                        title={t('projects.accessRolesTitle')}
                        action={
                            canAdminister && (
                                <Button type="button" size="sm" onClick={() => setAssignOpen(true)}>
                                    <UserPlus className="size-3.5" />
                                    {t('projects.assignRole')}
                                </Button>
                            )
                        }
                    >
                        <SettingsBody className="flex flex-wrap items-center gap-2.5 space-y-0">
                            <div className="relative min-w-0 flex-1 basis-56">
                                <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-[var(--text-muted)]" />
                                <Input
                                    value={search}
                                    onChange={(e) => setSearch(e.target.value)}
                                    placeholder={t('projects.access.searchPlaceholder')}
                                    aria-label={t('projects.access.searchPlaceholder')}
                                    className="pl-9"
                                />
                            </div>
                            <Select
                                value={typeFilter}
                                onValueChange={(v) => setTypeFilter(v as 'all' | 'user' | 'group')}
                            >
                                <SelectTrigger className="w-36 max-sm:flex-1" aria-label={t('projects.access.typeCol')}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="all">{t('projects.access.allTypes')}</SelectItem>
                                    <SelectItem value="user">{t('projects.subjectUser')}</SelectItem>
                                    <SelectItem value="group">{t('projects.subjectGroup')}</SelectItem>
                                </SelectContent>
                            </Select>
                            <Select value={roleFilter} onValueChange={setRoleFilter}>
                                <SelectTrigger className="w-44 max-sm:flex-1" aria-label={t('projects.access.roleCol')}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="all">{t('projects.access.allRoles')}</SelectItem>
                                    {roles.map((r) => (
                                        <SelectItem key={r.id} value={String(r.id)}>
                                            {r.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsBody>

                        {filteredAssignments.length === 0 ? (
                            <SettingsEmpty>
                                {roleAssignments.length === 0 ? t('projects.noAssignments') : t('common.noResults')}
                            </SettingsEmpty>
                        ) : (
                            <SettingsTable>
                                <table>
                                    <thead>
                                        <tr>
                                            <th>{t('projects.access.nameCol')}</th>
                                            <th>{t('projects.access.typeCol')}</th>
                                            <th>{t('projects.access.roleCol')}</th>
                                            {canAdminister && (
                                                <th>
                                                    <span className="sr-only">{t('projects.access.actionCol')}</span>
                                                </th>
                                            )}
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {filteredAssignments.map((a) => (
                                            <tr key={a.id}>
                                                <td className="w-full min-w-36 font-medium text-[var(--text-primary)]">
                                                    {a.subject_label}
                                                </td>
                                                <td className="whitespace-nowrap text-[var(--text-secondary)]">
                                                    {a.subject_type === 'group'
                                                        ? t('projects.subjectGroup')
                                                        : t('projects.subjectUser')}
                                                </td>
                                                <td className="whitespace-nowrap">
                                                    {canAdminister ? (
                                                        <Select
                                                            value={String(a.project_role_id)}
                                                            onValueChange={(nextRole) =>
                                                                updateRoleInline(a.id, nextRole)
                                                            }
                                                        >
                                                            <SelectTrigger
                                                                className="w-44"
                                                                aria-label={`${t('projects.access.roleCol')}: ${a.subject_label}`}
                                                                data-testid={`inline-role-select-${a.id}`}
                                                            >
                                                                <SelectValue />
                                                            </SelectTrigger>
                                                            <SelectContent>
                                                                {roles.map((r) => (
                                                                    <SelectItem key={r.id} value={String(r.id)}>
                                                                        {r.name}
                                                                    </SelectItem>
                                                                ))}
                                                            </SelectContent>
                                                        </Select>
                                                    ) : (
                                                        a.role_name
                                                    )}
                                                </td>
                                                {canAdminister && (
                                                    <td className="text-right">
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            aria-label={t('ui.removeRoleAssignment')}
                                                            title={t('ui.removeRoleAssignment')}
                                                            onClick={() => setRemoveTarget(a)}
                                                            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:size-10"
                                                        >
                                                            <Trash2 className="size-4" />
                                                        </Button>
                                                    </td>
                                                )}
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </SettingsTable>
                        )}
                    </SettingsCard>
                </TabsContent>

                <TabsContent value="requests">
                    <SettingsCard
                        data-testid="access-requests-card"
                        title={t('projects.access.requestsTitle')}
                        count={accessRequests.length || undefined}
                    >
                        {accessRequests.length === 0 ? (
                            <SettingsEmpty>{t('projects.access.noRequests')}</SettingsEmpty>
                        ) : (
                            <SettingsRows>
                                {accessRequests.map((req) => (
                                    <SettingsRow
                                        key={req.id}
                                        icon={UserPlus}
                                        title={req.user_name}
                                        meta={
                                            <Badge
                                                variant={
                                                    req.status === 'approved'
                                                        ? 'success'
                                                        : req.status === 'denied'
                                                          ? 'danger'
                                                          : 'warning'
                                                }
                                            >
                                                {REQUEST_STATUS_KEYS[req.status]
                                                    ? t(REQUEST_STATUS_KEYS[req.status])
                                                    : req.status}
                                            </Badge>
                                        }
                                        description={
                                            <>
                                                {req.user_email}
                                                {req.message && (
                                                    <p className="mt-1 text-[var(--text-secondary)]">{req.message}</p>
                                                )}
                                            </>
                                        }
                                        actions={
                                            req.status === 'pending' &&
                                            canAdminister && (
                                                <>
                                                    <Select
                                                        value={
                                                            approveRoleByReq[req.id] ??
                                                            (req.requested_role_id
                                                                ? String(req.requested_role_id)
                                                                : roles[0]
                                                                  ? String(roles[0].id)
                                                                  : '')
                                                        }
                                                        onValueChange={(v) =>
                                                            setApproveRoleByReq((prev) => ({ ...prev, [req.id]: v }))
                                                        }
                                                    >
                                                        <SelectTrigger
                                                            className="w-40"
                                                            aria-label={`${t('projects.access.roleCol')}: ${req.user_name}`}
                                                        >
                                                            <SelectValue />
                                                        </SelectTrigger>
                                                        <SelectContent>
                                                            {roles.map((r) => (
                                                                <SelectItem key={r.id} value={String(r.id)}>
                                                                    {r.name}
                                                                </SelectItem>
                                                            ))}
                                                        </SelectContent>
                                                    </Select>
                                                    <Button type="button" size="sm" onClick={() => approveRequest(req)}>
                                                        <Check className="size-3.5" />
                                                        {t('projects.access.approve')}
                                                    </Button>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="ghost"
                                                        className="hover:text-[var(--danger-fg)]"
                                                        onClick={() => denyRequest(req.id)}
                                                    >
                                                        {t('projects.access.deny')}
                                                    </Button>
                                                </>
                                            )
                                        }
                                    />
                                ))}
                            </SettingsRows>
                        )}
                    </SettingsCard>
                </TabsContent>
            </Tabs>

            <SettingsCard title={t('projects.effectivePermissions')} count={grantedPermissions.length}>
                <SettingsBody>
                    <ul className="grid gap-x-6 gap-y-2 text-sm text-[var(--text-secondary)] sm:grid-cols-2 xl:grid-cols-3">
                        {grantedPermissions.map((perm) => (
                            <li key={perm} className="flex items-start gap-2">
                                <Check className="mt-0.5 size-4 shrink-0 text-[var(--success-fg)]" />
                                {permissionLabel(perm)}
                            </li>
                        ))}
                    </ul>
                </SettingsBody>
            </SettingsCard>

            <Dialog open={assignOpen} onOpenChange={setAssignOpen}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('projects.assignRole')}</DialogTitle>
                        </DialogHeader>
                    }
                    aria-describedby={undefined}
                >
                    <form onSubmit={submitRole} className="space-y-4">
                        <SettingsField id="assign-subject-type" label={t('projects.subjectType')}>
                            <Select
                                value={roleForm.data.subject_type}
                                onValueChange={(val: 'user' | 'group') => {
                                    const first = val === 'user' ? users[0]?.id : groups[0]?.id;
                                    roleForm.setData((prev) => ({
                                        ...prev,
                                        subject_type: val,
                                        subject_id: first ? String(first) : '',
                                    }));
                                }}
                            >
                                <SelectTrigger id="assign-subject-type">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="user">{t('projects.subjectUser')}</SelectItem>
                                    <SelectItem value="group">{t('projects.subjectGroup')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        <SettingsField
                            id="assign-subject"
                            label={
                                roleForm.data.subject_type === 'user'
                                    ? t('projects.subjectUser')
                                    : t('projects.subjectGroup')
                            }
                        >
                            <Select
                                value={roleForm.data.subject_id}
                                onValueChange={(val) => roleForm.setData('subject_id', val)}
                            >
                                <SelectTrigger id="assign-subject">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {(roleForm.data.subject_type === 'user' ? users : groups).map((subject) => (
                                        <SelectItem key={subject.id} value={String(subject.id)}>
                                            {subject.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        <SettingsField id="assign-role" label={t('projects.access.roleCol')}>
                            <Select
                                value={roleForm.data.project_role_id}
                                onValueChange={(val) => roleForm.setData('project_role_id', val)}
                            >
                                <SelectTrigger id="assign-role">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {roles.map((r) => (
                                        <SelectItem key={r.id} value={String(r.id)}>
                                            {r.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setAssignOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('projects.assignRole')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <ConfirmDialog
                open={removeTarget !== null}
                onOpenChange={(open) => !open && setRemoveTarget(null)}
                title={`${t('ui.removeRoleAssignment')}: ${removeTarget?.subject_label ?? ''}`}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.remove')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => {
                    if (removeTarget) {
                        router.delete(`/projects/${project.id}/roles`, {
                            data: { assignment_id: removeTarget.id },
                            preserveScroll: true,
                        });
                    }
                    setRemoveTarget(null);
                }}
            />
        </div>
    );
}
