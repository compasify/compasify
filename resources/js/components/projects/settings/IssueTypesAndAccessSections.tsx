import { Link, router, useForm } from '@inertiajs/react';
import {
    ArrowDown,
    ArrowUp,
    Check,
    ChevronDown,
    ChevronUp,
    ExternalLink,
    GitFork,
    Globe,
    Info,
    Lock,
    Pin,
    Plus,
    Search,
    Shield,
    ShieldAlert,
    Tag,
    Trash2,
    UserCheck,
    UserPlus,
    Users,
    X,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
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

    const activeWorkflowName =
        workflows.find((w) => w.is_default)?.name ?? workflows[0]?.name ?? t('projects.workTypes.defaultWorkflow');

    return (
        <div className="space-y-6">
            {/* Per-Work-Type Editor (Jira: Configure work item) */}
            {selectedType && (
                <Card data-testid="work-type-detail-editor">
                    <CardHeader className="flex flex-row flex-wrap items-start justify-between gap-4 border-b border-[var(--border-subtle)] pb-4">
                        <div className="flex items-start gap-3">
                            <div className="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]">
                                <IssueTypeIcon
                                    slug={selectedType.slug}
                                    icon={selectedType.icon}
                                    color={selectedType.color}
                                    size={18}
                                />
                            </div>
                            <div className="space-y-0.5">
                                <div className="flex flex-wrap items-center gap-2">
                                    <CardTitle className="text-base">{selectedType.name}</CardTitle>
                                    <Badge variant="outline" className="text-[10px]">
                                        L{selectedType.hierarchy_level}
                                    </Badge>
                                    {restrictedRoleIds.length > 0 && (
                                        <Badge variant="warning" className="gap-1 text-[10px]">
                                            <Lock className="size-2.5" />
                                            {t('projects.workTypes.restrictedBadge', {
                                                count: restrictedRoleIds.length,
                                            })}
                                        </Badge>
                                    )}
                                </div>
                                <CardDescription>
                                    {selectedType.description || t('projects.workTypes.layoutSubtitle')}
                                </CardDescription>
                            </div>
                        </div>

                        <div className="flex flex-wrap items-center gap-2">
                            <Button variant="outline" size="sm" asChild>
                                <Link
                                    href={`/organizations/workflows?project_id=${project.id}`}
                                    className="gap-1.5 text-xs"
                                >
                                    <GitFork className="size-3.5" />
                                    <span>{t('projects.workTypes.editWorkflow')}</span>
                                    <ExternalLink className="size-3" />
                                </Link>
                            </Button>
                            {canAdminister && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={() => setRestrictModalOpen(true)}
                                    className="gap-1.5 text-xs"
                                    data-testid="work-type-restrictions-btn"
                                >
                                    <Lock className="size-3.5" />
                                    <span>
                                        {restrictedRoleIds.length > 0
                                            ? t('projects.workTypes.restrictedBadge', {
                                                  count: restrictedRoleIds.length,
                                              })
                                            : t('projects.workTypes.noRestrictions')}
                                    </span>
                                </Button>
                            )}
                            <Button type="button" variant="ghost" size="sm" onClick={() => selectType(null)}>
                                {t('projects.workTypes.allTypesBtn')}
                            </Button>
                        </div>
                    </CardHeader>

                    <CardContent className="pt-5">
                        <div className="mb-4 flex items-center justify-between rounded-md bg-[var(--bg-surface)] px-3.5 py-2 text-xs text-[var(--text-secondary)]">
                            <span>
                                {t('projects.workTypes.activeWorkflowLabel')}:{' '}
                                <strong className="text-[var(--text-primary)]">{activeWorkflowName}</strong>
                            </span>
                        </div>

                        <div className="grid gap-5 lg:grid-cols-3">
                            {/* Main layout columns */}
                            <div className="space-y-4 lg:col-span-2">
                                {/* Description fields (locked required core) */}
                                <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                                    <p className="mb-2 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        {t('projects.workTypes.descriptionFields')}
                                    </p>
                                    <div className="space-y-1.5">
                                        <div className="flex items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-xs">
                                            <span className="font-medium">Summary</span>
                                            <Badge variant="outline" className="text-[10px]">
                                                {t('common.required')}
                                            </Badge>
                                        </div>
                                        <div className="flex items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-xs">
                                            <span className="font-medium">Description</span>
                                            <Lock className="size-3 text-[var(--text-muted)]" />
                                        </div>
                                    </div>
                                </div>

                                {/* Context fields */}
                                <div
                                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5"
                                    data-testid="work-type-context-fields"
                                >
                                    <div className="mb-2 flex items-center justify-between gap-2">
                                        <p className="inline-flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            <Pin className="size-3 text-[var(--accent-fg)]" />
                                            <span>{t('projects.workTypes.contextFields')}</span>
                                        </p>
                                        <Badge variant="outline" className="text-[10px]">
                                            {t('issues.detailsSidebar.pinnedByAdmin')}
                                        </Badge>
                                    </div>
                                    <div className="mb-3 flex items-start gap-2 rounded-md border border-blue-200/70 bg-blue-50/70 px-2.5 py-2 text-[11px] leading-snug text-blue-900 dark:border-blue-800/60 dark:bg-blue-950/40 dark:text-blue-200">
                                        <Info className="mt-0.5 size-3.5 shrink-0 text-blue-600 dark:text-blue-400" />
                                        <span>{t('projects.workTypes.contextFieldsInfo')}</span>
                                    </div>
                                    <div className="space-y-1.5">
                                        {contextFields.map((key, idx) => (
                                            <div
                                                key={key}
                                                className="flex items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-1.5 text-xs"
                                            >
                                                <span className="font-medium">{fieldLabel(key)}</span>
                                                {canAdminister && (
                                                    <div className="flex items-center gap-0.5">
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            className="size-6"
                                                            disabled={idx === 0}
                                                            title={t('issues.detailsSidebar.moveUp')}
                                                            onClick={() =>
                                                                setDraftContext(reorderList(contextFields, idx, -1))
                                                            }
                                                        >
                                                            <ChevronUp className="size-3" />
                                                        </Button>
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            className="size-6"
                                                            disabled={idx === contextFields.length - 1}
                                                            title={t('issues.detailsSidebar.moveDown')}
                                                            onClick={() =>
                                                                setDraftContext(reorderList(contextFields, idx, 1))
                                                            }
                                                        >
                                                            <ChevronDown className="size-3" />
                                                        </Button>
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            className="size-6"
                                                            title={t('projects.workTypes.moveToHidden')}
                                                            onClick={() => {
                                                                setDraftContext(contextFields.filter((f) => f !== key));
                                                                setDraftHidden([...hiddenFields, key]);
                                                            }}
                                                        >
                                                            <ArrowDown className="size-3" />
                                                        </Button>
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            className="size-6 text-[var(--danger-fg)]"
                                                            title={t('common.remove')}
                                                            onClick={() =>
                                                                setDraftContext(contextFields.filter((f) => f !== key))
                                                            }
                                                        >
                                                            <X className="size-3" />
                                                        </Button>
                                                    </div>
                                                )}
                                            </div>
                                        ))}
                                    </div>
                                </div>

                                {/* Hide when empty */}
                                <div
                                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5"
                                    data-testid="work-type-hidden-fields"
                                >
                                    <p className="mb-1 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        {t('projects.workTypes.hideWhenEmpty')}
                                    </p>
                                    <p className="mb-2.5 text-[11px] text-[var(--text-muted)]">
                                        {t('projects.workTypes.hideWhenEmptyHint')}
                                    </p>
                                    {hiddenFields.length === 0 ? (
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('projects.workTypes.noHiddenFields')}
                                        </p>
                                    ) : (
                                        <div className="space-y-1.5">
                                            {hiddenFields.map((key, idx) => (
                                                <div
                                                    key={key}
                                                    className="flex items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-1.5 text-xs"
                                                >
                                                    <span>{fieldLabel(key)}</span>
                                                    {canAdminister && (
                                                        <div className="flex items-center gap-0.5">
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="size-6"
                                                                disabled={idx === 0}
                                                                title={t('issues.detailsSidebar.moveUp')}
                                                                onClick={() =>
                                                                    setDraftHidden(reorderList(hiddenFields, idx, -1))
                                                                }
                                                            >
                                                                <ChevronUp className="size-3" />
                                                            </Button>
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="size-6"
                                                                disabled={idx === hiddenFields.length - 1}
                                                                title={t('issues.detailsSidebar.moveDown')}
                                                                onClick={() =>
                                                                    setDraftHidden(reorderList(hiddenFields, idx, 1))
                                                                }
                                                            >
                                                                <ChevronDown className="size-3" />
                                                            </Button>
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="size-6"
                                                                title={t('projects.workTypes.moveToContext')}
                                                                onClick={() => {
                                                                    setDraftHidden(
                                                                        hiddenFields.filter((f) => f !== key),
                                                                    );
                                                                    setDraftContext([...contextFields, key]);
                                                                }}
                                                            >
                                                                <ArrowUp className="size-3" />
                                                            </Button>
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="size-6 text-[var(--danger-fg)]"
                                                                title={t('common.remove')}
                                                                onClick={() =>
                                                                    setDraftHidden(
                                                                        hiddenFields.filter((f) => f !== key),
                                                                    )
                                                                }
                                                            >
                                                                <X className="size-3" />
                                                            </Button>
                                                        </div>
                                                    )}
                                                </div>
                                            ))}
                                        </div>
                                    )}
                                </div>
                            </div>

                            {/* Right palette: Available fields */}
                            <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                                <p className="mb-1 text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    {t('projects.workTypes.availableFields')}
                                </p>
                                <p className="mb-3 text-[11px] text-[var(--text-muted)]">
                                    {t('projects.workTypes.availableFieldsHint')}
                                </p>
                                {paletteFields.length === 0 ? (
                                    <p className="text-xs text-[var(--text-muted)]">
                                        {t('projects.workTypes.allFieldsPlaced')}
                                    </p>
                                ) : (
                                    <div className="space-y-1.5">
                                        {paletteFields.map((field) => (
                                            <div
                                                key={field.key}
                                                className="flex items-center justify-between rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-xs"
                                            >
                                                <span className="truncate">{field.label}</span>
                                                {canAdminister && (
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="ghost"
                                                        className="h-6 px-2 text-[11px]"
                                                        onClick={() => setDraftContext([...contextFields, field.key])}
                                                    >
                                                        <Plus className="mr-0.5 size-3" />
                                                        {t('common.add')}
                                                    </Button>
                                                )}
                                            </div>
                                        ))}
                                    </div>
                                )}
                            </div>
                        </div>

                        {canAdminister && hasUnsavedLayout && (
                            <div className="mt-5 flex items-center justify-end gap-2 border-t border-[var(--border-subtle)] pt-4">
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => {
                                        setDraftContext(null);
                                        setDraftHidden(null);
                                        setDraftRoles(null);
                                    }}
                                >
                                    {t('systemSettings.actions.discard')}
                                </Button>
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={savingLayout}
                                    onClick={saveWorkTypeLayout}
                                    data-testid="save-work-type-layout-btn"
                                >
                                    {savingLayout ? t('common.saving') : t('common.save')}
                                </Button>
                            </div>
                        )}
                    </CardContent>
                </Card>
            )}

            {/* Overview Grid: Work Types Scope & Categories */}
            <div className="grid gap-6 lg:grid-cols-2">
                <Card>
                    <CardHeader className="flex flex-row items-start justify-between gap-3">
                        <div className="space-y-1">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Tag className="size-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.issueTypesTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('projects.issueTypesScopeHint')}</CardDescription>
                        </div>
                        {canAdminister && (
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                className="h-8 gap-1 text-xs"
                                onClick={() => onAddModalOpenChange?.(true)}
                            >
                                <Plus className="size-3.5" />
                                <span>{t('projects.workTypes.addWorkType')}</span>
                            </Button>
                        )}
                    </CardHeader>
                    <CardContent className="space-y-2">
                        {issueTypes.map((it) => {
                            const active = projectUsesType(it.id);
                            const isSelected = selectedType?.id === it.id;
                            return (
                                <div
                                    key={it.id}
                                    className={`flex items-center justify-between gap-2 rounded-lg border px-3 py-2 text-xs transition-colors ${
                                        isSelected
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/40'
                                            : 'border-[var(--border-subtle)] bg-[var(--bg-surface)]'
                                    } ${active ? '' : 'opacity-60'}`}
                                >
                                    <div className="flex min-w-0 items-center gap-2.5">
                                        {canAdminister && (
                                            <input
                                                type="checkbox"
                                                className="h-3.5 w-3.5 cursor-pointer accent-[var(--accent-fg)]"
                                                checked={active}
                                                onChange={() => toggleProjectIssueType(it.id)}
                                                aria-label={t('projects.useIssueTypeInProject', { name: it.name })}
                                                data-testid={`project-issue-type-${it.slug}`}
                                            />
                                        )}
                                        <IssueTypeIcon slug={it.slug} icon={it.icon} color={it.color} size={14} />
                                        <button
                                            type="button"
                                            onClick={() => selectType(it.id)}
                                            className="cursor-pointer truncate text-left font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)]"
                                        >
                                            {it.name}
                                        </button>
                                        <Badge variant="outline" className="text-[10px]">
                                            L{it.hierarchy_level}
                                        </Badge>
                                    </div>
                                    <div className="flex shrink-0 items-center gap-1">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            className="h-6 px-2 text-[11px]"
                                            onClick={() => selectType(it.id)}
                                        >
                                            {t('projects.workTypes.configureBtn')}
                                        </Button>
                                        {canAdminister && !it.is_system && (
                                            <button
                                                type="button"
                                                aria-label={t('ui.removeIssueType')}
                                                title={t('ui.removeIssueType')}
                                                onClick={() => router.delete(`/organizations/issue-types/${it.id}`)}
                                                className="cursor-pointer p-1 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                            >
                                                <Trash2 className="size-3.5" />
                                            </button>
                                        )}
                                    </div>
                                </div>
                            );
                        })}
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Tag className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.categoriesTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        {canAdminister && (
                            <form onSubmit={addCategory} className="flex gap-2">
                                <Input
                                    value={catName}
                                    onChange={(e) => setCatName(e.target.value)}
                                    placeholder={t('projects.categoryNamePlaceholder')}
                                    className="h-8 text-xs"
                                />
                                <Button type="submit" size="sm" className="h-8 text-xs">
                                    <Plus className="size-3.5" />
                                    <span>{t('common.add')}</span>
                                </Button>
                            </form>
                        )}

                        <div className="flex flex-wrap gap-2">
                            {categories.map((c) => (
                                <Badge key={c.id} variant="outline" className="gap-1.5 py-1.5">
                                    <span>{c.name}</span>
                                    {canAdminister && (
                                        <button
                                            type="button"
                                            aria-label={t('ui.removeCategory')}
                                            title={t('ui.removeCategory')}
                                            onClick={() => router.delete(`/organizations/project-categories/${c.id}`)}
                                            className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                        >
                                            ×
                                        </button>
                                    )}
                                </Badge>
                            ))}
                        </div>
                    </CardContent>
                </Card>
            </div>

            {/* Add Work Type Modal */}
            <Dialog open={Boolean(addModalOpen)} onOpenChange={(v) => onAddModalOpenChange?.(v)}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>{t('projects.workTypes.addWorkType')}</DialogTitle>
                        <DialogDescription>{t('projects.workTypes.addModalDesc')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={addIssueType} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.issueTypeNamePlaceholder')}</Label>
                            <Input
                                value={typeName}
                                onChange={(e) => setTypeName(e.target.value)}
                                placeholder={t('projects.issueTypeNamePlaceholder')}
                                required
                            />
                        </div>
                        <div className="space-y-1.5">
                            <Label className="text-xs">{t('projects.workTypes.hierarchyLevel')}</Label>
                            <Select value={typeLevel} onValueChange={setTypeLevel}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="5">L5 · Initiative</SelectItem>
                                    <SelectItem value="4">L4 · Theme</SelectItem>
                                    <SelectItem value="3">L3 · Feature</SelectItem>
                                    <SelectItem value="2">{t('projects.epicLevel')}</SelectItem>
                                    <SelectItem value="1">{t('projects.standardLevel')}</SelectItem>
                                    <SelectItem value="0">{t('projects.subtaskLevel')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => onAddModalOpenChange?.(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.add')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Role Restrictions Modal */}
            <Dialog open={restrictModalOpen} onOpenChange={setRestrictModalOpen}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>
                            {t('projects.workTypes.restrictTitle', { name: selectedType?.name ?? '' })}
                        </DialogTitle>
                        <DialogDescription>{t('projects.workTypes.restrictDesc')}</DialogDescription>
                    </DialogHeader>
                    <div className="space-y-2 py-2">
                        {roles.map((role) => {
                            const checked = restrictedRoleIds.includes(role.id);
                            return (
                                <label
                                    key={role.id}
                                    className="flex cursor-pointer items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-2 text-xs hover:bg-[var(--bg-hover)]"
                                >
                                    <span className="font-medium text-[var(--text-primary)]">{role.name}</span>
                                    <input
                                        type="checkbox"
                                        checked={checked}
                                        onChange={() => {
                                            const next = checked
                                                ? restrictedRoleIds.filter((id) => id !== role.id)
                                                : [...restrictedRoleIds, role.id];
                                            setDraftRoles(next);
                                        }}
                                        className="h-3.5 w-3.5 accent-[var(--accent-fg)]"
                                    />
                                </label>
                            );
                        })}
                    </div>
                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="outline" onClick={() => setRestrictModalOpen(false)}>
                            {t('common.done')}
                        </Button>
                    </div>
                </DialogContent>
            </Dialog>
        </div>
    );
}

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
            { preserveScroll: true },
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
    const AccessIcon = accessBannerCopy[accessLevel].icon;

    return (
        <div className="space-y-6" data-testid="project-access-section">
            {/* Access Level Selector & Banner (Jira Access header) */}
            <Card>
                <CardContent className="flex flex-wrap items-center justify-between gap-4 pt-5">
                    <div className="flex min-w-0 flex-1 items-start gap-3">
                        <div className="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                            <AccessIcon className="size-4" />
                        </div>
                        <div className="min-w-0 space-y-0.5">
                            <p className="text-sm font-semibold text-[var(--text-primary)]">
                                {accessBannerCopy[accessLevel].title}
                            </p>
                            <p className="text-xs text-[var(--text-muted)]">{accessBannerCopy[accessLevel].desc}</p>
                        </div>
                    </div>
                    <Select
                        disabled={!canAdminister}
                        value={accessLevel}
                        onValueChange={(v) => changeAccessLevel(v as ProjectAccessLevel)}
                    >
                        <SelectTrigger className="w-44 text-xs" data-testid="project-access-level-select">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="open">{t('projects.access.levelOpen')}</SelectItem>
                            <SelectItem value="limited">{t('projects.access.levelLimited')}</SelectItem>
                            <SelectItem value="private">{t('projects.access.levelPrivate')}</SelectItem>
                        </SelectContent>
                    </Select>
                </CardContent>
            </Card>

            {/* Tabs: Current users | Access requests */}
            <div className="inline-flex rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-1">
                <button
                    type="button"
                    onClick={() => setTab('users')}
                    data-testid="access-tab-users"
                    className={`cursor-pointer rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
                        tab === 'users'
                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    }`}
                >
                    {t('projects.access.tabUsers')} ({roleAssignments.length})
                </button>
                <button
                    type="button"
                    onClick={() => setTab('requests')}
                    data-testid="access-tab-requests"
                    className={`cursor-pointer rounded-md px-3 py-1.5 text-xs font-medium transition-colors ${
                        tab === 'requests'
                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                    }`}
                >
                    {t('projects.access.tabRequests')} · {pendingRequests.length}
                </button>
            </div>

            {tab === 'users' ? (
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Users className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.accessRolesTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        {canAdminister && (
                            <form onSubmit={submitRole} className="grid gap-2.5 sm:grid-cols-4">
                                <Select
                                    value={roleForm.data.project_role_id}
                                    onValueChange={(val) => roleForm.setData('project_role_id', val)}
                                >
                                    <SelectTrigger>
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

                                <Select
                                    value={roleForm.data.subject_type}
                                    onValueChange={(val: 'user' | 'group') => {
                                        const defaultId =
                                            val === 'user'
                                                ? users[0]?.id
                                                    ? String(users[0].id)
                                                    : ''
                                                : groups[0]?.id
                                                  ? String(groups[0].id)
                                                  : '';
                                        roleForm.setData((prev) => ({
                                            ...prev,
                                            subject_type: val,
                                            subject_id: defaultId,
                                        }));
                                    }}
                                >
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="user">{t('projects.subjectUser')}</SelectItem>
                                        <SelectItem value="group">{t('projects.subjectGroup')}</SelectItem>
                                    </SelectContent>
                                </Select>

                                <Select
                                    value={roleForm.data.subject_id}
                                    onValueChange={(val) => roleForm.setData('subject_id', val)}
                                >
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {roleForm.data.subject_type === 'user'
                                            ? users.map((u) => (
                                                  <SelectItem key={u.id} value={String(u.id)}>
                                                      {u.name}
                                                  </SelectItem>
                                              ))
                                            : groups.map((g) => (
                                                  <SelectItem key={g.id} value={String(g.id)}>
                                                      {g.name}
                                                  </SelectItem>
                                              ))}
                                    </SelectContent>
                                </Select>

                                <Button type="submit" size="sm">
                                    <UserPlus className="size-4" />
                                    <span>{t('projects.assignRole')}</span>
                                </Button>
                            </form>
                        )}

                        {/* Search & Filter bar */}
                        <div className="flex flex-wrap items-center gap-2">
                            <div className="relative min-w-[200px] flex-1">
                                <Search className="pointer-events-none absolute top-2.5 left-2.5 size-3.5 text-[var(--text-muted)]" />
                                <Input
                                    value={search}
                                    onChange={(e) => setSearch(e.target.value)}
                                    placeholder={t('projects.access.searchPlaceholder')}
                                    className="h-8 pl-8 text-xs"
                                />
                            </div>
                            <Select
                                value={typeFilter}
                                onValueChange={(v) => setTypeFilter(v as 'all' | 'user' | 'group')}
                            >
                                <SelectTrigger className="h-8 w-32 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="all">{t('projects.access.allTypes')}</SelectItem>
                                    <SelectItem value="user">{t('projects.subjectUser')}</SelectItem>
                                    <SelectItem value="group">{t('projects.subjectGroup')}</SelectItem>
                                </SelectContent>
                            </Select>
                            <Select value={roleFilter} onValueChange={setRoleFilter}>
                                <SelectTrigger className="h-8 w-40 text-xs">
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
                        </div>

                        {filteredAssignments.length === 0 ? (
                            <p className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] py-6 text-center text-sm text-[var(--text-muted)]">
                                {t('projects.noAssignments')}
                            </p>
                        ) : (
                            <div className="overflow-x-auto rounded-lg border border-[var(--border-subtle)]">
                                <table className="w-full text-left text-xs">
                                    <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        <tr>
                                            <th className="px-4 py-2.5">{t('projects.access.nameCol')}</th>
                                            <th className="px-4 py-2.5">{t('projects.access.typeCol')}</th>
                                            <th className="px-4 py-2.5">{t('projects.access.roleCol')}</th>
                                            <th className="px-4 py-2.5 text-right">{t('projects.access.actionCol')}</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-subtle)]">
                                        {filteredAssignments.map((a) => (
                                            <tr key={a.id} className="hover:bg-[var(--bg-hover)]/40">
                                                <td className="px-4 py-2.5 font-medium text-[var(--text-primary)]">
                                                    {a.subject_label}
                                                </td>
                                                <td className="px-4 py-2.5">
                                                    <Badge variant="outline" className="capitalize">
                                                        {a.subject_type}
                                                    </Badge>
                                                </td>
                                                <td className="px-4 py-2.5">
                                                    {canAdminister ? (
                                                        <Select
                                                            value={String(a.project_role_id)}
                                                            onValueChange={(nextRole) =>
                                                                updateRoleInline(a.id, nextRole)
                                                            }
                                                        >
                                                            <SelectTrigger
                                                                className="h-7 w-40 text-xs"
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
                                                        <Badge variant="primary">{a.role_name}</Badge>
                                                    )}
                                                </td>
                                                <td className="px-4 py-2.5 text-right">
                                                    {canAdminister && (
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            aria-label={t('ui.removeRoleAssignment')}
                                                            title={t('ui.removeRoleAssignment')}
                                                            onClick={() =>
                                                                router.delete(`/projects/${project.id}/roles`, {
                                                                    data: { assignment_id: a.id },
                                                                    preserveScroll: true,
                                                                })
                                                            }
                                                        >
                                                            <Trash2 className="size-4 text-[var(--danger-fg)]" />
                                                        </Button>
                                                    )}
                                                </td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        )}
                    </CardContent>
                </Card>
            ) : (
                <Card data-testid="access-requests-card">
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <UserCheck className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.access.requestsTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('projects.access.requestsSubtitle')}</CardDescription>
                    </CardHeader>
                    <CardContent>
                        {accessRequests.length === 0 ? (
                            <p className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] py-8 text-center text-sm text-[var(--text-muted)]">
                                {t('projects.access.noRequests')}
                            </p>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-subtle)]">
                                {accessRequests.map((req) => (
                                    <div
                                        key={req.id}
                                        className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-xs"
                                    >
                                        <div className="min-w-0 space-y-0.5">
                                            <div className="flex items-center gap-2">
                                                <span className="font-medium text-[var(--text-primary)]">
                                                    {req.user_name}
                                                </span>
                                                <span className="text-[var(--text-muted)]">{req.user_email}</span>
                                                <Badge
                                                    variant={
                                                        req.status === 'approved'
                                                            ? 'success'
                                                            : req.status === 'denied'
                                                              ? 'danger'
                                                              : 'warning'
                                                    }
                                                    className="capitalize text-[10px]"
                                                >
                                                    {req.status}
                                                </Badge>
                                            </div>
                                            {req.message && (
                                                <p className="text-[var(--text-secondary)]">{req.message}</p>
                                            )}
                                        </div>
                                        {req.status === 'pending' && canAdminister && (
                                            <div className="flex items-center gap-2">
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
                                                    <SelectTrigger className="h-7 w-36 text-xs">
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
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    className="h-7 gap-1 text-xs"
                                                    onClick={() => approveRequest(req)}
                                                >
                                                    <Check className="size-3" />
                                                    <span>{t('projects.access.approve')}</span>
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-7 text-xs text-[var(--danger-fg)]"
                                                    onClick={() => denyRequest(req.id)}
                                                >
                                                    {t('projects.access.deny')}
                                                </Button>
                                            </div>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            )}

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Shield className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('projects.effectivePermissions')}</span>
                    </CardTitle>
                </CardHeader>
                <CardContent className="flex flex-wrap gap-1.5">
                    {grantedPermissions.map((perm) => (
                        <Badge key={perm} variant="success" className="font-mono text-[11px]">
                            {perm}
                        </Badge>
                    ))}
                </CardContent>
            </Card>
        </div>
    );
}
