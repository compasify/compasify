import { Head, Link, router } from '@inertiajs/react';
import { GitFork, Plus, Save, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { TransitionFieldConfig, WorkflowDto, WorkflowStatusDto, WorkflowTransitionDto } from '@/types/board';
import {
    editableRules,
    initialTransition,
    removeInvalidRule,
    requiresField,
    toggleRequiredField,
} from './workflowValidators';
import type { ResolutionDto, StatusCategory, StatusDto } from '@/types/issue';
import type { FieldScreenDto } from '@/types/search';
import type { GroupDto, Project, ProjectRole } from '@/types/org';

const SCREEN_FIELDS = ['resolution_id', 'assignee_id', 'priority_id', 'story_points', 'due_date', 'team_id'];

export default function WorkflowEditorPage({
    project,
    selectedWorkflowId,
    workflows,
    statuses,
    roles,
    groups,
    resolutions,
    fieldScreens = [],
    canManage,
}: {
    project: Project | null;
    selectedWorkflowId: number | null;
    workflows: WorkflowDto[];
    statuses: StatusDto[];
    roles: ProjectRole[];
    groups: GroupDto[];
    resolutions: ResolutionDto[];
    fieldScreens?: FieldScreenDto[];
    canManage: boolean;
}) {
    const { t } = useTranslation();
    const initialWf =
        workflows.find((w) => w.id === selectedWorkflowId) ?? workflows.find((w) => w.is_default) ?? workflows[0];

    const [activeWfId, setActiveWfId] = useState<number>(initialWf?.id ?? 0);
    const activeWf = useMemo(() => workflows.find((w) => w.id === activeWfId) ?? workflows[0], [workflows, activeWfId]);

    const [wfName, setWfName] = useState(activeWf?.name ?? '');
    const [nodes, setNodes] = useState<WorkflowStatusDto[]>(activeWf?.statuses ?? []);
    const [transitions, setTransitions] = useState<WorkflowTransitionDto[]>(activeWf?.transitions ?? []);
    const [selectedTransIdx, setSelectedTransIdx] = useState(() => initialTransition(transitions));
    const [saving, setSaving] = useState(false);
    const [saveError, setSaveError] = useState('');
    const [dialogError, setDialogError] = useState('');
    const invalidTransitions = transitions.filter((tr) => tr.validator_errors?.length);

    // Modals for creating workflow, creating status, adding transition
    const [createWfOpen, setCreateWfOpen] = useState(false);
    const [newWfName, setNewWfName] = useState('');
    const [createStatusOpen, setCreateStatusOpen] = useState(false);
    const [newStatusName, setNewStatusName] = useState('');
    const [newStatusCat, setNewStatusCat] = useState<StatusCategory>('in_progress');
    const [addTransOpen, setAddTransOpen] = useState(false);
    const [newTransFrom, setNewTransFrom] = useState<string>('any');
    const [newTransTo, setNewTransTo] = useState<string>(String(statuses[0]?.id ?? ''));
    const [newTransName, setNewTransName] = useState('');

    // Dragging state for canvas nodes
    const canvasRef = useRef<HTMLDivElement | null>(null);
    const draggingRef = useRef<{ statusId: number; offsetX: number; offsetY: number } | null>(null);

    // A failed Inertia visit can replace props before onError. Keep the draft
    // until a successful save or an explicit switch to another workflow.
    const loadedWorkflow = useRef(activeWf?.id);
    useEffect(() => {
        if (activeWf && loadedWorkflow.current !== activeWf.id) {
            loadedWorkflow.current = activeWf.id;
            setWfName(activeWf.name);
            setNodes(activeWf.statuses);
            setTransitions(activeWf.transitions);
            setSelectedTransIdx(initialTransition(activeWf.transitions));
        }
    }, [activeWf]);

    const addStatusNode = (statusIdStr: string) => {
        const sid = Number(statusIdStr);
        const st = statuses.find((s) => s.id === sid);
        if (!st || nodes.some((n) => n.status_id === sid)) return;
        setNodes((prev) => [
            ...prev,
            {
                id: Date.now(),
                workflow_id: activeWf?.id ?? 0,
                status_id: sid,
                pos_x: 120 + prev.length * 160,
                pos_y: 160,
                is_initial: prev.length === 0,
                status: st,
            },
        ]);
    };

    const setInitialNode = (statusId: number) => {
        setNodes((prev) => prev.map((n) => ({ ...n, is_initial: n.status_id === statusId })));
    };

    const removeNode = (statusId: number) => {
        setNodes((prev) => prev.filter((n) => n.status_id !== statusId));
        setTransitions((prev) => prev.filter((tr) => tr.from_status_id !== statusId && tr.to_status_id !== statusId));
        setSelectedTransIdx(null);
    };

    const handleAddTransition = (e: React.FormEvent) => {
        e.preventDefault();
        if (!newTransName.trim() || !newTransTo || !activeWf) return;
        const fromId = newTransFrom === 'any' ? null : Number(newTransFrom);
        const toId = Number(newTransTo);
        const created: WorkflowTransitionDto = {
            id: Date.now(),
            workflow_id: activeWf.id,
            from_status_id: fromId,
            to_status_id: toId,
            name: newTransName.trim(),
            description: null,
            transition_fields: [],
            conditions: [],
            validators: [],
            post_functions: [],
        };
        setTransitions((prev) => {
            const next = [...prev, created];
            setSelectedTransIdx(next.length - 1);
            return next;
        });
        setNewTransName('');
        setAddTransOpen(false);
    };

    const selectedTransition = selectedTransIdx !== null ? (transitions[selectedTransIdx] ?? null) : null;
    const selectedRules = selectedTransition ? editableRules(selectedTransition) : [];

    const updateSelectedTransition = (updater: (tr: WorkflowTransitionDto) => WorkflowTransitionDto) => {
        if (selectedTransIdx === null) return;
        setTransitions((prev) => prev.map((tr, i) => (i === selectedTransIdx ? updater(tr) : tr)));
    };

    const toggleTransitionField = (field: string, required: boolean) => {
        updateSelectedTransition((tr) => {
            const exists = tr.transition_fields.some((f) => f.field === field);
            const nextFields: TransitionFieldConfig[] = exists
                ? tr.transition_fields.filter((f) => f.field !== field)
                : [...tr.transition_fields, { field, required }];
            return { ...tr, transition_fields: nextFields };
        });
    };

    const toggleCondition = (condType: string, extra?: Record<string, unknown>) => {
        updateSelectedTransition((tr) => {
            const exists = tr.conditions.some((c) => c.type === condType);
            const next = exists
                ? tr.conditions.filter((c) => c.type !== condType)
                : [...tr.conditions, { type: condType, ...extra }];
            return { ...tr, conditions: next };
        });
    };

    const toggleValidatorRequiredField = (field: string) => {
        updateSelectedTransition((tr) => {
            if (tr.validator_errors?.length) return tr;
            return { ...tr, validators: toggleRequiredField(editableRules(tr), field) };
        });
    };

    const toggleRequiredComment = () => {
        updateSelectedTransition((tr) => {
            if (tr.validator_errors?.length) return tr;
            const rules = editableRules(tr);
            const exists = rules.some((v) => v.type === 'required_comment' || v.type === 'require_comment');
            const next = exists
                ? rules.filter((v) => v.type !== 'required_comment' && v.type !== 'require_comment')
                : [...rules, { type: 'required_comment' }];
            return { ...tr, validators: next };
        });
    };

    const togglePostFunction = (pfType: string, extra?: Record<string, unknown>) => {
        updateSelectedTransition((tr) => {
            const exists = tr.post_functions.some((pf) => pf.type === pfType);
            const next = exists
                ? tr.post_functions.filter((pf) => pf.type !== pfType)
                : [...tr.post_functions, { type: pfType, ...extra }];
            return { ...tr, post_functions: next };
        });
    };

    const initialCount = nodes.filter((node) => node.is_initial).length;
    const saveWorkflow = () => {
        if (!activeWf || initialCount !== 1 || invalidTransitions.length || !canManage) return;
        setSaving(true);
        router.patch(
            `/organizations/workflows/${activeWf.id}`,
            {
                name: wfName,
                statuses: nodes.map((n) => ({
                    status_id: n.status_id,
                    pos_x: n.pos_x,
                    pos_y: n.pos_y,
                    is_initial: n.is_initial,
                })) as never,
                transitions: transitions.map((tr) => ({
                    from_status_id: tr.from_status_id,
                    to_status_id: tr.to_status_id,
                    name: tr.name,
                    description: tr.description,
                    transition_fields: tr.transition_fields,
                    conditions: tr.conditions,
                    validators: tr.validators,
                    post_functions: tr.post_functions,
                    field_screen_id: tr.field_screen_id ?? null,
                })) as never,
            },
            {
                preserveScroll: true,
                onError: (errors) => setSaveError(Object.values(errors).join(' ')),
                onSuccess: (page) => {
                    setSaveError('');
                    const saved = (page.props.workflows as WorkflowDto[]).find((w) => w.id === activeWf.id);
                    if (saved && loadedWorkflow.current === saved.id) {
                        setTransitions(saved.transitions);
                        setNodes(saved.statuses);
                        setWfName(saved.name);
                    }
                },
                onFinish: () => setSaving(false),
            },
        );
    };

    const createWorkflow = (e: React.FormEvent) => {
        e.preventDefault();
        if (!newWfName.trim()) return;
        router.post(
            '/organizations/workflows',
            { name: newWfName.trim() },
            {
                onError: (errors) => setDialogError(Object.values(errors).join(' ')),
                onSuccess: () => {
                    setNewWfName('');
                    setCreateWfOpen(false);
                },
            },
        );
    };

    const createStatus = (e: React.FormEvent) => {
        e.preventDefault();
        if (!newStatusName.trim()) return;
        router.post(
            '/organizations/statuses',
            { name: newStatusName.trim(), category: newStatusCat },
            {
                onError: (errors) => setDialogError(Object.values(errors).join(' ')),
                onSuccess: () => {
                    setNewStatusName('');
                    setCreateStatusOpen(false);
                },
            },
        );
    };

    const content = (
        <div className="space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight" data-testid="workflow-editor-title">
                        {t('agile.workflows.title')}
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('ui.workflowEditorDescription')}</p>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                    <Link
                        href={
                            project
                                ? `/organizations/workflow-schemes?project_id=${project.id}`
                                : '/organizations/workflow-schemes'
                        }
                    >
                        <Button type="button" size="sm" variant="outline" className="gap-1.5">
                            <GitFork className="h-3.5 w-3.5" />
                            <span>{t('agile.workflows.schemesTitle')}</span>
                        </Button>
                    </Link>
                    {canManage && (
                        <>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => {
                                    setDialogError('');
                                    setCreateStatusOpen(true);
                                }}
                            >
                                <Plus className="h-3.5 w-3.5 mr-1" />
                                {t('agile.workflows.createStatus')}
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => {
                                    setDialogError('');
                                    setCreateWfOpen(true);
                                }}
                                data-testid="create-workflow-btn"
                            >
                                <Plus className="h-3.5 w-3.5 mr-1" />
                                {t('agile.workflows.createWorkflow')}
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                disabled={saving || !activeWf || initialCount !== 1 || invalidTransitions.length > 0}
                                onClick={saveWorkflow}
                                data-testid="save-workflow-btn"
                                className="gap-1.5"
                            >
                                <Save className="h-3.5 w-3.5" />
                                <span>{saving ? t('common.saving') : t('agile.workflows.saveWorkflow')}</span>
                            </Button>
                        </>
                    )}
                </div>
            </div>

            {activeWf && initialCount !== 1 && (
                <p role="alert" className="text-sm text-amber-600">
                    {t('ui.workflowInitialRequired')}
                </p>
            )}
            {saveError && (
                <p role="alert" className="text-sm text-rose-500">
                    {saveError}
                </p>
            )}
            {invalidTransitions.length > 0 && (
                <p role="alert" className="text-sm text-amber-600">
                    {t('ui.workflowValidatorWarning')} {invalidTransitions.map((tr) => tr.name).join(', ')}
                </p>
            )}
            {/* Workflow selector */}
            <div className="flex flex-wrap items-center gap-3">
                <Select
                    value={String(activeWf?.id ?? '')}
                    onValueChange={(v) => {
                        setSaveError('');
                        setActiveWfId(Number(v));
                    }}
                >
                    <SelectTrigger className="w-64 h-9 text-sm" data-testid="workflow-select">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        {workflows.map((w) => (
                            <SelectItem key={w.id} value={String(w.id)}>
                                {w.name} {w.is_default ? t('ui.defaultSuffix') : ''}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>

                <Input
                    disabled={!canManage}
                    value={wfName}
                    onChange={(e) => setWfName(e.target.value)}
                    className="w-64 h-9 text-sm font-medium"
                />

                {canManage && (
                    <div className="flex items-center gap-2 ml-auto">
                        <Select value="" onValueChange={addStatusNode}>
                            <SelectTrigger className="w-48 h-8 text-xs">
                                <SelectValue placeholder={t('agile.workflows.addStatusToCanvas')} />
                            </SelectTrigger>
                            <SelectContent>
                                {statuses
                                    .filter((s) => !nodes.some((n) => n.status_id === s.id))
                                    .map((s) => (
                                        <SelectItem key={s.id} value={String(s.id)}>
                                            {s.name} ({s.category})
                                        </SelectItem>
                                    ))}
                            </SelectContent>
                        </Select>

                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={() => setAddTransOpen(true)}
                            data-testid="add-transition-btn"
                            className="h-8 text-xs"
                        >
                            <Plus className="h-3.5 w-3.5 mr-1" />
                            {t('agile.workflows.addTransition')}
                        </Button>
                    </div>
                )}
            </div>

            <div className="grid gap-5 lg:grid-cols-3">
                {/* Visual Canvas */}
                <Card className="lg:col-span-2 overflow-hidden">
                    <CardHeader className="py-2.5 px-4 border-b border-[var(--border-default)] flex flex-row items-center justify-between">
                        <CardTitle className="text-sm">{t('ui.diagramCanvas')}</CardTitle>
                        <span className="text-[11px] text-[var(--text-muted)]">{t('ui.dragNodesHint')}</span>
                    </CardHeader>
                    <div
                        ref={canvasRef}
                        onPointerMove={(e) => {
                            if (!draggingRef.current || !canvasRef.current || !canManage) return;
                            const rect = canvasRef.current.getBoundingClientRect();
                            const x = Math.max(
                                12,
                                Math.min(rect.width - 170, e.clientX - rect.left - draggingRef.current.offsetX),
                            );
                            const y = Math.max(
                                12,
                                Math.min(rect.height - 70, e.clientY - rect.top - draggingRef.current.offsetY),
                            );
                            const sid = draggingRef.current.statusId;
                            setNodes((prev) =>
                                prev.map((n) =>
                                    n.status_id === sid ? { ...n, pos_x: Math.round(x), pos_y: Math.round(y) } : n,
                                ),
                            );
                        }}
                        onPointerUp={() => {
                            draggingRef.current = null;
                        }}
                        className="relative h-[420px] w-full overflow-auto bg-[var(--bg-surface)] select-none"
                        data-testid="workflow-canvas"
                    >
                        <svg className="pointer-events-none absolute inset-0 h-full w-full">
                            <defs>
                                <marker
                                    id="wf-arrow"
                                    viewBox="0 0 10 10"
                                    refX="8"
                                    refY="5"
                                    markerWidth="6"
                                    markerHeight="6"
                                    orient="auto-start-reverse"
                                >
                                    <path d="M 0 1 L 10 5 L 0 9 z" fill="#0C66E4" />
                                </marker>
                            </defs>
                            {transitions.map((tr, idx) => {
                                if (!tr.from_status_id) return null;
                                const fromNode = nodes.find((n) => n.status_id === tr.from_status_id);
                                const toNode = nodes.find((n) => n.status_id === tr.to_status_id);
                                if (!fromNode || !toNode) return null;
                                const x1 = fromNode.pos_x + 80;
                                const y1 = fromNode.pos_y + 28;
                                const x2 = toNode.pos_x + 80;
                                const y2 = toNode.pos_y + 28;
                                const selected = selectedTransIdx === idx;
                                return (
                                    <line
                                        key={`${tr.id}-${idx}`}
                                        x1={x1}
                                        y1={y1}
                                        x2={x2}
                                        y2={y2}
                                        stroke={selected ? '#E56910' : '#0C66E4'}
                                        strokeWidth={selected ? 2.5 : 1.5}
                                        markerEnd="url(#wf-arrow)"
                                    />
                                );
                            })}
                        </svg>

                        {nodes.map((node) => {
                            const catColor =
                                node.status.category === 'done'
                                    ? 'border-[#1F845A] bg-[#DCFFF1] text-[#1F845A] dark:bg-[#164B35] dark:text-[#7EE2B8]'
                                    : node.status.category === 'in_progress'
                                      ? 'border-[#0C66E4] bg-[#E9F2FF] text-[#0C66E4] dark:bg-[#09326C] dark:text-[#85B8FF]'
                                      : 'border-[#626F86] bg-[#F1F2F4] text-[#44546F] dark:bg-[#2C333A] dark:text-[#B6C2CF]';
                            return (
                                <div
                                    key={node.status_id}
                                    style={{ left: node.pos_x, top: node.pos_y }}
                                    onPointerDown={(e) => {
                                        if (!canManage) return;
                                        const rect = e.currentTarget.getBoundingClientRect();
                                        draggingRef.current = {
                                            statusId: node.status_id,
                                            offsetX: e.clientX - rect.left,
                                            offsetY: e.clientY - rect.top,
                                        };
                                    }}
                                    className={`absolute w-40 rounded-lg border-2 p-2.5 shadow-sm cursor-move ${catColor}`}
                                    data-testid={`workflow-node-${node.status.slug}`}
                                >
                                    <div className="flex items-center justify-between gap-1">
                                        <span className="truncate text-xs font-bold">{node.status.name}</span>
                                        {canManage && nodes.length > 1 && (
                                            <button
                                                type="button"
                                                onClick={(e) => {
                                                    e.stopPropagation();
                                                    removeNode(node.status_id);
                                                }}
                                                className="text-[10px] opacity-70 hover:opacity-100 cursor-pointer"
                                            >
                                                ×
                                            </button>
                                        )}
                                    </div>
                                    <div className="mt-1 flex items-center justify-between text-[10px]">
                                        <span>{node.status.category}</span>
                                        {node.is_initial && (initialCount === 1 || !canManage) ? (
                                            <Badge variant="outline" className="text-[9px] px-1 py-0">
                                                {t('ui.initialBadge')}
                                            </Badge>
                                        ) : (
                                            canManage && (
                                                <button
                                                    type="button"
                                                    onClick={(e) => {
                                                        e.stopPropagation();
                                                        setInitialNode(node.status_id);
                                                    }}
                                                    className="underline cursor-pointer"
                                                >
                                                    {t('agile.workflows.setInitial')}
                                                </button>
                                            )
                                        )}
                                    </div>
                                </div>
                            );
                        })}
                    </div>
                </Card>

                {/* Transitions & Rule Inspector */}
                <Card>
                    <CardHeader className="py-3 px-4 border-b border-[var(--border-default)]">
                        <CardTitle className="text-sm">{t('ui.transitionsAndRules')}</CardTitle>
                    </CardHeader>
                    <CardContent className="p-3 space-y-4">
                        <div className="space-y-1 max-h-44 overflow-y-auto">
                            {transitions.map((tr, idx) => {
                                const fromName = tr.from_status_id
                                    ? (statuses.find((s) => s.id === tr.from_status_id)?.name ?? '?')
                                    : t('ui.anyStatus');
                                const toName = statuses.find((s) => s.id === tr.to_status_id)?.name ?? '?';
                                const selected = selectedTransIdx === idx;
                                return (
                                    <div
                                        key={`${tr.id}-${idx}`}
                                        onClick={() => setSelectedTransIdx(idx)}
                                        data-testid={`workflow-transition-row-${idx}`}
                                        className={`flex items-center justify-between gap-2 rounded-md border px-2.5 py-1.5 text-xs cursor-pointer ${
                                            selected
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                                : 'border-[var(--border-subtle)] hover:bg-[var(--bg-surface)]'
                                        }`}
                                    >
                                        <div className="min-w-0">
                                            <p className="font-semibold truncate">
                                                {tr.validator_errors?.length ? '⚠ ' : ''}
                                                {tr.name}
                                            </p>
                                            <p className="text-[10px] text-[var(--text-muted)]">
                                                {fromName} → {toName}
                                            </p>
                                        </div>
                                        {canManage && (
                                            <button
                                                type="button"
                                                onClick={(e) => {
                                                    e.stopPropagation();
                                                    setTransitions((prev) => prev.filter((_, i) => i !== idx));
                                                    setSelectedTransIdx(null);
                                                }}
                                                className="text-[var(--danger-fg)] cursor-pointer"
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </button>
                                        )}
                                    </div>
                                );
                            })}
                        </div>

                        {selectedTransition && (
                            <div className="space-y-4 border-t border-[var(--border-default)] pt-3 text-xs">
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('agile.workflows.transitionName')}</Label>
                                    <Input
                                        disabled={!canManage}
                                        value={selectedTransition.name}
                                        onChange={(e) =>
                                            updateSelectedTransition((tr) => ({ ...tr, name: e.target.value }))
                                        }
                                        className="h-8 text-xs"
                                    />
                                </div>

                                {/* Conditions */}
                                <div className="space-y-1.5">
                                    <p className="font-semibold text-[var(--text-secondary)]">
                                        {t('agile.workflows.conditions')}
                                    </p>
                                    <label className="flex items-center gap-2">
                                        <Checkbox
                                            disabled={!canManage}
                                            checked={selectedTransition.conditions.some(
                                                (c) => c.type === 'only_assignee',
                                            )}
                                            onCheckedChange={() => toggleCondition('only_assignee')}
                                        />
                                        <span>{t('agile.workflows.condOnlyAssignee')}</span>
                                    </label>
                                    <label className="flex items-center gap-2">
                                        <Checkbox
                                            disabled={!canManage}
                                            checked={selectedTransition.conditions.some(
                                                (c) => c.type === 'only_reporter',
                                            )}
                                            onCheckedChange={() => toggleCondition('only_reporter')}
                                        />
                                        <span>{t('agile.workflows.condOnlyReporter')}</span>
                                    </label>
                                    {roles.length > 0 && (
                                        <div className="flex items-center gap-2">
                                            <Checkbox
                                                disabled={!canManage}
                                                checked={selectedTransition.conditions.some(
                                                    (c) => c.type === 'project_role',
                                                )}
                                                onCheckedChange={() =>
                                                    toggleCondition('project_role', { project_role_id: roles[0].id })
                                                }
                                            />
                                            <span>{t('agile.workflows.condProjectRole')}</span>
                                        </div>
                                    )}
                                    {groups.length > 0 && (
                                        <div className="flex items-center gap-2">
                                            <Checkbox
                                                disabled={!canManage}
                                                checked={selectedTransition.conditions.some(
                                                    (c) => c.type === 'user_in_group',
                                                )}
                                                onCheckedChange={() =>
                                                    toggleCondition('user_in_group', { group_id: groups[0].id })
                                                }
                                            />
                                            <span>{t('agile.workflows.condUserGroup')}</span>
                                        </div>
                                    )}
                                </div>

                                {/* Validators & Screen Fields */}
                                <div className="space-y-1.5">
                                    <p className="font-semibold text-[var(--text-secondary)]">
                                        {t('agile.workflows.transitionScreenFields')} &{' '}
                                        {t('agile.workflows.validators')}
                                    </p>
                                    {fieldScreens.length > 0 && (
                                        <div className="space-y-1 pb-1">
                                            <Label className="text-[11px] text-[var(--text-muted)]">
                                                {t('nav.fieldScreens')}
                                            </Label>
                                            <Select
                                                disabled={!canManage}
                                                value={
                                                    selectedTransition.field_screen_id
                                                        ? String(selectedTransition.field_screen_id)
                                                        : 'none'
                                                }
                                                onValueChange={(val) =>
                                                    updateSelectedTransition((tr) => ({
                                                        ...tr,
                                                        field_screen_id: val === 'none' ? null : Number(val),
                                                    }))
                                                }
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="none">{t('common.none')}</SelectItem>
                                                    {fieldScreens.map((fs) => (
                                                        <SelectItem key={fs.id} value={String(fs.id)}>
                                                            {fs.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    )}
                                    {selectedTransition.validator_errors?.map(({ index, message }) => (
                                        <div
                                            key={index ?? 'all'}
                                            className="space-y-2 rounded border border-amber-500 p-2"
                                        >
                                            <p>{message}</p>
                                            {canManage && (
                                                <>
                                                    <pre className="max-h-44 overflow-auto whitespace-pre-wrap break-all">
                                                        {JSON.stringify(
                                                            index === null ||
                                                                !Array.isArray(selectedTransition.validators)
                                                                ? selectedTransition.validators
                                                                : selectedTransition.validators[index],
                                                            null,
                                                            2,
                                                        )}
                                                    </pre>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        onClick={() =>
                                                            updateSelectedTransition((tr) =>
                                                                removeInvalidRule(tr, index),
                                                            )
                                                        }
                                                    >
                                                        {t('ui.removeInvalidValidator')}
                                                    </Button>
                                                </>
                                            )}
                                        </div>
                                    ))}
                                    {!selectedTransition.validator_errors?.length && (
                                        <>
                                            <label className="flex items-center gap-2">
                                                <Checkbox
                                                    disabled={!canManage}
                                                    checked={selectedRules.some(
                                                        (v) =>
                                                            v.type === 'required_comment' ||
                                                            v.type === 'require_comment',
                                                    )}
                                                    onCheckedChange={toggleRequiredComment}
                                                />
                                                <span>{t('agile.workflows.valRequiredComment')}</span>
                                            </label>
                                            <div className="grid grid-cols-2 gap-1.5 pt-1">
                                                {SCREEN_FIELDS.map((field) => {
                                                    const onScreen = selectedTransition.transition_fields.some(
                                                        (f) => f.field === field,
                                                    );
                                                    const isReq = requiresField(selectedRules, field);
                                                    return (
                                                        <div
                                                            key={field}
                                                            className="flex items-center justify-between rounded border border-[var(--border-subtle)] px-2 py-1"
                                                        >
                                                            <label className="flex items-center gap-1.5 cursor-pointer">
                                                                <Checkbox
                                                                    disabled={!canManage}
                                                                    checked={onScreen}
                                                                    onCheckedChange={() =>
                                                                        toggleTransitionField(field, isReq)
                                                                    }
                                                                />
                                                                <span className="truncate">{field}</span>
                                                            </label>
                                                            <button
                                                                type="button"
                                                                disabled={!canManage}
                                                                onClick={() => toggleValidatorRequiredField(field)}
                                                                className={`text-[9px] px-1 rounded cursor-pointer ${
                                                                    isReq
                                                                        ? 'bg-[var(--danger-fg)]/15 text-[var(--danger-fg)] font-semibold'
                                                                        : 'text-[var(--text-muted)]'
                                                                }`}
                                                                title={t('ui.toggleRequiredValidator')}
                                                            >
                                                                {isReq ? t('ui.reqShort') : t('ui.optShort')}
                                                            </button>
                                                        </div>
                                                    );
                                                })}
                                            </div>
                                        </>
                                    )}
                                </div>

                                {/* Post-functions */}
                                <div className="space-y-1.5">
                                    <p className="font-semibold text-[var(--text-secondary)]">
                                        {t('agile.workflows.postFunctions')}
                                    </p>
                                    {[
                                        {
                                            type: 'set_resolution',
                                            label: t('agile.workflows.pfSetResolution'),
                                            extra: { resolution_id: resolutions[0]?.id },
                                        },
                                        { type: 'clear_resolution', label: t('agile.workflows.pfClearResolution') },
                                        {
                                            type: 'assign_to_current_user',
                                            label: t('agile.workflows.pfAssignCurrentUser'),
                                        },
                                        { type: 'assign_to_lead', label: t('agile.workflows.pfAssignLead') },
                                        { type: 'set_resolved_at', label: t('agile.workflows.pfSetResolvedAt') },
                                    ].map((pf) => (
                                        <label key={pf.type} className="flex items-center gap-2">
                                            <Checkbox
                                                disabled={!canManage}
                                                checked={selectedTransition.post_functions.some(
                                                    (p) => p.type === pf.type,
                                                )}
                                                onCheckedChange={() => togglePostFunction(pf.type, pf.extra)}
                                            />
                                            <span>{pf.label}</span>
                                        </label>
                                    ))}
                                </div>
                            </div>
                        )}
                    </CardContent>
                </Card>
            </div>

            <Dialog open={createWfOpen} onOpenChange={setCreateWfOpen}>
                <DialogContent className="max-w-sm">
                    <DialogHeader>
                        <DialogTitle>{t('agile.workflows.createWorkflow')}</DialogTitle>
                        {dialogError && <p role="alert">{dialogError}</p>}
                    </DialogHeader>
                    <form onSubmit={createWorkflow} className="space-y-3">
                        <Input
                            value={newWfName}
                            onChange={(e) => setNewWfName(e.target.value)}
                            placeholder={t('ui.workflowNameExample')}
                            required
                        />
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateWfOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.create')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={createStatusOpen} onOpenChange={setCreateStatusOpen}>
                <DialogContent className="max-w-sm">
                    <DialogHeader>
                        <DialogTitle>{t('agile.workflows.createStatus')}</DialogTitle>
                        {dialogError && <p role="alert">{dialogError}</p>}
                    </DialogHeader>
                    <form onSubmit={createStatus} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('agile.workflows.statusName')}</Label>
                            <Input
                                value={newStatusName}
                                onChange={(e) => setNewStatusName(e.target.value)}
                                placeholder={t('ui.statusInProgress')}
                                required
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.workflows.statusCategory')}</Label>
                            <Select value={newStatusCat} onValueChange={(v: StatusCategory) => setNewStatusCat(v)}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="to_do">{t('ui.statusToDo')}</SelectItem>
                                    <SelectItem value="in_progress">{t('ui.statusInProgress')}</SelectItem>
                                    <SelectItem value="done">{t('ui.statusDone')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateStatusOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.create')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={addTransOpen} onOpenChange={setAddTransOpen}>
                <DialogContent className="max-w-sm">
                    <DialogHeader>
                        <DialogTitle>{t('agile.workflows.addTransition')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={handleAddTransition} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('agile.workflows.transitionName')}</Label>
                            <Input
                                value={newTransName}
                                onChange={(e) => setNewTransName(e.target.value)}
                                placeholder={t('ui.sendToReviewPlaceholder')}
                                required
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.workflows.fromStatus')}</Label>
                            <Select value={newTransFrom} onValueChange={setNewTransFrom}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="any">{t('agile.workflows.fromAnyStatus')}</SelectItem>
                                    {nodes.map((n) => (
                                        <SelectItem key={n.status_id} value={String(n.status_id)}>
                                            {n.status.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('agile.workflows.toStatus')}</Label>
                            <Select value={newTransTo} onValueChange={setNewTransTo}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {nodes.map((n) => (
                                        <SelectItem key={n.status_id} value={String(n.status_id)}>
                                            {n.status.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setAddTransOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.add')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </div>
    );

    if (project) {
        return (
            <ProjectLayout project={project} wide>
                <Head title={`${project.key} · ${t('agile.workflows.title')}`} />
                {content}
            </ProjectLayout>
        );
    }

    return (
        <AppShell>
            <Head title={t('agile.workflows.title')} />
            {content}
        </AppShell>
    );
}
