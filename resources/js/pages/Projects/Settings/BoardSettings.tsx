import { Head, router } from '@inertiajs/react';
import { ArrowDown, ArrowUp, Plus, Save, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { quickFilterJqlMode, readWipLimits, toggleColumnStatus } from '@/components/boards/boardView';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type {
    BoardColumnDto,
    BoardDto,
    BoardQuickFilterDto,
    BoardSwimlaneBy,
    ExtendedBoardCardLayout,
    SwimlaneQueryItem,
} from '@/types/board';
import type { StatusDto } from '@/types/issue';
import type { Project } from '@/types/org';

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
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('agile.boardSettings.title')}`} />
            <form onSubmit={handleSave} className="space-y-6">
                <div className="flex items-center justify-between gap-3">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="board-settings-title">
                            {t('agile.boardSettings.title')}
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {project.name} ({project.key})
                        </p>
                    </div>
                    {canAdminister && (
                        <Button
                            type="submit"
                            disabled={saving || invalidColumns || conflict}
                            data-testid="save-board-settings-btn"
                            className="gap-1.5"
                        >
                            <Save className="h-4 w-4" />
                            <span>{saving ? t('common.saving') : t('agile.boardSettings.saveSettings')}</span>
                        </Button>
                    )}
                </div>
                {conflict && (
                    <p role="alert" className="text-sm text-[var(--danger-fg)]">
                        {t('agile.boardSettings.concurrentChange')}
                    </p>
                )}

                {/* General & Swimlanes */}
                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">{t('agile.boardSettings.generalTitle')}</CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="grid gap-4 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('agile.boardSettings.boardName')}</Label>
                                <Input
                                    disabled={!canAdminister}
                                    value={boardName}
                                    onChange={(e) => setBoardName(e.target.value)}
                                    required
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('agile.board.swimlanes')}</Label>
                                <Select
                                    disabled={!canAdminister}
                                    value={swimlaneBy}
                                    onValueChange={(v: BoardSwimlaneBy) => setSwimlaneBy(v)}
                                >
                                    <SelectTrigger data-testid="swimlane-select">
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
                            </div>
                        </div>

                        {swimlaneBy === 'query' && (
                            <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
                                <div className="flex items-center justify-between">
                                    <Label className="text-xs">{t('ui.querySwimlanes')}</Label>
                                    {canAdminister && (
                                        <Button type="button" size="sm" variant="outline" onClick={addSwimlaneQuery}>
                                            <Plus className="h-3.5 w-3.5 mr-1" />
                                            {t('ui.addQueryLane')}
                                        </Button>
                                    )}
                                </div>
                                {swimlaneQueries.map((sq, idx) => (
                                    <div key={idx} className="flex items-center gap-2">
                                        <Input
                                            disabled={!canAdminister}
                                            value={sq.name}
                                            onChange={(e) =>
                                                setSwimlaneQueries((prev) =>
                                                    prev.map((q, i) =>
                                                        i === idx ? { ...q, name: e.target.value } : q,
                                                    ),
                                                )
                                            }
                                            placeholder={t('ui.laneNamePlaceholder')}
                                            className="h-8 text-xs"
                                        />
                                        <Input
                                            disabled={!canAdminister}
                                            value={String((sq.filter_spec?.priority as string) ?? '')}
                                            onChange={(e) =>
                                                setSwimlaneQueries((prev) =>
                                                    prev.map((q, i) =>
                                                        i === idx
                                                            ? { ...q, filter_spec: { priority: e.target.value } }
                                                            : q,
                                                    ),
                                                )
                                            }
                                            placeholder={t('ui.prioritySlugPlaceholder')}
                                            className="h-8 text-xs"
                                        />
                                        <Input
                                            disabled={!canAdminister}
                                            value={sq.jql ?? ''}
                                            onChange={(e) =>
                                                setSwimlaneQueries((prev) =>
                                                    prev.map((q, i) => (i === idx ? { ...q, jql: e.target.value } : q)),
                                                )
                                            }
                                            placeholder="JQL (e.g. priority = High)"
                                            className="h-8 font-mono text-xs"
                                        />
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
                                                className="h-8 w-8 text-[var(--danger-fg)]"
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {/* Columns & Multi-status mapping & WIP */}
                <Card id="board-columns">
                    <CardHeader className="flex flex-row items-center justify-between">
                        <CardTitle className="text-base">{t('agile.boardSettings.columnsTitle')}</CardTitle>
                        {canAdminister && (
                            <Button type="button" size="sm" variant="outline" onClick={addColumn}>
                                <Plus className="h-3.5 w-3.5 mr-1" />
                                {t('agile.boardSettings.addColumn')}
                            </Button>
                        )}
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {columns.map((col, idx) => (
                            <div
                                key={idx}
                                className="rounded-lg border border-[var(--border-default)] p-3 space-y-3"
                                data-testid={`settings-column-${idx}`}
                            >
                                <div className="flex flex-wrap items-center gap-2">
                                    <Input
                                        disabled={!canAdminister}
                                        value={col.name}
                                        onChange={(e) =>
                                            setColumns((prev) =>
                                                prev.map((c, i) => (i === idx ? { ...c, name: e.target.value } : c)),
                                            )
                                        }
                                        className="w-48 h-8 text-xs font-semibold"
                                        placeholder={t('agile.boardSettings.columnName')}
                                        required
                                    />
                                    <Input
                                        type="number"
                                        min="0"
                                        disabled={!canAdminister}
                                        value={col.min_wip}
                                        onChange={(e) =>
                                            setColumns((prev) =>
                                                prev.map((c, i) => (i === idx ? { ...c, min_wip: e.target.value } : c)),
                                            )
                                        }
                                        className="w-24 h-8 text-xs"
                                        placeholder={t('agile.boardSettings.minWip')}
                                    />
                                    <Input
                                        type="number"
                                        min="0"
                                        disabled={!canAdminister}
                                        value={col.max_wip}
                                        onChange={(e) =>
                                            setColumns((prev) =>
                                                prev.map((c, i) => (i === idx ? { ...c, max_wip: e.target.value } : c)),
                                            )
                                        }
                                        className="w-24 h-8 text-xs"
                                        placeholder={t('agile.boardSettings.maxWip')}
                                    />

                                    {canAdminister && (
                                        <div className="ml-auto flex items-center gap-1">
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('ui.moveUp')}
                                                title={t('ui.moveUp')}
                                                onClick={() => moveColumn(idx, -1)}
                                                disabled={idx === 0}
                                                className="h-7 w-7"
                                            >
                                                <ArrowUp className="h-3.5 w-3.5" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('ui.moveDown')}
                                                title={t('ui.moveDown')}
                                                onClick={() => moveColumn(idx, 1)}
                                                disabled={idx === columns.length - 1}
                                                className="h-7 w-7"
                                            >
                                                <ArrowDown className="h-3.5 w-3.5" />
                                            </Button>
                                            {columns.length > 1 && (
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    onClick={() =>
                                                        setColumns((prev) => prev.filter((_, i) => i !== idx))
                                                    }
                                                    className="h-7 w-7 text-[var(--danger-fg)]"
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            )}
                                        </div>
                                    )}
                                </div>

                                <div className="flex flex-wrap gap-2">
                                    {statuses.map((st) => {
                                        const checked = col.status_ids.includes(st.id);
                                        return (
                                            <button
                                                key={st.id}
                                                type="button"
                                                disabled={!canAdminister}
                                                aria-pressed={checked}
                                                onClick={() =>
                                                    setColumns((current) => toggleColumnStatus(current, idx, st.id))
                                                }
                                                className={`inline-flex items-center gap-1.5 rounded-md border px-2 py-1 text-xs cursor-pointer ${
                                                    checked
                                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                        : 'border-[var(--border-default)] text-[var(--text-muted)]'
                                                }`}
                                            >
                                                <span>{st.name}</span>
                                                <Badge variant="outline" className="text-[9px] px-1 py-0">
                                                    {st.category}
                                                </Badge>
                                            </button>
                                        );
                                    })}
                                </div>
                                {!limits[idx] && (
                                    <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                        {t('agile.board.limitInvalid')}
                                    </p>
                                )}
                            </div>
                        ))}
                        {duplicateStatuses && (
                            <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                {t('agile.board.duplicateStatusMapping')}
                            </p>
                        )}
                    </CardContent>
                </Card>

                {/* Quick Filters */}
                <Card id="board-quick-filters">
                    <CardHeader className="flex flex-row items-center justify-between">
                        <CardTitle className="text-base">{t('agile.boardSettings.quickFiltersTitle')}</CardTitle>
                        {canAdminister && (
                            <Button type="button" size="sm" variant="outline" onClick={addQuickFilter}>
                                <Plus className="h-3.5 w-3.5 mr-1" />
                                {t('agile.boardSettings.addQuickFilter')}
                            </Button>
                        )}
                    </CardHeader>
                    <CardContent className="space-y-2.5">
                        {quickFilters.map((qf, idx) => (
                            <div key={idx} className="flex flex-wrap items-center gap-2">
                                <Input
                                    disabled={!canAdminister}
                                    value={qf.name}
                                    onChange={(e) =>
                                        setQuickFilters((prev) =>
                                            prev.map((item, i) =>
                                                i === idx ? { ...item, name: e.target.value } : item,
                                            ),
                                        )
                                    }
                                    className="w-44 h-8 text-xs"
                                    placeholder={t('agile.boardSettings.filterName')}
                                    required
                                />
                                <Select
                                    disabled={!canAdminister}
                                    value={qf.preset}
                                    onValueChange={(v) =>
                                        setQuickFilters((prev) =>
                                            prev.map((item, i) => (i === idx ? { ...item, preset: v } : item)),
                                        )
                                    }
                                >
                                    <SelectTrigger className="w-44 h-8 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="only_my_issues">{t('ui.presetOnlyMyIssues')}</SelectItem>
                                        <SelectItem value="recently_updated">
                                            {t('ui.presetRecentlyUpdated')}
                                        </SelectItem>
                                        <SelectItem value="blocked">{t('ui.presetBlocked')}</SelectItem>
                                        <SelectItem value="custom">{t('ui.presetCustomRule')}</SelectItem>
                                    </SelectContent>
                                </Select>
                                {qf.preset === 'custom' && (
                                    <>
                                        <Input
                                            disabled={!canAdminister}
                                            value={qf.priority}
                                            onChange={(e) =>
                                                setQuickFilters((prev) =>
                                                    prev.map((item, i) =>
                                                        i === idx ? { ...item, priority: e.target.value } : item,
                                                    ),
                                                )
                                            }
                                            placeholder={t('ui.prioritySlugPlaceholder')}
                                            className="w-32 h-8 text-xs"
                                        />
                                        <Input
                                            disabled={!canAdminister}
                                            value={qf.text}
                                            onChange={(e) =>
                                                setQuickFilters((prev) =>
                                                    prev.map((item, i) =>
                                                        i === idx ? { ...item, text: e.target.value } : item,
                                                    ),
                                                )
                                            }
                                            placeholder={t('common.search')}
                                            className="w-36 h-8 text-xs"
                                        />
                                        <Input
                                            disabled={!canAdminister}
                                            value={qf.jql}
                                            onChange={(e) =>
                                                setQuickFilters((prev) =>
                                                    prev.map((item, i) =>
                                                        i === idx ? { ...item, jql: e.target.value } : item,
                                                    ),
                                                )
                                            }
                                            placeholder="JQL (e.g. assignee = currentUser())"
                                            className="min-w-48 flex-1 h-8 font-mono text-xs"
                                        />
                                    </>
                                )}
                                {canAdminister && quickFilterJqlMode(qf) === 'confirm-custom' && (
                                    <label className="flex items-center gap-2 text-xs">
                                        <Checkbox
                                            checked={qf.clearCustomJql ?? false}
                                            onCheckedChange={(checked) =>
                                                setQuickFilters((prev) =>
                                                    prev.map((item, i) =>
                                                        i === idx
                                                            ? { ...item, clearCustomJql: checked === true }
                                                            : item,
                                                    ),
                                                )
                                            }
                                        />
                                        {t('agile.boardSettings.replaceCustomJql')}
                                    </label>
                                )}
                                {canAdminister && (
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant="ghost"
                                        aria-label={t('ui.deleteQuickFilter')}
                                        title={t('ui.deleteQuickFilter')}
                                        onClick={() => setQuickFilters((prev) => prev.filter((_, i) => i !== idx))}
                                        className="h-8 w-8 text-[var(--danger-fg)]"
                                    >
                                        <Trash2 className="h-3.5 w-3.5" />
                                    </Button>
                                )}
                            </div>
                        ))}
                    </CardContent>
                </Card>

                {/* Card Layout */}
                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">{t('agile.boardSettings.cardLayoutTitle')}</CardTitle>
                    </CardHeader>
                    <CardContent className="grid gap-3 sm:grid-cols-3">
                        {layoutToggles.map((item) => {
                            const checked = cardLayout[item.key] !== false;
                            return (
                                <label
                                    key={item.key}
                                    className="flex items-center gap-2 rounded-md border border-[var(--border-default)] px-3 py-2 text-xs cursor-pointer"
                                >
                                    <Checkbox
                                        disabled={!canAdminister}
                                        checked={checked}
                                        onCheckedChange={(v) =>
                                            setCardLayout((prev) => ({ ...prev, [item.key]: Boolean(v) }))
                                        }
                                    />
                                    <span>{item.label}</span>
                                </label>
                            );
                        })}
                    </CardContent>
                </Card>
            </form>
        </ProjectLayout>
    );
}
