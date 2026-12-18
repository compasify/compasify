import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, FileText, GitFork, Network, Plus, Save, Trash2, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { TransitionFieldConfig, WorkflowDto, WorkflowStatusDto, WorkflowTransitionDto } from '@/types/board';
import type { ResolutionDto, StatusCategory, StatusDto } from '@/types/issue';
import type { GroupDto, Project, ProjectRole } from '@/types/org';
import type { FieldScreenDto } from '@/types/search';
import { autoLayoutWorkflowNodes, WorkflowDiagramCanvas } from './WorkflowDiagramCanvas';
import { WorkflowTextView } from './WorkflowTextView';
import {
    editableRules,
    initialTransition,
    removeInvalidRule,
    requiresField,
    toggleRequiredField,
} from './workflowValidators';

const SCREEN_FIELDS = ['resolution_id', 'assignee_id', 'priority_id', 'story_points', 'due_date', 'team_id'];

function idToString(val: unknown, fallback: number): string {
    if (typeof val === 'number' || typeof val === 'string') return String(val);
    return String(fallback);
}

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
    const [selectedTransIdx, setSelectedTransIdx] = useState<number | null>(() => initialTransition(transitions));
    const [selectedStatusId, setSelectedStatusId] = useState<number | null>(null);
    const [viewMode, setViewMode] = useState<'diagram' | 'text'>('diagram');
    const [showTransitionLabels, setShowTransitionLabels] = useState(true);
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

    // Keep local draft on failed Inertia visits until save succeeds or workflow switches
    const loadedWorkflow = useRef(activeWf?.id);
    useEffect(() => {
        if (activeWf && loadedWorkflow.current !== activeWf.id) {
            loadedWorkflow.current = activeWf.id;
            setWfName(activeWf.name);
            setNodes(activeWf.statuses);
            setTransitions(activeWf.transitions);
            setSelectedTransIdx(initialTransition(activeWf.transitions));
            setSelectedStatusId(null);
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
                pos_x: 150 + prev.length * 220,
                pos_y: 140,
                is_initial: prev.length === 0,
                status: st,
            },
        ]);
        setSelectedStatusId(sid);
    };

    const setInitialNode = (statusId: number) => {
        setNodes((prev) => prev.map((n) => ({ ...n, is_initial: n.status_id === statusId })));
    };

    const removeNode = (statusId: number) => {
        setNodes((prev) => prev.filter((n) => n.status_id !== statusId));
        setTransitions((prev) => prev.filter((tr) => tr.from_status_id !== statusId && tr.to_status_id !== statusId));
        setSelectedTransIdx(null);
        if (selectedStatusId === statusId) setSelectedStatusId(null);
    };

    const openAddTransitionModal = (fromStatusId?: number, toStatusId?: number) => {
        setNewTransFrom(fromStatusId ? String(fromStatusId) : 'any');
        const fallbackTo =
            toStatusId ?? nodes.find((n) => n.status_id !== fromStatusId)?.status_id ?? nodes[0]?.status_id;
        setNewTransTo(fallbackTo ? String(fallbackTo) : '');
        const targetStatus = statuses.find((s) => s.id === fallbackTo);
        setNewTransName(targetStatus ? targetStatus.name : '');
        setAddTransOpen(true);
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
        setSelectedStatusId(null);
        setNewTransName('');
        setAddTransOpen(false);
    };

    const toggleAllowAllToStatus = (statusId: number, checked: boolean) => {
        if (!activeWf || !canManage) return;
        const existingIdx = transitions.findIndex((tr) => tr.from_status_id === null && tr.to_status_id === statusId);
        if (checked && existingIdx === -1) {
            const st = statuses.find((s) => s.id === statusId);
            const created: WorkflowTransitionDto = {
                id: Date.now(),
                workflow_id: activeWf.id,
                from_status_id: null,
                to_status_id: statusId,
                name: st?.name ?? 'Move',
                description: null,
                transition_fields: [],
                conditions: [],
                validators: [],
                post_functions: [],
            };
            setTransitions((prev) => [...prev, created]);
        } else if (!checked && existingIdx >= 0) {
            setTransitions((prev) => prev.filter((_, i) => i !== existingIdx));
            if (selectedTransIdx === existingIdx) setSelectedTransIdx(null);
        }
    };

    const selectedTransition = selectedTransIdx !== null ? (transitions[selectedTransIdx] ?? null) : null;
    const selectedRules = selectedTransition ? editableRules(selectedTransition) : [];
    const selectedStatusNode =
        selectedStatusId !== null ? (nodes.find((n) => n.status_id === selectedStatusId) ?? null) : null;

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

    const updateConditionPayload = (condType: string, patch: Record<string, unknown>) => {
        updateSelectedTransition((tr) => ({
            ...tr,
            conditions: tr.conditions.map((c) => (c.type === condType ? { ...c, ...patch } : c)),
        }));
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

    const updatePostFunctionPayload = (pfType: string, patch: Record<string, unknown>) => {
        updateSelectedTransition((tr) => ({
            ...tr,
            post_functions: tr.post_functions.map((pf) => (pf.type === pfType ? { ...pf, ...patch } : pf)),
        }));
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

    const roleCondition = selectedTransition?.conditions.find((c) => c.type === 'project_role');
    const groupCondition = selectedTransition?.conditions.find((c) => c.type === 'user_in_group');
    const setResolutionPf = selectedTransition?.post_functions.find((pf) => pf.type === 'set_resolution');

    const backToSettingsHref = project ? `/projects/${project.id}/settings?section=issues` : '/organizations/settings';

    const content = (
        <div className="flex min-h-[calc(100dvh-3.5rem)] flex-col bg-[var(--bg-canvas)]">
            {/* Jira-style Workflow Studio Top Bar */}
            <header className="sticky top-14 z-20 border-b border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-3 sm:px-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex min-w-0 items-center gap-3">
                        <Link
                            href={backToSettingsHref}
                            data-testid="workflow-editor-close-link"
                            className="inline-flex size-8 shrink-0 items-center justify-center rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            title={t('common.close')}
                        >
                            <ArrowLeft className="size-4" />
                        </Link>
                        {project && (
                            <ProjectAvatar
                                projectId={project.id}
                                projectKey={project.key}
                                name={project.name}
                                color={project.avatar_color}
                                avatarUrl={project.avatar_url}
                                avatarPath={project.avatar_path}
                                size="sm"
                            />
                        )}
                        <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-2">
                                <h1
                                    className="truncate text-base font-semibold tracking-tight text-[var(--text-primary)]"
                                    data-testid="workflow-editor-title"
                                >
                                    {t('agile.workflows.title')}
                                </h1>
                                <Badge variant="outline" className="text-[11px]">
                                    {t('agile.workflows.countsSummary', {
                                        statuses: nodes.length,
                                        transitions: transitions.length,
                                    })}
                                </Badge>
                            </div>
                            <p className="truncate text-xs text-[var(--text-muted)]">
                                {project
                                    ? `${project.name} (${project.key}) · ${t('ui.workflowEditorDescription')}`
                                    : t('ui.workflowEditorDescription')}
                            </p>
                        </div>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        <Link
                            href={
                                project
                                    ? `/organizations/workflow-schemes?project_id=${project.id}`
                                    : '/organizations/workflow-schemes'
                            }
                        >
                            <Button type="button" size="sm" variant="outline" className="h-8 gap-1.5 text-xs">
                                <GitFork className="size-3.5" />
                                <span>{t('agile.workflows.schemesTitle')}</span>
                            </Button>
                        </Link>
                        {canManage && (
                            <>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    className="h-8 text-xs"
                                    onClick={() => {
                                        setDialogError('');
                                        setCreateStatusOpen(true);
                                    }}
                                >
                                    <Plus className="mr-1 size-3.5" />
                                    {t('agile.workflows.createStatus')}
                                </Button>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    className="h-8 text-xs"
                                    onClick={() => {
                                        setDialogError('');
                                        setCreateWfOpen(true);
                                    }}
                                    data-testid="create-workflow-btn"
                                >
                                    <Plus className="mr-1 size-3.5" />
                                    {t('agile.workflows.createWorkflow')}
                                </Button>
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={
                                        saving || !activeWf || initialCount !== 1 || invalidTransitions.length > 0
                                    }
                                    onClick={saveWorkflow}
                                    data-testid="save-workflow-btn"
                                    className="h-8 gap-1.5 text-xs"
                                >
                                    <Save className="size-3.5" />
                                    <span>{saving ? t('common.saving') : t('agile.workflows.updateWorkflow')}</span>
                                </Button>
                            </>
                        )}
                        <Button type="button" size="sm" variant="ghost" className="h-8 text-xs" asChild>
                            <Link href={backToSettingsHref}>{t('common.close')}</Link>
                        </Button>
                    </div>
                </div>

                {/* Second toolbar row: Workflow switcher, Diagram/Text toggle, Show labels, Add status/transition */}
                <div className="mt-3 flex flex-wrap items-center gap-2.5 border-t border-[var(--border-subtle)] pt-3">
                    <Select
                        value={String(activeWf?.id ?? '')}
                        onValueChange={(v) => {
                            setSaveError('');
                            setActiveWfId(Number(v));
                        }}
                    >
                        <SelectTrigger className="h-8 w-52 text-xs" data-testid="workflow-select">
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
                        className="h-8 w-52 text-xs font-medium"
                    />

                    {/* Jira Diagram / Text view toggle */}
                    <div className="inline-flex rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] p-0.5">
                        <button
                            type="button"
                            onClick={() => setViewMode('diagram')}
                            data-testid="workflow-view-diagram-btn"
                            className={`inline-flex cursor-pointer items-center gap-1.5 rounded px-2.5 py-1 text-xs font-medium transition-colors ${
                                viewMode === 'diagram'
                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            <Network className="size-3.5" />
                            <span>{t('agile.workflows.viewDiagram')}</span>
                        </button>
                        <button
                            type="button"
                            onClick={() => setViewMode('text')}
                            data-testid="workflow-view-text-btn"
                            className={`inline-flex cursor-pointer items-center gap-1.5 rounded px-2.5 py-1 text-xs font-medium transition-colors ${
                                viewMode === 'text'
                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            <FileText className="size-3.5" />
                            <span>{t('agile.workflows.viewText')}</span>
                        </button>
                    </div>

                    {viewMode === 'diagram' && (
                        <label className="inline-flex cursor-pointer items-center gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-xs text-[var(--text-secondary)]">
                            <Switch
                                checked={showTransitionLabels}
                                onCheckedChange={setShowTransitionLabels}
                                data-testid="workflow-show-labels-toggle"
                            />
                            <span>{t('agile.workflows.showTransitionLabels')}</span>
                        </label>
                    )}

                    {canManage && (
                        <div className="ml-auto flex flex-wrap items-center gap-2">
                            <Select value="" onValueChange={addStatusNode}>
                                <SelectTrigger className="h-8 w-44 text-xs">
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
                                onClick={() => openAddTransitionModal()}
                                data-testid="add-transition-btn"
                                className="h-8 text-xs"
                            >
                                <Plus className="mr-1 size-3.5" />
                                {t('agile.workflows.addTransition')}
                            </Button>
                        </div>
                    )}
                </div>
            </header>

            <div className="flex-1 space-y-4 p-4 sm:p-6">
                {activeWf && initialCount !== 1 && (
                    <p
                        role="alert"
                        className="rounded-md border border-amber-500/40 bg-amber-500/10 px-3.5 py-2 text-xs text-amber-700 dark:text-amber-300"
                    >
                        {t('ui.workflowInitialRequired')}
                    </p>
                )}
                {saveError && (
                    <p
                        role="alert"
                        className="rounded-md border border-rose-500/40 bg-rose-500/10 px-3.5 py-2 text-xs text-rose-600 dark:text-rose-400"
                    >
                        {saveError}
                    </p>
                )}
                {invalidTransitions.length > 0 && (
                    <p
                        role="alert"
                        className="rounded-md border border-amber-500/40 bg-amber-500/10 px-3.5 py-2 text-xs text-amber-700 dark:text-amber-300"
                    >
                        {t('ui.workflowValidatorWarning')} {invalidTransitions.map((tr) => tr.name).join(', ')}
                    </p>
                )}

                <div className="grid gap-5 xl:grid-cols-3">
                    {/* Left 2 cols: Diagram Canvas OR Text View */}
                    <div className="xl:col-span-2">
                        {viewMode === 'diagram' ? (
                            <WorkflowDiagramCanvas
                                nodes={nodes}
                                transitions={transitions}
                                selectedTransIdx={selectedTransIdx}
                                selectedStatusId={selectedStatusId}
                                showLabels={showTransitionLabels}
                                canManage={canManage}
                                initialCount={initialCount}
                                onMoveNode={(statusId, x, y) =>
                                    setNodes((prev) =>
                                        prev.map((n) => (n.status_id === statusId ? { ...n, pos_x: x, pos_y: y } : n)),
                                    )
                                }
                                onSelectStatus={(sid) => setSelectedStatusId(sid)}
                                onSelectTransition={(idx) => {
                                    setSelectedTransIdx(idx);
                                    setSelectedStatusId(null);
                                }}
                                onRemoveNode={removeNode}
                                onSetInitial={setInitialNode}
                                onConnectNodes={(fromId, toId) => openAddTransitionModal(fromId, toId)}
                                onAutoLayout={() => setNodes((prev) => autoLayoutWorkflowNodes(prev))}
                            />
                        ) : (
                            <WorkflowTextView
                                nodes={nodes}
                                transitions={transitions}
                                statuses={statuses}
                                selectedTransIdx={selectedTransIdx}
                                canManage={canManage}
                                onSelectTransition={(idx) => {
                                    setSelectedTransIdx(idx);
                                    setSelectedStatusId(null);
                                }}
                                onAddTransitionFrom={(fromId) => openAddTransitionModal(fromId)}
                                onSetInitial={setInitialNode}
                                onRemoveNode={removeNode}
                            />
                        )}
                    </div>

                    {/* Right Inspector Panel: Status Inspector (when node selected) + Transitions & Rules Inspector */}
                    <div className="space-y-4">
                        {selectedStatusNode && (
                            <Card data-testid="workflow-status-inspector">
                                <CardHeader className="flex flex-row items-center justify-between border-b border-[var(--border-subtle)] px-4 py-2.5">
                                    <div className="flex items-center gap-2">
                                        <CardTitle className="text-sm">{selectedStatusNode.status.name}</CardTitle>
                                        <Badge variant="outline" className="text-[10px]">
                                            {selectedStatusNode.status.category.replace('_', ' ')}
                                        </Badge>
                                    </div>
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant="ghost"
                                        className="size-7"
                                        onClick={() => setSelectedStatusId(null)}
                                    >
                                        <X className="size-3.5" />
                                    </Button>
                                </CardHeader>
                                <CardContent className="space-y-3 p-4 text-xs">
                                    <label className="flex cursor-pointer items-start gap-2.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5">
                                        <Checkbox
                                            disabled={!canManage}
                                            checked={transitions.some(
                                                (tr) =>
                                                    tr.from_status_id === null &&
                                                    tr.to_status_id === selectedStatusNode.status_id,
                                            )}
                                            onCheckedChange={(checked) =>
                                                toggleAllowAllToStatus(selectedStatusNode.status_id, Boolean(checked))
                                            }
                                            data-testid="workflow-allow-all-checkbox"
                                        />
                                        <div className="space-y-0.5">
                                            <span className="font-medium text-[var(--text-primary)]">
                                                {t('agile.workflows.allowAllToStatus')}
                                            </span>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('agile.workflows.allowAllToStatusDesc')}
                                            </p>
                                        </div>
                                    </label>

                                    {canManage && (
                                        <div className="flex flex-wrap gap-2">
                                            {!selectedStatusNode.is_initial && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="h-7 text-xs"
                                                    onClick={() => setInitialNode(selectedStatusNode.status_id)}
                                                >
                                                    {t('agile.workflows.setInitial')}
                                                </Button>
                                            )}
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-7 text-xs"
                                                onClick={() => openAddTransitionModal(selectedStatusNode.status_id)}
                                            >
                                                <Plus className="mr-1 size-3" />
                                                {t('agile.workflows.addTransition')}
                                            </Button>
                                            {nodes.length > 1 && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-7 text-xs text-[var(--danger-fg)]"
                                                    onClick={() => removeNode(selectedStatusNode.status_id)}
                                                >
                                                    <Trash2 className="mr-1 size-3" />
                                                    {t('common.remove')}
                                                </Button>
                                            )}
                                        </div>
                                    )}
                                </CardContent>
                            </Card>
                        )}

                        <Card>
                            <CardHeader className="border-b border-[var(--border-subtle)] px-4 py-3">
                                <CardTitle className="text-sm">{t('ui.transitionsAndRules')}</CardTitle>
                            </CardHeader>
                            <CardContent className="space-y-4 p-3.5">
                                <div className="max-h-48 space-y-1 overflow-y-auto">
                                    {transitions.map((tr, idx) => {
                                        const fromName = tr.from_status_id
                                            ? (statuses.find((s) => s.id === tr.from_status_id)?.name ?? '?')
                                            : t('ui.anyStatus');
                                        const toName = statuses.find((s) => s.id === tr.to_status_id)?.name ?? '?';
                                        const selected = selectedTransIdx === idx;
                                        return (
                                            <div
                                                key={`${tr.id}-${idx}`}
                                                onClick={() => {
                                                    setSelectedTransIdx(idx);
                                                    setSelectedStatusId(null);
                                                }}
                                                data-testid={`workflow-transition-row-${idx}`}
                                                className={`flex cursor-pointer items-center justify-between gap-2 rounded-md border px-2.5 py-1.5 text-xs ${
                                                    selected
                                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                                        : 'border-[var(--border-subtle)] hover:bg-[var(--bg-surface)]'
                                                }`}
                                            >
                                                <div className="min-w-0">
                                                    <p className="truncate font-semibold">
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
                                                        className="cursor-pointer text-[var(--danger-fg)]"
                                                    >
                                                        <Trash2 className="size-3.5" />
                                                    </button>
                                                )}
                                            </div>
                                        );
                                    })}
                                </div>

                                {selectedTransition && (
                                    <div className="space-y-4 border-t border-[var(--border-subtle)] pt-3 text-xs">
                                        <div className="space-y-2.5">
                                            <div className="space-y-1">
                                                <Label className="text-xs">{t('agile.workflows.transitionName')}</Label>
                                                <Input
                                                    disabled={!canManage}
                                                    value={selectedTransition.name}
                                                    onChange={(e) =>
                                                        updateSelectedTransition((tr) => ({
                                                            ...tr,
                                                            name: e.target.value,
                                                        }))
                                                    }
                                                    className="h-8 text-xs"
                                                />
                                            </div>
                                            <div className="grid grid-cols-2 gap-2">
                                                <div className="space-y-1">
                                                    <Label className="text-[11px] text-[var(--text-muted)]">
                                                        {t('agile.workflows.fromStatus')}
                                                    </Label>
                                                    <Select
                                                        disabled={!canManage}
                                                        value={
                                                            selectedTransition.from_status_id
                                                                ? String(selectedTransition.from_status_id)
                                                                : 'any'
                                                        }
                                                        onValueChange={(v) =>
                                                            updateSelectedTransition((tr) => ({
                                                                ...tr,
                                                                from_status_id: v === 'any' ? null : Number(v),
                                                            }))
                                                        }
                                                    >
                                                        <SelectTrigger className="h-7 text-xs">
                                                            <SelectValue />
                                                        </SelectTrigger>
                                                        <SelectContent>
                                                            <SelectItem value="any">
                                                                {t('agile.workflows.fromAnyStatus')}
                                                            </SelectItem>
                                                            {nodes.map((n) => (
                                                                <SelectItem
                                                                    key={n.status_id}
                                                                    value={String(n.status_id)}
                                                                >
                                                                    {n.status.name}
                                                                </SelectItem>
                                                            ))}
                                                        </SelectContent>
                                                    </Select>
                                                </div>
                                                <div className="space-y-1">
                                                    <Label className="text-[11px] text-[var(--text-muted)]">
                                                        {t('agile.workflows.toStatus')}
                                                    </Label>
                                                    <Select
                                                        disabled={!canManage}
                                                        value={String(selectedTransition.to_status_id)}
                                                        onValueChange={(v) =>
                                                            updateSelectedTransition((tr) => ({
                                                                ...tr,
                                                                to_status_id: Number(v),
                                                            }))
                                                        }
                                                    >
                                                        <SelectTrigger className="h-7 text-xs">
                                                            <SelectValue />
                                                        </SelectTrigger>
                                                        <SelectContent>
                                                            {nodes.map((n) => (
                                                                <SelectItem
                                                                    key={n.status_id}
                                                                    value={String(n.status_id)}
                                                                >
                                                                    {n.status.name}
                                                                </SelectItem>
                                                            ))}
                                                        </SelectContent>
                                                    </Select>
                                                </div>
                                            </div>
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
                                                <div className="space-y-1.5">
                                                    <label className="flex items-center gap-2">
                                                        <Checkbox
                                                            disabled={!canManage}
                                                            checked={Boolean(roleCondition)}
                                                            onCheckedChange={() =>
                                                                toggleCondition('project_role', {
                                                                    project_role_id: roles[0].id,
                                                                })
                                                            }
                                                        />
                                                        <span>{t('agile.workflows.condProjectRole')}</span>
                                                    </label>
                                                    {roleCondition && (
                                                        <Select
                                                            disabled={!canManage}
                                                            value={idToString(
                                                                roleCondition.project_role_id,
                                                                roles[0].id,
                                                            )}
                                                            onValueChange={(v) =>
                                                                updateConditionPayload('project_role', {
                                                                    project_role_id: Number(v),
                                                                })
                                                            }
                                                        >
                                                            <SelectTrigger className="ml-6 h-7 w-[calc(100%-1.5rem)] text-xs">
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
                                                    )}
                                                </div>
                                            )}
                                            {groups.length > 0 && (
                                                <div className="space-y-1.5">
                                                    <label className="flex items-center gap-2">
                                                        <Checkbox
                                                            disabled={!canManage}
                                                            checked={Boolean(groupCondition)}
                                                            onCheckedChange={() =>
                                                                toggleCondition('user_in_group', {
                                                                    group_id: groups[0].id,
                                                                })
                                                            }
                                                        />
                                                        <span>{t('agile.workflows.condUserGroup')}</span>
                                                    </label>
                                                    {groupCondition && (
                                                        <Select
                                                            disabled={!canManage}
                                                            value={idToString(groupCondition.group_id, groups[0].id)}
                                                            onValueChange={(v) =>
                                                                updateConditionPayload('user_in_group', {
                                                                    group_id: Number(v),
                                                                })
                                                            }
                                                        >
                                                            <SelectTrigger className="ml-6 h-7 w-[calc(100%-1.5rem)] text-xs">
                                                                <SelectValue />
                                                            </SelectTrigger>
                                                            <SelectContent>
                                                                {groups.map((g) => (
                                                                    <SelectItem key={g.id} value={String(g.id)}>
                                                                        {g.name}
                                                                    </SelectItem>
                                                                ))}
                                                            </SelectContent>
                                                        </Select>
                                                    )}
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
                                                                    <label className="flex cursor-pointer items-center gap-1.5">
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
                                                                        onClick={() =>
                                                                            toggleValidatorRequiredField(field)
                                                                        }
                                                                        className={`cursor-pointer rounded px-1 text-[9px] ${
                                                                            isReq
                                                                                ? 'bg-[var(--danger-fg)]/15 font-semibold text-[var(--danger-fg)]'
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
                                                {
                                                    type: 'clear_resolution',
                                                    label: t('agile.workflows.pfClearResolution'),
                                                },
                                                {
                                                    type: 'assign_to_current_user',
                                                    label: t('agile.workflows.pfAssignCurrentUser'),
                                                },
                                                {
                                                    type: 'assign_to_lead',
                                                    label: t('agile.workflows.pfAssignLead'),
                                                },
                                                {
                                                    type: 'set_resolved_at',
                                                    label: t('agile.workflows.pfSetResolvedAt'),
                                                },
                                            ].map((pf) => (
                                                <div key={pf.type} className="space-y-1.5">
                                                    <label className="flex items-center gap-2">
                                                        <Checkbox
                                                            disabled={!canManage}
                                                            checked={selectedTransition.post_functions.some(
                                                                (p) => p.type === pf.type,
                                                            )}
                                                            onCheckedChange={() =>
                                                                togglePostFunction(pf.type, pf.extra)
                                                            }
                                                        />
                                                        <span>{pf.label}</span>
                                                    </label>
                                                    {pf.type === 'set_resolution' &&
                                                        setResolutionPf &&
                                                        resolutions.length > 0 && (
                                                            <Select
                                                                disabled={!canManage}
                                                                value={idToString(
                                                                    setResolutionPf.resolution_id,
                                                                    resolutions[0].id,
                                                                )}
                                                                onValueChange={(v) =>
                                                                    updatePostFunctionPayload('set_resolution', {
                                                                        resolution_id: Number(v),
                                                                    })
                                                                }
                                                            >
                                                                <SelectTrigger className="ml-6 h-7 w-[calc(100%-1.5rem)] text-xs">
                                                                    <SelectValue />
                                                                </SelectTrigger>
                                                                <SelectContent>
                                                                    {resolutions.map((res) => (
                                                                        <SelectItem key={res.id} value={String(res.id)}>
                                                                            {res.name}
                                                                        </SelectItem>
                                                                    ))}
                                                                </SelectContent>
                                                            </Select>
                                                        )}
                                                </div>
                                            ))}
                                        </div>
                                    </div>
                                )}
                            </CardContent>
                        </Card>
                    </div>
                </div>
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

    return (
        <AppShell fullBleed hideSidebar={Boolean(project)}>
            <Head title={project ? `${project.key} · ${t('agile.workflows.title')}` : t('agile.workflows.title')} />
            {content}
        </AppShell>
    );
}
