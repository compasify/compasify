import {
    DndContext,
    type DragEndEvent,
    PointerSensor,
    closestCorners,
    useDroppable,
    useSensor,
    useSensors,
} from '@dnd-kit/core';
import { SortableContext, arrayMove, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { Head, Link, router, usePage } from '@inertiajs/react';
import { ArrowLeft, Plus, Settings2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { DashboardGadgetCard } from '@/components/gadgets/DashboardGadgetCard';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { AppShell } from '@/layouts/AppShell';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { SprintDto } from '@/types/board';
import type {
    DashboardDto,
    DashboardGadgetDto,
    DashboardLayout,
    DashboardShareScope,
    GadgetType,
    SavedFilterDto,
} from '@/types/search';
import type { GroupDto, Organization, Project, TeamDto } from '@/types/org';

interface DashboardsShowProps extends SharedPageProps {
    organization: Organization;
    dashboard: DashboardDto;
    gadgets: DashboardGadgetDto[];
    canEdit: boolean;
    savedFilters: SavedFilterDto[];
    projects: Project[];
    sprints: SprintDto[];
    groups: GroupDto[];
    teams: TeamDto[];
}

const GADGET_TYPES: GadgetType[] = [
    'assigned_to_me',
    'filter_results',
    'pie_chart',
    'two_dimensional',
    'created_vs_resolved',
    'sprint_health',
    'sprint_burndown',
    'activity_stream',
];

function layoutColumnsCount(layout: DashboardLayout): number {
    if (layout === '1_col') return 1;
    if (layout === '3_col') return 3;
    return 2;
}

function layoutGridClass(layout: DashboardLayout): string {
    switch (layout) {
        case '1_col':
            return 'grid-cols-1';
        case '2_col':
            return 'grid-cols-1 lg:grid-cols-2';
        case '2_col_left':
            return 'grid-cols-1 lg:grid-cols-3 [&>*:first-child]:lg:col-span-2';
        case '2_col_right':
            return 'grid-cols-1 lg:grid-cols-3 [&>*:last-child]:lg:col-span-2';
        case '3_col':
            return 'grid-cols-1 lg:grid-cols-3';
    }
}

function DroppableColumn({
    colIndex,
    children,
    emptyLabel,
    isEmpty,
}: {
    colIndex: number;
    children: React.ReactNode;
    emptyLabel: string;
    isEmpty: boolean;
}) {
    const { setNodeRef, isOver } = useDroppable({ id: `col-${colIndex}` });
    return (
        <div
            ref={setNodeRef}
            className={`min-h-[220px] space-y-4 rounded-xl p-1 transition-colors ${
                isOver ? 'bg-[var(--accent-subtle)]/40 ring-1 ring-[var(--accent-fg)]/40' : ''
            }`}
        >
            {children}
            {isEmpty && (
                <div className="flex h-36 items-center justify-center rounded-xl border border-dashed border-[var(--border-subtle)] text-xs text-[var(--text-muted)]">
                    {emptyLabel}
                </div>
            )}
        </div>
    );
}

export default function DashboardsShow() {
    const { t } = useTranslation();
    const {
        dashboard,
        gadgets: serverGadgets,
        canEdit,
        savedFilters,
        projects,
        sprints,
    } = usePage<DashboardsShowProps>().props;

    const [gadgets, setGadgets] = useState<DashboardGadgetDto[]>(serverGadgets);
    useEffect(() => {
        setGadgets(serverGadgets);
    }, [serverGadgets]);

    const colCount = layoutColumnsCount(dashboard.layout);
    const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 5 } }));

    // Add / Edit Gadget dialog state
    const [gadgetModalOpen, setGadgetModalOpen] = useState(false);
    const [editingGadget, setEditingGadget] = useState<DashboardGadgetDto | null>(null);
    const [gadgetType, setGadgetType] = useState<GadgetType>('assigned_to_me');
    const [gadgetTitle, setGadgetTitle] = useState('');
    const [gadgetCol, setGadgetCol] = useState(0);
    const [cfgFilterId, setCfgFilterId] = useState('');
    const [cfgCql, setCfgCql] = useState('');
    const [cfgGroupBy, setCfgGroupBy] = useState('status');
    const [cfgXField, setCfgXField] = useState('status');
    const [cfgYField, setCfgYField] = useState('priority');
    const [cfgDays, setCfgDays] = useState('14');
    const [cfgLimit, setCfgLimit] = useState('10');
    const [cfgProjectId, setCfgProjectId] = useState('');
    const [cfgSprintId, setCfgSprintId] = useState('');

    // Dashboard Settings dialog state
    const [dashOpen, setDashOpen] = useState(false);
    const [dashName, setDashName] = useState(dashboard.name);
    const [dashLayout, setDashLayout] = useState<DashboardLayout>(dashboard.layout);
    const [dashShare, setDashShare] = useState<DashboardShareScope>(dashboard.share_scope);

    const gadgetsByColumn = useMemo(() => {
        const cols: DashboardGadgetDto[][] = Array.from({ length: colCount }, () => []);
        for (const g of gadgets) {
            const c = Math.max(0, Math.min(colCount - 1, g.column_index));
            cols[c].push(g);
        }
        for (const col of cols) {
            col.sort((a, b) => a.position - b.position || a.id - b.id);
        }
        return cols;
    }, [gadgets, colCount]);

    const persistLayout = (nextGadgets: DashboardGadgetDto[]) => {
        const layout_items = nextGadgets.map((g) => ({
            id: g.id,
            column_index: g.column_index,
            position: g.position,
        }));
        router.patch(
            `/dashboards/${dashboard.id}/gadgets`,
            { layout_items },
            { preserveScroll: true, preserveState: true },
        );
    };

    const handleDragEnd = (event: DragEndEvent) => {
        if (!canEdit) return;
        const { active, over } = event;
        if (!over || active.id === over.id) return;

        const activeId = Number(active.id);
        const activeGadget = gadgets.find((g) => g.id === activeId);
        if (!activeGadget) return;

        let targetCol = activeGadget.column_index;
        let overGadgetId: number | null = null;
        if (typeof over.id === 'string' && over.id.startsWith('col-')) {
            targetCol = Number(over.id.replace('col-', ''));
        } else {
            overGadgetId = Number(over.id);
            const overGadget = gadgets.find((g) => g.id === overGadgetId);
            if (overGadget) targetCol = overGadget.column_index;
        }
        targetCol = Math.max(0, Math.min(colCount - 1, targetCol));

        const srcCol = Math.max(0, Math.min(colCount - 1, activeGadget.column_index));
        const nextCols = gadgetsByColumn.map((col) => [...col]);

        if (srcCol === targetCol) {
            const list = nextCols[srcCol];
            const oldIndex = list.findIndex((g) => g.id === activeId);
            const newIndex = overGadgetId !== null ? list.findIndex((g) => g.id === overGadgetId) : list.length - 1;
            if (oldIndex < 0 || newIndex < 0 || oldIndex === newIndex) return;
            nextCols[srcCol] = arrayMove(list, oldIndex, newIndex);
        } else {
            const oldList = nextCols[srcCol];
            const idx = oldList.findIndex((g) => g.id === activeId);
            if (idx < 0) return;
            const [moved] = oldList.splice(idx, 1);
            const targetList = nextCols[targetCol];
            const insertIdx =
                overGadgetId !== null ? targetList.findIndex((g) => g.id === overGadgetId) : targetList.length;
            const updatedMoved = { ...moved, column_index: targetCol };
            if (insertIdx >= 0) targetList.splice(insertIdx, 0, updatedMoved);
            else targetList.push(updatedMoved);
        }

        const flattened: DashboardGadgetDto[] = [];
        nextCols.forEach((col, ci) => {
            col.forEach((g, pi) => {
                flattened.push({ ...g, column_index: ci, position: pi });
            });
        });

        setGadgets(flattened);
        persistLayout(flattened);
    };

    const openAddGadget = () => {
        setEditingGadget(null);
        setGadgetType('assigned_to_me');
        setGadgetTitle(t('search.dashboards.types.assigned_to_me'));
        setGadgetCol(0);
        setCfgFilterId('');
        setCfgCql('');
        setCfgGroupBy('status');
        setCfgXField('status');
        setCfgYField('priority');
        setCfgDays('14');
        setCfgLimit('10');
        setCfgProjectId(projects[0] ? String(projects[0].id) : '');
        setCfgSprintId('');
        setGadgetModalOpen(true);
    };

    const openEditGadget = (g: DashboardGadgetDto) => {
        setEditingGadget(g);
        setGadgetType(g.gadget_type);
        setGadgetTitle(g.title);
        setGadgetCol(g.column_index);
        const cfg = g.config ?? {};
        const numStr = (v: unknown, fallback = ''): string =>
            typeof v === 'number' || typeof v === 'string' ? String(v) : fallback;
        setCfgFilterId(numStr(cfg.saved_filter_id));
        setCfgCql(typeof cfg.cql === 'string' ? cfg.cql : '');
        setCfgGroupBy(typeof cfg.group_by === 'string' ? cfg.group_by : 'status');
        setCfgXField(typeof cfg.x_field === 'string' ? cfg.x_field : 'status');
        setCfgYField(typeof cfg.y_field === 'string' ? cfg.y_field : 'priority');
        setCfgDays(numStr(cfg.days, '14'));
        setCfgLimit(numStr(cfg.limit, '10'));
        setCfgProjectId(numStr(cfg.project_id));
        setCfgSprintId(numStr(cfg.sprint_id));
        setGadgetModalOpen(true);
    };

    const saveGadget = () => {
        const config: Record<string, unknown> = {
            limit: Number(cfgLimit) || 10,
        };
        if (cfgFilterId) config.saved_filter_id = Number(cfgFilterId);
        if (cfgCql.trim()) config.cql = cfgCql.trim();
        if (gadgetType === 'pie_chart') config.group_by = cfgGroupBy;
        if (gadgetType === 'two_dimensional') {
            config.x_field = cfgXField;
            config.y_field = cfgYField;
        }
        if (gadgetType === 'created_vs_resolved') config.days = Number(cfgDays) || 14;
        if (cfgProjectId) config.project_id = Number(cfgProjectId);
        if (cfgSprintId) config.sprint_id = Number(cfgSprintId);

        if (editingGadget) {
            router.patch(
                `/dashboards/${dashboard.id}/gadgets/${editingGadget.id}`,
                {
                    title: gadgetTitle.trim() || editingGadget.title,
                    column_index: gadgetCol,
                    config: config as never,
                },
                {
                    preserveScroll: true,
                    onSuccess: () => setGadgetModalOpen(false),
                },
            );
        } else {
            router.post(
                `/dashboards/${dashboard.id}/gadgets`,
                {
                    gadget_type: gadgetType,
                    title: gadgetTitle.trim() || t(`search.dashboards.types.${gadgetType}`),
                    column_index: gadgetCol,
                    config: config as never,
                },
                {
                    preserveScroll: true,
                    onSuccess: () => setGadgetModalOpen(false),
                },
            );
        }
    };

    const handleDeleteGadget = (g: DashboardGadgetDto) => {
        router.delete(`/dashboards/${dashboard.id}/gadgets/${g.id}`, { preserveScroll: true });
    };

    const handleSaveDashboardSettings = () => {
        router.patch(
            `/dashboards/${dashboard.id}`,
            {
                name: dashName.trim() || dashboard.name,
                layout: dashLayout,
                share_scope: dashShare,
            },
            {
                preserveScroll: true,
                onSuccess: () => setDashOpen(false),
            },
        );
    };

    return (
        <AppShell>
            <Head title={dashboard.name} />

            <div className="mx-auto max-w-[1440px] space-y-5 px-4 py-6 sm:px-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <div className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
                            <Link href="/dashboards" className="inline-flex items-center gap-1 hover:underline">
                                <ArrowLeft className="h-3.5 w-3.5" />
                                {t('search.dashboards.title')}
                            </Link>
                            {canEdit && <span>· {t('search.dashboards.dragHint')}</span>}
                        </div>
                        <h1 className="mt-1 text-xl font-semibold text-[var(--text-primary)]">{dashboard.name}</h1>
                        {dashboard.description && (
                            <p className="text-xs text-[var(--text-muted)]">{dashboard.description}</p>
                        )}
                    </div>

                    {canEdit && (
                        <div className="flex items-center gap-2">
                            <Button
                                size="sm"
                                variant="outline"
                                onClick={() => setDashOpen(true)}
                                className="gap-1.5 text-xs"
                            >
                                <Settings2 className="h-3.5 w-3.5" />
                                {t('search.dashboards.editDashboard')}
                            </Button>
                            <Button size="sm" onClick={openAddGadget} className="gap-1.5 text-xs">
                                <Plus className="h-3.5 w-3.5" />
                                {t('search.dashboards.addGadget')}
                            </Button>
                        </div>
                    )}
                </div>

                <DndContext sensors={sensors} collisionDetection={closestCorners} onDragEnd={handleDragEnd}>
                    <div className={`grid gap-4 ${layoutGridClass(dashboard.layout)}`}>
                        {gadgetsByColumn.map((colGadgets, colIdx) => (
                            <DroppableColumn
                                key={colIdx}
                                colIndex={colIdx}
                                isEmpty={colGadgets.length === 0}
                                emptyLabel={t('search.dashboards.emptyColumn')}
                            >
                                <SortableContext
                                    items={colGadgets.map((g) => g.id)}
                                    strategy={verticalListSortingStrategy}
                                >
                                    {colGadgets.map((gadget) => (
                                        <DashboardGadgetCard
                                            key={gadget.id}
                                            gadget={gadget}
                                            canEdit={canEdit}
                                            onConfigure={openEditGadget}
                                            onDelete={handleDeleteGadget}
                                        />
                                    ))}
                                </SortableContext>
                            </DroppableColumn>
                        ))}
                    </div>
                </DndContext>
            </div>

            {/* Add/Configure Gadget Dialog */}
            <Dialog open={gadgetModalOpen} onOpenChange={setGadgetModalOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>
                            {editingGadget ? t('search.dashboards.configureGadget') : t('search.dashboards.addGadget')}
                        </DialogTitle>
                    </DialogHeader>
                    <div className="space-y-3 text-xs">
                        {!editingGadget && (
                            <div>
                                <label className="mb-1 block font-medium">{t('search.dashboards.gadgetType')}</label>
                                <Select
                                    value={gadgetType}
                                    onValueChange={(val) => {
                                        const gt = val as GadgetType;
                                        setGadgetType(gt);
                                        setGadgetTitle(t(`search.dashboards.types.${gt}`));
                                    }}
                                >
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {GADGET_TYPES.map((gt) => (
                                            <SelectItem key={gt} value={gt}>
                                                {t(`search.dashboards.types.${gt}`)}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        <div className="grid grid-cols-3 gap-2">
                            <div className="col-span-2">
                                <label className="mb-1 block font-medium">{t('search.dashboards.gadgetTitle')}</label>
                                <Input value={gadgetTitle} onChange={(e) => setGadgetTitle(e.target.value)} />
                            </div>
                            <div>
                                <label className="mb-1 block font-medium">{t('ui.columnLabel')}</label>
                                <Select value={String(gadgetCol)} onValueChange={(val) => setGadgetCol(Number(val))}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {Array.from({ length: colCount }, (_, i) => (
                                            <SelectItem key={i} value={String(i)}>
                                                {t('ui.columnN', { n: i + 1 })}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>

                        {(gadgetType === 'filter_results' ||
                            gadgetType === 'pie_chart' ||
                            gadgetType === 'two_dimensional' ||
                            gadgetType === 'created_vs_resolved') && (
                            <div>
                                <label className="mb-1 block font-medium">{t('search.dashboards.filterOrCql')}</label>
                                <Select
                                    value={cfgFilterId || '__custom__'}
                                    onValueChange={(val) => setCfgFilterId(val === '__custom__' ? '' : val)}
                                >
                                    <SelectTrigger className="mb-1.5 h-8 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__custom__">{t('ui.customCqlBelow')}</SelectItem>
                                        {savedFilters.map((f) => (
                                            <SelectItem key={f.id} value={String(f.id)}>
                                                {f.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Input
                                    value={cfgCql}
                                    onChange={(e) => setCfgCql(e.target.value)}
                                    placeholder="project = DEMO"
                                    className="h-8 font-mono text-xs"
                                />
                            </div>
                        )}

                        {gadgetType === 'pie_chart' && (
                            <div>
                                <label className="mb-1 block font-medium">{t('search.dashboards.groupBy')}</label>
                                <Select value={cfgGroupBy} onValueChange={setCfgGroupBy}>
                                    <SelectTrigger className="h-8 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="status">{t('issues.status')}</SelectItem>
                                        <SelectItem value="priority">{t('issues.priority')}</SelectItem>
                                        <SelectItem value="issuetype">{t('globalCreate.issueTypeLabel')}</SelectItem>
                                        <SelectItem value="assignee">{t('issues.assignee')}</SelectItem>
                                        <SelectItem value="project">{t('globalCreate.projectLabel')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        {gadgetType === 'two_dimensional' && (
                            <div className="grid grid-cols-2 gap-2">
                                <div>
                                    <label className="mb-1 block font-medium">{t('search.dashboards.xField')}</label>
                                    <Select value={cfgXField} onValueChange={setCfgXField}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="status">{t('issues.status')}</SelectItem>
                                            <SelectItem value="priority">{t('issues.priority')}</SelectItem>
                                            <SelectItem value="issuetype">
                                                {t('globalCreate.issueTypeLabel')}
                                            </SelectItem>
                                            <SelectItem value="assignee">{t('issues.assignee')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div>
                                    <label className="mb-1 block font-medium">{t('search.dashboards.yField')}</label>
                                    <Select value={cfgYField} onValueChange={setCfgYField}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="priority">{t('issues.priority')}</SelectItem>
                                            <SelectItem value="status">{t('issues.status')}</SelectItem>
                                            <SelectItem value="issuetype">
                                                {t('globalCreate.issueTypeLabel')}
                                            </SelectItem>
                                            <SelectItem value="assignee">{t('issues.assignee')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>
                        )}

                        {gadgetType === 'created_vs_resolved' && (
                            <div>
                                <label className="mb-1 block font-medium">{t('search.dashboards.windowDays')}</label>
                                <Input
                                    type="number"
                                    min={7}
                                    max={90}
                                    value={cfgDays}
                                    onChange={(e) => setCfgDays(e.target.value)}
                                    className="h-8 text-xs"
                                />
                            </div>
                        )}

                        {(gadgetType === 'sprint_health' || gadgetType === 'sprint_burndown') && (
                            <div className="grid grid-cols-2 gap-2">
                                <div>
                                    <label className="mb-1 block font-medium">{t('globalCreate.projectLabel')}</label>
                                    <Select
                                        value={cfgProjectId || '__first__'}
                                        onValueChange={(val) => setCfgProjectId(val === '__first__' ? '' : val)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__first__">{t('ui.firstProject')}</SelectItem>
                                            {projects.map((p) => (
                                                <SelectItem key={p.id} value={String(p.id)}>
                                                    {p.key}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div>
                                    <label className="mb-1 block font-medium">{t('agile.reports.selectSprint')}</label>
                                    <Select
                                        value={cfgSprintId || '__active__'}
                                        onValueChange={(val) => setCfgSprintId(val === '__active__' ? '' : val)}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__active__">{t('ui.activeSprint')}</SelectItem>
                                            {sprints.map((s) => (
                                                <SelectItem key={s.id} value={String(s.id)}>
                                                    {s.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>
                        )}

                        {(gadgetType === 'assigned_to_me' ||
                            gadgetType === 'filter_results' ||
                            gadgetType === 'activity_stream') && (
                            <div>
                                <label className="mb-1 block font-medium">{t('search.dashboards.maxItems')}</label>
                                <Input
                                    type="number"
                                    min={1}
                                    max={50}
                                    value={cfgLimit}
                                    onChange={(e) => setCfgLimit(e.target.value)}
                                    className="h-8 text-xs"
                                />
                            </div>
                        )}

                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setGadgetModalOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button size="sm" onClick={saveGadget}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            {/* Dashboard Settings Dialog */}
            <Dialog open={dashOpen} onOpenChange={setDashOpen}>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>{t('search.dashboards.editDashboard')}</DialogTitle>
                    </DialogHeader>
                    <div className="space-y-3 text-xs">
                        <div>
                            <label className="mb-1 block font-medium">{t('common.name')}</label>
                            <Input value={dashName} onChange={(e) => setDashName(e.target.value)} />
                        </div>
                        <div>
                            <label className="mb-1 block font-medium">{t('search.dashboards.columnsCount')}</label>
                            <Select value={dashLayout} onValueChange={(v) => setDashLayout(v as DashboardLayout)}>
                                <SelectTrigger className="h-9 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="1_col">{t('search.dashboards.col1')}</SelectItem>
                                    <SelectItem value="2_col">{t('search.dashboards.col2')}</SelectItem>
                                    <SelectItem value="2_col_left">{t('ui.wideLeft')}</SelectItem>
                                    <SelectItem value="2_col_right">{t('ui.wideRight')}</SelectItem>
                                    <SelectItem value="3_col">{t('search.dashboards.col3')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div>
                            <label className="mb-1 block font-medium">{t('search.filters.sharing')}</label>
                            <Select value={dashShare} onValueChange={(v) => setDashShare(v as DashboardShareScope)}>
                                <SelectTrigger className="h-9 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="private">{t('search.dashboards.private')}</SelectItem>
                                    <SelectItem value="organization">{t('search.filters.shareOrg')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button variant="outline" size="sm" onClick={() => setDashOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button size="sm" onClick={handleSaveDashboardSettings}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </AppShell>
    );
}
