import { Head, router } from '@inertiajs/react';
import { ArrowDown, ArrowUp, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { quickFilterJqlMode, readWipLimits, toggleColumnStatus } from '@/components/boards/boardView';
import { StatusCategoryIcon } from '@/components/issues/StatusWorkflowModals';
import {
    SettingsBody,
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsNote,
    SettingsRows,
    SettingsSaveBar,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
import { ProjectSettingsLayout } from '@/layouts/ProjectSettingsLayout';
import { cn } from '@/lib/utils';
import type {
    BoardColumnDto,
    BoardDto,
    BoardQuickFilterDto,
    BoardSwimlaneBy,
    ExtendedBoardCardLayout,
    SwimlaneQueryItem,
} from '@/types/board';
import type { StatusCategory, StatusDto } from '@/types/issue';
import type { Project } from '@/types/org';

const CATEGORY_KEYS: Record<StatusCategory, TranslationKey> = {
    to_do: 'agile.board.categoryToDo',
    in_progress: 'agile.board.categoryInProgress',
    done: 'agile.board.categoryDone',
};

const DELETE_BUTTON = 'text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:size-10';

export default function BoardSettingsPage({
    project,
    board,
    metadataFingerprint,
    columns: initialColumns,
    columnsFingerprint,
    quickFilters: initialFilters,
    quickFiltersFingerprint,
    statuses,
    canAdminister,
}: {
    project: Project;
    board: BoardDto;
    metadataFingerprint: string;
    columns: BoardColumnDto[];
    columnsFingerprint: string;
    quickFilters: BoardQuickFilterDto[];
    quickFiltersFingerprint: string;
    statuses: StatusDto[];
    canAdminister: boolean;
}) {
    const { t } = useTranslation();
    const [boardName, setBoardName] = useState(board.name);
    const [swimlaneBy, setSwimlaneBy] = useState<BoardSwimlaneBy>(board.swimlane_by);
    const [swimlaneQueries, setSwimlaneQueries] = useState<SwimlaneQueryItem[]>(board.swimlane_queries ?? []);
    const [cardLayout, setCardLayout] = useState<ExtendedBoardCardLayout>(board.card_layout ?? {});
    const [columns, setColumns] = useState<
        { id?: number; name: string; min_wip: string; max_wip: string; status_ids: number[] }[]
    >(
        initialColumns.map((c) => ({
            id: c.id,
            name: c.name,
            min_wip: c.min_wip !== null ? String(c.min_wip) : '',
            max_wip: c.max_wip !== null ? String(c.max_wip) : '',
            status_ids: c.status_ids,
        })),
    );
    const [quickFilters, setQuickFilters] = useState<
        {
            id?: number;
            name: string;
            preset: string;
            priority: string;
            text: string;
            jql: string;
            clearCustomJql?: boolean;
            originalSpec?: BoardQuickFilterDto['filter_spec'];
        }[]
    >(
        initialFilters.map((qf) => {
            const spec = qf.filter_spec ?? {};
            return {
                id: qf.id,
                name: qf.name,
                preset: typeof spec.preset === 'string' ? spec.preset : 'custom',
                priority: typeof spec.priority === 'string' ? spec.priority : '',
                text: typeof spec.text === 'string' ? spec.text : '',
                jql: qf.jql ?? '',
                originalSpec: spec,
            };
        }),
    );
    const [saving, setSaving] = useState(false);
    const [conflict, setConflict] = useState(false);
    const [expectedSnapshot] = useState({ metadataFingerprint, columnsFingerprint, quickFiltersFingerprint });

    const draft = JSON.stringify({ boardName, swimlaneBy, swimlaneQueries, cardLayout, columns, quickFilters });
    const [savedDraft] = useState(draft);

    const moveColumn = (idx: number, dir: -1 | 1) => {
        const nextIdx = idx + dir;
        if (nextIdx < 0 || nextIdx >= columns.length) return;
        const copy = [...columns];
        const [item] = copy.splice(idx, 1);
        copy.splice(nextIdx, 0, item);
        setColumns(copy);
    };

    const limits = columns.map((column) => readWipLimits(column.min_wip, column.max_wip));
    const mappedStatuses = columns.flatMap((column) => column.status_ids);
    const duplicateStatuses = new Set(mappedStatuses).size !== mappedStatuses.length;
    const invalidColumns = duplicateStatuses || limits.includes(null);

    type ColumnDraft = (typeof columns)[number];
    const updateColumn = (idx: number, patch: Partial<ColumnDraft>) =>
        setColumns((prev) => prev.map((column, i) => (i === idx ? { ...column, ...patch } : column)));

    type QuickFilterDraft = (typeof quickFilters)[number];
    const updateQuickFilter = (idx: number, patch: Partial<QuickFilterDraft>) =>
        setQuickFilters((prev) => prev.map((filter, i) => (i === idx ? { ...filter, ...patch } : filter)));

    const updateSwimlaneQuery = (idx: number, patch: Partial<SwimlaneQueryItem>) =>
        setSwimlaneQueries((prev) => prev.map((query, i) => (i === idx ? { ...query, ...patch } : query)));

    const addColumn = () => {
        setColumns((prev) => [...prev, { name: t('ui.newColumnDefault'), min_wip: '', max_wip: '', status_ids: [] }]);
    };

    const addQuickFilter = () => {
        setQuickFilters((prev) => [
            ...prev,
            { name: t('ui.highPriorityDefault'), preset: 'custom', priority: 'high', text: '', jql: '' },
        ]);
    };

    const addSwimlaneQuery = () => {
        setSwimlaneQueries((prev) => [
            ...prev,
            { name: t('ui.urgentLaneDefault'), filter_spec: { priority: 'highest' } },
        ]);
    };

    const handleSave = (e: React.FormEvent) => {
        e.preventDefault();
        if (invalidColumns || saving || conflict) return;
        setSaving(true);
        router.patch(
            `/projects/${project.id}/board/settings`,
            {
                name: boardName,
                swimlane_by: swimlaneBy,
                swimlane_queries: swimlaneQueries as never,
                card_layout: cardLayout as never,
                expected_metadata: expectedSnapshot.metadataFingerprint,
                expected_columns: expectedSnapshot.columnsFingerprint,
                expected_quick_filters: expectedSnapshot.quickFiltersFingerprint,
                columns: columns.map((c, idx) => ({
                    id: c.id ?? null,
                    name: c.name,
                    position: idx,
                    ...limits[idx],
                    status_ids: c.status_ids,
                })) as never,
                quick_filters: quickFilters.map((qf, idx) => {
                    const original = qf.originalSpec;
                    const filter_spec = { ...original };
                    const originalPreset = typeof original?.preset === 'string' ? original.preset : 'custom';
                    if (qf.preset !== originalPreset) {
                        delete filter_spec.preset;
                        if (qf.preset !== 'custom') {
                            filter_spec.preset = qf.preset;
                            delete filter_spec.priority;
                            delete filter_spec.text;
                        }
                    }
                    if (qf.preset === 'custom') {
                        if (qf.priority !== (typeof original?.priority === 'string' ? original.priority : '')) {
                            delete filter_spec.priority;
                            if (qf.priority.trim()) filter_spec.priority = qf.priority.trim();
                        }
                        if (qf.text !== (typeof original?.text === 'string' ? original.text : '')) {
                            delete filter_spec.text;
                            if (qf.text.trim()) filter_spec.text = qf.text.trim();
                        }
                    }
                    const jqlMode = quickFilterJqlMode(qf);
                    const clearJql = jqlMode === 'clear-default' || (jqlMode === 'confirm-custom' && qf.clearCustomJql);
                    const customJql = qf.jql.trim();
                    const jqlField = clearJql
                        ? { jql: null }
                        : qf.preset === 'custom'
                          ? { jql: customJql || null }
                          : {};
                    return {
                        id: qf.id ?? null,
                        name: qf.name,
                        filter_spec,
                        ...jqlField,
                        position: idx,
                    };
                }) as never,
            },
            {
                preserveScroll: true,
                preserveState: 'errors',
                onHttpException: (response) => {
                    if (response.status !== 409) return;
                    setConflict(true);
                    return false;
                },
                onFinish: () => setSaving(false),
            },
        );
    };

    const layoutToggles: { key: keyof ExtendedBoardCardLayout; label: string }[] = [
        { key: 'show_key', label: t('agile.boardSettings.showKey') },
        { key: 'show_assignee', label: t('agile.boardSettings.showAssignee') },
        { key: 'show_priority', label: t('agile.boardSettings.showPriority') },
        { key: 'show_story_points', label: t('agile.boardSettings.showStoryPoints') },
        { key: 'show_labels', label: t('agile.boardSettings.showLabels') },
        { key: 'show_epic', label: t('agile.boardSettings.showEpic') },
        { key: 'show_due_date', label: t('agile.boardSettings.showDueDate') },
        { key: 'show_flagged', label: t('agile.boardSettings.showFlagged') },
        { key: 'show_development', label: t('agile.boardSettings.showDevelopment') },
        { key: 'show_versions', label: t('issues.fixVersions') },
    ];

    return (
        <ProjectSettingsLayout
            project={project}
            activeSection="board-settings"
            onSelectSection={(section) => router.visit(`/projects/${project.id}/settings?section=${section}`)}
            canAdminister={canAdminister}
            title={<span data-testid="board-settings-title">{t('agile.boardSettings.title')}</span>}
            subtitle={t('agile.boardSettings.subtitle')}
        >
            <Head title={`${project.key} · ${t('agile.boardSettings.title')}`} />
            <form onSubmit={handleSave} className="space-y-6">
                <SettingsCard title={t('agile.boardSettings.generalTitle')}>
                    <SettingsBody>
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField id="board-name" label={t('agile.boardSettings.boardName')}>
                                <Input
                                    id="board-name"
                                    disabled={!canAdminister}
                                    value={boardName}
                                    onChange={(e) => setBoardName(e.target.value)}
                                    required
                                />
                            </SettingsField>
                            <SettingsField id="board-swimlanes" label={t('agile.board.swimlanes')}>
                                <Select
                                    disabled={!canAdminister}
                                    value={swimlaneBy}
                                    onValueChange={(v: BoardSwimlaneBy) => setSwimlaneBy(v)}
                                >
                                    <SelectTrigger id="board-swimlanes" data-testid="swimlane-select">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('agile.board.swimlaneNone')}</SelectItem>
                                        <SelectItem value="epic">{t('agile.board.swimlaneEpic')}</SelectItem>
                                        <SelectItem value="assignee">{t('agile.board.swimlaneAssignee')}</SelectItem>
                                        <SelectItem value="stories">{t('agile.board.swimlaneStories')}</SelectItem>
                                        <SelectItem value="priority">{t('agile.board.swimlanePriority')}</SelectItem>
                                        <SelectItem value="issue_type">{t('agile.board.swimlaneIssueType')}</SelectItem>
                                        <SelectItem value="labels">{t('agile.board.swimlaneLabels')}</SelectItem>
                                        <SelectItem value="subtask">{t('agile.board.swimlaneSubtask')}</SelectItem>
                                        <SelectItem value="team">{t('agile.board.swimlaneTeam')}</SelectItem>
                                        <SelectItem value="project">{t('agile.board.swimlaneProject')}</SelectItem>
                                        <SelectItem value="query">{t('agile.board.swimlaneQuery')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        </div>
                    </SettingsBody>

                    {swimlaneBy === 'query' && (
                        <>
                            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border-subtle)] px-5 py-3">
                                <h3 className="text-xs font-semibold text-[var(--text-primary)]">
                                    {t('ui.querySwimlanes')}
                                </h3>
                                {canAdminister && (
                                    <Button type="button" size="sm" variant="outline" onClick={addSwimlaneQuery}>
                                        <Plus className="size-3.5" />
                                        {t('ui.addQueryLane')}
                                    </Button>
                                )}
                            </div>
                            {swimlaneQueries.length === 0 ? (
                                <SettingsEmpty>{t('agile.boardSettings.noQueryLanes')}</SettingsEmpty>
                            ) : (
                                <SettingsRows>
                                    {swimlaneQueries.map((sq, idx) => (
                                        <li key={idx} className="flex items-end gap-2 px-5 py-4">
                                            <div className="grid min-w-0 flex-1 gap-3 sm:grid-cols-3">
                                                <SettingsField
                                                    id={`lane-name-${idx}`}
                                                    label={t('ui.laneNamePlaceholder')}
                                                >
                                                    <Input
                                                        id={`lane-name-${idx}`}
                                                        disabled={!canAdminister}
                                                        value={sq.name}
                                                        onChange={(e) =>
                                                            updateSwimlaneQuery(idx, { name: e.target.value })
                                                        }
                                                    />
                                                </SettingsField>
                                                <SettingsField
                                                    id={`lane-priority-${idx}`}
                                                    label={t('ui.prioritySlugPlaceholder')}
                                                >
                                                    <Input
                                                        id={`lane-priority-${idx}`}
                                                        disabled={!canAdminister}
                                                        value={String((sq.filter_spec?.priority as string) ?? '')}
                                                        onChange={(e) =>
                                                            updateSwimlaneQuery(idx, {
                                                                filter_spec: { priority: e.target.value },
                                                            })
                                                        }
                                                    />
                                                </SettingsField>
                                                <SettingsField id={`lane-jql-${idx}`} label={'JQL'}>
                                                    <Input
                                                        id={`lane-jql-${idx}`}
                                                        disabled={!canAdminister}
                                                        value={sq.jql ?? ''}
                                                        onChange={(e) =>
                                                            updateSwimlaneQuery(idx, { jql: e.target.value })
                                                        }
                                                        placeholder="priority = High"
                                                        className="font-mono text-xs"
                                                    />
                                                </SettingsField>
                                            </div>
                                            {canAdminister && (
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    aria-label={t('ui.deleteSwimlane')}
                                                    title={t('ui.deleteSwimlane')}
                                                    onClick={() =>
                                                        setSwimlaneQueries((prev) => prev.filter((_, i) => i !== idx))
                                                    }
                                                    className={DELETE_BUTTON}
                                                >
                                                    <Trash2 className="size-4" />
                                                </Button>
                                            )}
                                        </li>
                                    ))}
                                </SettingsRows>
                            )}
                        </>
                    )}
                </SettingsCard>

                <SettingsCard
                    id="board-columns"
                    className="scroll-mt-20"
                    title={t('agile.boardSettings.columnsTitle')}
                    count={columns.length}
                    action={
                        canAdminister && (
                            <Button type="button" size="sm" variant="outline" onClick={addColumn}>
                                <Plus className="size-3.5" />
                                {t('agile.boardSettings.addColumn')}
                            </Button>
                        )
                    }
                >
                    {duplicateStatuses && (
                        <SettingsBody>
                            <SettingsNote role="alert" tone="danger">
                                {t('agile.board.duplicateStatusMapping')}
                            </SettingsNote>
                        </SettingsBody>
                    )}
                    <SettingsRows>
                        {columns.map((col, idx) => (
                            <li key={idx} className="space-y-3 px-5 py-4" data-testid={`settings-column-${idx}`}>
                                <div className="flex flex-wrap items-end gap-3">
                                    <div className="grid min-w-0 flex-1 basis-64 grid-cols-2 gap-3 sm:grid-cols-[minmax(0,1fr)_7rem_7rem]">
                                        <SettingsField
                                            id={`column-name-${idx}`}
                                            label={t('agile.boardSettings.columnName')}
                                            className="max-sm:col-span-2"
                                        >
                                            <Input
                                                id={`column-name-${idx}`}
                                                disabled={!canAdminister}
                                                value={col.name}
                                                onChange={(e) => updateColumn(idx, { name: e.target.value })}
                                                required
                                            />
                                        </SettingsField>
                                        <SettingsField id={`column-min-${idx}`} label={t('agile.boardSettings.minWip')}>
                                            <Input
                                                id={`column-min-${idx}`}
                                                disabled={!canAdminister}
                                                value={col.min_wip}
                                                onChange={(e) => updateColumn(idx, { min_wip: e.target.value })}
                                                type="number"
                                                min="0"
                                            />
                                        </SettingsField>
                                        <SettingsField id={`column-max-${idx}`} label={t('agile.boardSettings.maxWip')}>
                                            <Input
                                                id={`column-max-${idx}`}
                                                disabled={!canAdminister}
                                                value={col.max_wip}
                                                onChange={(e) => updateColumn(idx, { max_wip: e.target.value })}
                                                type="number"
                                                min="0"
                                            />
                                        </SettingsField>
                                    </div>
                                    {canAdminister && (
                                        <div className="flex items-center gap-1 max-sm:ml-auto">
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('ui.moveUp')}
                                                title={t('ui.moveUp')}
                                                onClick={() => moveColumn(idx, -1)}
                                                disabled={idx === 0}
                                                className="max-sm:size-10"
                                            >
                                                <ArrowUp className="size-4" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('ui.moveDown')}
                                                title={t('ui.moveDown')}
                                                onClick={() => moveColumn(idx, 1)}
                                                disabled={idx === columns.length - 1}
                                                className="max-sm:size-10"
                                            >
                                                <ArrowDown className="size-4" />
                                            </Button>
                                            {columns.length > 1 && (
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    aria-label={`${t('common.delete')}: ${col.name}`}
                                                    title={t('common.delete')}
                                                    onClick={() =>
                                                        setColumns((prev) => prev.filter((_, i) => i !== idx))
                                                    }
                                                    className={DELETE_BUTTON}
                                                >
                                                    <Trash2 className="size-4" />
                                                </Button>
                                            )}
                                        </div>
                                    )}
                                </div>
                                {!limits[idx] && (
                                    <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                        {t('agile.board.limitInvalid')}
                                    </p>
                                )}

                                <div
                                    role="group"
                                    aria-label={`${t('agile.boardSettings.mappedStatuses')}: ${col.name}`}
                                >
                                    <p className="mb-1.5 text-xs text-[var(--text-muted)]">
                                        {t('agile.boardSettings.mappedStatuses')}
                                    </p>
                                    <div className="flex flex-wrap gap-2">
                                        {statuses.map((st) => {
                                            const checked = col.status_ids.includes(st.id);
                                            const category = CATEGORY_KEYS[st.category]
                                                ? t(CATEGORY_KEYS[st.category])
                                                : st.category;
                                            return (
                                                <button
                                                    key={st.id}
                                                    type="button"
                                                    disabled={!canAdminister}
                                                    aria-pressed={checked}
                                                    title={category}
                                                    onClick={() =>
                                                        setColumns((current) => toggleColumnStatus(current, idx, st.id))
                                                    }
                                                    className={cn(
                                                        'inline-flex min-h-8 items-center gap-1.5 rounded-md border px-2.5 text-xs transition-colors focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none max-sm:min-h-10',
                                                        canAdminister ? 'cursor-pointer' : 'opacity-70',
                                                        checked
                                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                                                            : 'border-[var(--border-default)] text-[var(--text-muted)] hover:bg-[var(--bg-hover)]',
                                                    )}
                                                >
                                                    <StatusCategoryIcon category={st.category} />
                                                    {st.name}
                                                    <span className="sr-only">({category})</span>
                                                </button>
                                            );
                                        })}
                                    </div>
                                </div>
                            </li>
                        ))}
                    </SettingsRows>
                </SettingsCard>

                <SettingsCard
                    id="board-quick-filters"
                    className="scroll-mt-20"
                    title={t('agile.boardSettings.quickFiltersTitle')}
                    count={quickFilters.length || undefined}
                    action={
                        canAdminister && (
                            <Button type="button" size="sm" variant="outline" onClick={addQuickFilter}>
                                <Plus className="size-3.5" />
                                {t('agile.boardSettings.addQuickFilter')}
                            </Button>
                        )
                    }
                >
                    {quickFilters.length === 0 ? (
                        <SettingsEmpty>{t('agile.boardSettings.noQuickFilters')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {quickFilters.map((qf, idx) => (
                                <li key={idx} className="flex items-start gap-2 px-5 py-4">
                                    <div className="grid min-w-0 flex-1 gap-3 sm:grid-cols-2">
                                        <SettingsField
                                            id={`filter-name-${idx}`}
                                            label={t('agile.boardSettings.filterName')}
                                        >
                                            <Input
                                                id={`filter-name-${idx}`}
                                                disabled={!canAdminister}
                                                value={qf.name}
                                                onChange={(e) => updateQuickFilter(idx, { name: e.target.value })}
                                                required
                                            />
                                        </SettingsField>
                                        <SettingsField
                                            id={`filter-preset-${idx}`}
                                            label={t('agile.boardSettings.filterPreset')}
                                        >
                                            <Select
                                                disabled={!canAdminister}
                                                value={qf.preset}
                                                onValueChange={(v) => updateQuickFilter(idx, { preset: v })}
                                            >
                                                <SelectTrigger id={`filter-preset-${idx}`}>
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="only_my_issues">
                                                        {t('ui.presetOnlyMyIssues')}
                                                    </SelectItem>
                                                    <SelectItem value="recently_updated">
                                                        {t('ui.presetRecentlyUpdated')}
                                                    </SelectItem>
                                                    <SelectItem value="blocked">{t('ui.presetBlocked')}</SelectItem>
                                                    <SelectItem value="custom">{t('ui.presetCustomRule')}</SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </SettingsField>
                                        {qf.preset === 'custom' && (
                                            <>
                                                <SettingsField
                                                    id={`filter-priority-${idx}`}
                                                    label={t('ui.prioritySlugPlaceholder')}
                                                >
                                                    <Input
                                                        id={`filter-priority-${idx}`}
                                                        disabled={!canAdminister}
                                                        value={qf.priority}
                                                        onChange={(e) =>
                                                            updateQuickFilter(idx, { priority: e.target.value })
                                                        }
                                                    />
                                                </SettingsField>
                                                <SettingsField id={`filter-text-${idx}`} label={t('common.search')}>
                                                    <Input
                                                        id={`filter-text-${idx}`}
                                                        disabled={!canAdminister}
                                                        value={qf.text}
                                                        onChange={(e) =>
                                                            updateQuickFilter(idx, { text: e.target.value })
                                                        }
                                                    />
                                                </SettingsField>
                                                <SettingsField
                                                    id={`filter-jql-${idx}`}
                                                    label={'JQL'}
                                                    className="sm:col-span-2"
                                                >
                                                    <Input
                                                        id={`filter-jql-${idx}`}
                                                        disabled={!canAdminister}
                                                        value={qf.jql}
                                                        onChange={(e) =>
                                                            updateQuickFilter(idx, { jql: e.target.value })
                                                        }
                                                        placeholder="assignee = currentUser()"
                                                        className="font-mono text-xs"
                                                    />
                                                </SettingsField>
                                            </>
                                        )}
                                        {canAdminister && quickFilterJqlMode(qf) === 'confirm-custom' && (
                                            <label className="flex cursor-pointer items-start gap-2 text-xs text-[var(--text-secondary)] sm:col-span-2">
                                                <Checkbox
                                                    checked={qf.clearCustomJql ?? false}
                                                    onCheckedChange={(checked) =>
                                                        updateQuickFilter(idx, { clearCustomJql: checked === true })
                                                    }
                                                />
                                                {t('agile.boardSettings.replaceCustomJql')}
                                            </label>
                                        )}
                                    </div>
                                    {canAdminister && (
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            aria-label={t('ui.deleteQuickFilter')}
                                            title={t('ui.deleteQuickFilter')}
                                            onClick={() => setQuickFilters((prev) => prev.filter((_, i) => i !== idx))}
                                            className={cn('mt-5', DELETE_BUTTON)}
                                        >
                                            <Trash2 className="size-4" />
                                        </Button>
                                    )}
                                </li>
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>

                <SettingsCard title={t('agile.boardSettings.cardLayoutTitle')}>
                    {layoutToggles.map((item) => (
                        <SettingsToggle
                            key={item.key}
                            id={`card-layout-${item.key}`}
                            label={item.label}
                            className="py-2.5"
                            disabled={!canAdminister}
                            checked={cardLayout[item.key] !== false}
                            onCheckedChange={(checked) => setCardLayout((prev) => ({ ...prev, [item.key]: checked }))}
                        />
                    ))}
                </SettingsCard>

                {canAdminister && (
                    <SettingsCard className="sticky bottom-4 z-10 shadow-sm [&>div:last-child]:border-t-0">
                        {conflict && (
                            <SettingsNote role="alert" tone="danger" className="rounded-none px-5 py-3">
                                {t('agile.boardSettings.concurrentChange')}
                            </SettingsNote>
                        )}
                        <SettingsSaveBar
                            dirty={draft !== savedDraft}
                            processing={saving}
                            disabled={invalidColumns || conflict}
                            saveLabel={t('agile.boardSettings.saveSettings')}
                            data-testid="save-board-settings-btn"
                        />
                    </SettingsCard>
                )}
            </form>
        </ProjectSettingsLayout>
    );
}
