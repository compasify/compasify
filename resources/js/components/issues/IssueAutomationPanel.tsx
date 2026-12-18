import { Link } from '@inertiajs/react';
import {
    AlertCircle,
    ArrowLeft,
    CheckCircle2,
    ChevronDown,
    ChevronRight,
    Clock,
    GitBranch,
    History,
    MoreHorizontal,
    Play,
    Plus,
    RefreshCw,
    Repeat,
    Settings2,
    Trash2,
    Zap,
} from 'lucide-react';
import { type FormEvent, type ReactNode, useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { IssueDetailDto } from '@/types/issue';

interface ManualButtonDto {
    id: number;
    name: string;
    button_label: string;
    placement: 'issue_card' | 'board' | 'both';
    project_id: number | null;
}

export interface IssueAutomationRunDto {
    id: number;
    automation_rule_id: number;
    rule_name: string;
    trigger_type: string;
    status: string;
    duration_ms: number | null;
    error_message: string | null;
    started_at: string;
    finished_at: string | null;
}

type RecurrenceMode = 'daily' | 'weekly' | 'monthly' | 'cron' | 'after_completion';

export interface RecurringTaskRuleDto {
    id: number;
    project_id: number;
    source_issue_id: number | null;
    summary: string;
    schedule_mode: RecurrenceMode;
    cron_expression: string | null;
    interval_days: number | null;
    reset_subtasks: boolean;
    reset_checklists: boolean;
    auto_assign_active_sprint: boolean;
    enabled: boolean;
    next_run_at: string | null;
    last_run_at: string | null;
}

export interface IssueAutomationPanelProps {
    issue: IssueDetailDto;
    canAdminister: boolean;
    canCreateIssues: boolean;
    isOverlay?: boolean;
    onClose?: () => void;
    onUpdated?: () => void;
    defaultExpanded?: boolean;
    dragHandle?: ReactNode;
}

function formatRunRelative(iso: string, locale: string): string {
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return iso;
    const diffSeconds = Math.round((date.getTime() - Date.now()) / 1000);
    const abs = Math.abs(diffSeconds);
    const rtf = new Intl.RelativeTimeFormat(locale === 'vi' ? 'vi' : 'en', { numeric: 'auto' });
    if (abs < 60) return rtf.format(diffSeconds, 'second');
    const mins = Math.round(diffSeconds / 60);
    if (Math.abs(mins) < 60) return rtf.format(mins, 'minute');
    const hrs = Math.round(diffSeconds / 3600);
    if (Math.abs(hrs) < 24) return rtf.format(hrs, 'hour');
    const days = Math.round(diffSeconds / 86400);
    if (Math.abs(days) < 7) return rtf.format(days, 'day');
    return rtf.format(Math.round(days / 7), 'week');
}

function runStatusVariant(status: string): 'success' | 'danger' | 'warning' | 'outline' {
    const lower = status.toLowerCase();
    if (lower.includes('success') || lower.includes('complete')) return 'success';
    if (lower.includes('fail') || lower.includes('error')) return 'danger';
    if (lower.includes('run') || lower.includes('pending')) return 'warning';
    return 'outline';
}

export function IssueAutomationPanel({
    issue,
    canAdminister,
    canCreateIssues,
    isOverlay = false,
    onClose,
    onUpdated,
    defaultExpanded = false,
    dragHandle,
}: IssueAutomationPanelProps) {
    const { t, locale } = useTranslation();

    const [expanded, setExpanded] = useState(defaultExpanded);
    const [view, setView] = useState<'main' | 'runs'>('main');

    const [buttons, setButtons] = useState<ManualButtonDto[]>([]);
    const [buttonsLoaded, setButtonsLoaded] = useState(false);
    const [runningId, setRunningId] = useState<number | null>(null);

    const [runs, setRuns] = useState<IssueAutomationRunDto[]>([]);
    const [runsLoading, setRunsLoading] = useState(false);
    const [runsLoaded, setRunsLoaded] = useState(false);

    const [recurringRules, setRecurringRules] = useState<RecurringTaskRuleDto[]>([]);
    const [recurringOpen, setRecurringOpen] = useState(false);
    const [recurringSaving, setRecurringSaving] = useState(false);
    const [recurSummary, setRecurSummary] = useState(issue.summary);
    const [recurMode, setRecurMode] = useState<RecurrenceMode>('weekly');
    const [recurCron, setRecurCron] = useState('0 9 * * 1');
    const [recurIntervalDays, setRecurIntervalDays] = useState('');
    const [recurResetSubtasks, setRecurResetSubtasks] = useState(true);
    const [recurResetChecklists, setRecurResetChecklists] = useState(true);
    const [recurAutoSprint, setRecurAutoSprint] = useState(false);

    const fetchButtons = useCallback(async () => {
        try {
            const params = new URLSearchParams({ placement: 'issue_card', issue_id: String(issue.id) });
            const res = await fetch(`/projects/${issue.project_id}/automation/buttons?${params.toString()}`, {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) return;
            const data = (await res.json()) as { buttons?: ManualButtonDto[] };
            if (Array.isArray(data?.buttons)) {
                setButtons(data.buttons);
            }
        } catch {
            // Non-blocking sidebar fetch
        } finally {
            setButtonsLoaded(true);
        }
    }, [issue.id, issue.project_id]);

    const fetchRuns = useCallback(async () => {
        setRunsLoading(true);
        try {
            const res = await fetch(`/issues/${issue.id}/automation-runs`, {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) return;
            const data = (await res.json()) as { runs?: IssueAutomationRunDto[] };
            if (Array.isArray(data?.runs)) {
                setRuns(data.runs);
            }
        } catch {
            // Non-blocking sidebar fetch
        } finally {
            setRunsLoading(false);
            setRunsLoaded(true);
        }
    }, [issue.id]);

    const fetchRecurring = useCallback(async () => {
        try {
            const res = await fetch(
                `/projects/${issue.project_id}/recurring-tasks?source_issue_id=${encodeURIComponent(String(issue.id))}`,
                { headers: { Accept: 'application/json' } },
            );
            if (!res.ok) return;
            const data = (await res.json()) as { rules?: RecurringTaskRuleDto[] };
            if (Array.isArray(data?.rules)) {
                setRecurringRules(data.rules);
            }
        } catch {
            // Non-blocking sidebar fetch
        }
    }, [issue.id, issue.project_id]);

    useEffect(() => {
        setView('main');
        setButtonsLoaded(false);
        setRunsLoaded(false);
        setRecurSummary(issue.summary);
        void fetchButtons();
        void fetchRecurring();
    }, [issue.id, issue.summary, fetchButtons, fetchRecurring]);

    useEffect(() => {
        if (expanded && view === 'runs' && !runsLoaded) {
            void fetchRuns();
        }
    }, [expanded, view, runsLoaded, fetchRuns]);

    const triggerManualButton = async (btn: ManualButtonDto) => {
        setRunningId(btn.id);
        try {
            const res = await fetch(`/automation-rules/${btn.id}/trigger`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ issue_id: issue.id, payload: {} }),
            });
            if (!res.ok) {
                toast.error(t('automationV2.triggerFailed'));
                return;
            }
            toast.success(t('automationV2.triggerSuccess', { name: btn.button_label }));
            void fetchRuns();
            onUpdated?.();
        } finally {
            setRunningId(null);
        }
    };

    const submitRecurringRule = async (e: FormEvent) => {
        e.preventDefault();
        const trimmed = recurSummary.trim();
        if (!trimmed || recurringSaving) return;
        setRecurringSaving(true);
        try {
            const intervalNum = recurIntervalDays.trim() ? Number(recurIntervalDays.trim()) : null;
            const res = await fetch(`/projects/${issue.project_id}/recurring-tasks`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    source_issue_id: issue.id,
                    issue_type_id: issue.issue_type_id,
                    summary: trimmed,
                    description_json: issue.description_json ?? null,
                    priority_id: issue.priority_id,
                    assignee_id: issue.assignee_id,
                    schedule_mode: recurMode,
                    cron_expression: recurMode === 'cron' ? recurCron.trim() || null : null,
                    interval_days:
                        intervalNum && Number.isFinite(intervalNum) && intervalNum > 0 ? Math.round(intervalNum) : null,
                    reset_subtasks: recurResetSubtasks,
                    reset_checklists: recurResetChecklists,
                    auto_assign_active_sprint: recurAutoSprint,
                    enabled: true,
                }),
            });
            if (!res.ok) {
                const body = (await res.json().catch(() => null)) as { message?: string } | null;
                toast.error(body?.message || t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('issues.automationPanel.recurSaved'));
            await fetchRecurring();
        } finally {
            setRecurringSaving(false);
        }
    };

    const toggleRecurringRule = async (rule: RecurringTaskRuleDto, enabled: boolean) => {
        const res = await fetch(`/projects/${issue.project_id}/recurring-tasks/${rule.id}`, {
            method: 'PATCH',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ enabled }),
        });
        if (!res.ok) {
            toast.error(t('errors.serverErrorTitle'));
            return;
        }
        setRecurringRules((prev) => prev.map((r) => (r.id === rule.id ? { ...r, enabled } : r)));
    };

    const deleteRecurringRule = async (ruleId: number) => {
        const res = await fetch(`/projects/${issue.project_id}/recurring-tasks/${ruleId}`, {
            method: 'DELETE',
            headers: buildJsonHeaders(),
        });
        if (!res.ok) {
            toast.error(t('errors.serverErrorTitle'));
            return;
        }
        setRecurringRules((prev) => prev.filter((r) => r.id !== ruleId));
        toast.success(t('issues.automationPanel.recurDeleted'));
    };

    const activeRecurringRule = recurringRules.find((r) => r.enabled) ?? null;
    const manageHref = `/projects/${issue.project_id}/settings?section=automation`;
    const templatesHref = `/projects/${issue.project_id}/settings?section=automation&tab=templates`;
    const auditLogHref = `/projects/${issue.project_id}/automation/audit-log`;
    const createManualHref = `/projects/${issue.project_id}/automation/builder?trigger=manual_button`;
    const createRuleHref = `/projects/${issue.project_id}/automation/builder`;

    const modeLabel = (mode: RecurrenceMode) => {
        switch (mode) {
            case 'daily':
                return t('issues.automationPanel.recurDaily');
            case 'weekly':
                return t('issues.automationPanel.recurWeekly');
            case 'monthly':
                return t('issues.automationPanel.recurMonthly');
            case 'cron':
                return t('issues.automationPanel.recurCron');
            case 'after_completion':
                return t('issues.automationPanel.recurAfterCompletion');
        }
    };

    return (
        <div data-testid="issue-automation-panel">
            {/* Collapsible Header */}
            <div className="flex items-center justify-between gap-2">
                <button
                    type="button"
                    data-testid="automation-panel-toggle-btn"
                    aria-expanded={expanded}
                    onClick={() => setExpanded((prev) => !prev)}
                    className="flex min-w-0 flex-1 cursor-pointer items-center gap-1.5 text-left text-xs font-semibold text-[var(--text-secondary)] transition-colors hover:text-[var(--text-primary)]"
                >
                    <Zap className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                    <span className="truncate">{t('issues.automationPanel.title')}</span>
                    {buttons.length > 0 && (
                        <Badge variant="outline" className="h-4 px-1 text-[10px]">
                            {buttons.length}
                        </Badge>
                    )}
                    {expanded ? (
                        <ChevronDown className="size-3.5 shrink-0 text-[var(--text-muted)] print:hidden" />
                    ) : (
                        <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)] print:hidden" />
                    )}
                </button>
                {dragHandle}
            </div>

            {expanded && view === 'main' && (
                <div className="mt-3 space-y-3 text-xs" data-testid="automation-panel-main-view">
                    {/* Sub-section 1: From Automation */}
                    <div className="space-y-2.5">
                        <div className="flex items-center justify-between gap-2">
                            <span className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                {t('issues.automationPanel.fromAutomation')}
                            </span>
                            {canAdminister && (
                                <DropdownMenu>
                                    <DropdownMenuTrigger asChild>
                                        <button
                                            type="button"
                                            data-testid="issue-automation-more-btn"
                                            aria-label={t('issues.detailsSidebar.moreActions')}
                                            className="inline-flex size-6 cursor-pointer items-center justify-center rounded border border-transparent text-[var(--text-muted)] transition-colors hover:border-[var(--border-default)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                        >
                                            <MoreHorizontal className="size-3.5" />
                                        </button>
                                    </DropdownMenuTrigger>
                                    <DropdownMenuContent align="end" className="w-48 text-xs">
                                        <DropdownMenuItem asChild>
                                            <Link href={manageHref} onClick={isOverlay ? onClose : undefined}>
                                                <Settings2 className="size-3.5 text-[var(--text-muted)]" />
                                                <span>{t('issues.automationPanel.manageAutomations')}</span>
                                            </Link>
                                        </DropdownMenuItem>
                                        <DropdownMenuItem asChild>
                                            <Link href={auditLogHref} onClick={isOverlay ? onClose : undefined}>
                                                <History className="size-3.5 text-[var(--text-muted)]" />
                                                <span>{t('platform.automation.auditLog')}</span>
                                            </Link>
                                        </DropdownMenuItem>
                                    </DropdownMenuContent>
                                </DropdownMenu>
                            )}
                        </div>

                        {buttons.length > 0 ? (
                            <div className="space-y-1.5" data-testid="issue-automation-manual-list">
                                {buttons.map((btn) => (
                                    <Button
                                        key={btn.id}
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        disabled={runningId === btn.id}
                                        onClick={() => void triggerManualButton(btn)}
                                        data-testid={`manual-trigger-btn-${btn.id}`}
                                        className="h-8 w-full justify-start gap-2 text-xs font-medium"
                                    >
                                        {runningId === btn.id ? (
                                            <Play className="size-3.5 shrink-0 animate-pulse text-[var(--accent-fg)]" />
                                        ) : (
                                            <Zap className="size-3.5 shrink-0 text-amber-500" />
                                        )}
                                        <span className="truncate">
                                            {runningId === btn.id ? t('automationV2.triggerRunning') : btn.button_label}
                                        </span>
                                    </Button>
                                ))}
                            </div>
                        ) : (
                            <div
                                className="flex flex-col items-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-3 py-4 text-center"
                                data-testid="issue-automation-empty-state"
                            >
                                {/* 3-step Jira-inspired vertical flow graphic */}
                                <div className="mb-3 flex flex-col items-center" aria-hidden="true">
                                    <span className="flex size-6 items-center justify-center rounded bg-[#388BFF] text-white shadow-xs">
                                        <Zap className="size-3.5" />
                                    </span>
                                    <span className="h-2 w-0.5 bg-[var(--border-default)]" />
                                    <span className="flex size-6 items-center justify-center rounded bg-[var(--bg-subtle)] text-[var(--text-secondary)] ring-1 ring-[var(--border-default)]">
                                        <GitBranch className="size-3.5" />
                                    </span>
                                    <span className="h-2 w-0.5 bg-[var(--border-default)]" />
                                    <span className="flex size-6 items-center justify-center rounded bg-[#6A9A23] text-white shadow-xs">
                                        <CheckCircle2 className="size-3.5" />
                                    </span>
                                </div>

                                <p className="max-w-[240px] text-[11px] leading-relaxed text-[var(--text-muted)]">
                                    {buttonsLoaded
                                        ? t('issues.automationPanel.emptyGuide')
                                        : t('issues.automationPanel.emptyGuide')}
                                </p>

                                {canAdminister && (
                                    <div className="mt-3 flex flex-col items-center gap-2">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            asChild
                                            className="h-7 px-2.5 text-[11px]"
                                        >
                                            <Link
                                                href={createManualHref}
                                                onClick={isOverlay ? onClose : undefined}
                                                data-testid="empty-state-create-automation-btn"
                                            >
                                                {t('issues.automationPanel.addManualTrigger')}
                                            </Link>
                                        </Button>
                                        <Link
                                            href={templatesHref}
                                            onClick={isOverlay ? onClose : undefined}
                                            data-testid="empty-state-see-templates-link"
                                            className="text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                                        >
                                            {t('issues.automationPanel.seeTemplates')}
                                        </Link>
                                    </div>
                                )}
                            </div>
                        )}
                    </div>

                    {/* Sub-section 2: Recent rule runs switcher */}
                    <div className="border-y border-[var(--border-subtle)] py-1">
                        <button
                            type="button"
                            data-testid="automation-recent-runs-btn"
                            onClick={() => {
                                setView('runs');
                                void fetchRuns();
                            }}
                            className="flex w-full cursor-pointer items-center justify-between rounded px-1.5 py-1.5 text-left text-xs font-medium text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-hover)]"
                        >
                            <span className="inline-flex items-center gap-1.5">
                                <span>{t('issues.automationPanel.recentRuleRuns')}</span>
                                {runsLoaded && runs.length > 0 && (
                                    <Badge variant="outline" className="h-4 px-1 text-[10px]">
                                        {runs.length}
                                    </Badge>
                                )}
                            </span>
                            <ChevronRight className="size-3.5 text-[var(--text-muted)]" />
                        </button>
                    </div>

                    {/* Sub-section 3: Bottom quick actions */}
                    <div className="space-y-1">
                        <button
                            type="button"
                            data-testid="issue-set-to-recur-btn"
                            onClick={() => setRecurringOpen(true)}
                            className="flex w-full cursor-pointer items-center justify-between gap-2 rounded px-1.5 py-1.5 text-left text-xs font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        >
                            <span className="inline-flex items-center gap-2">
                                <Repeat className="size-3.5 text-[var(--text-muted)]" />
                                <span>{t('issues.automationPanel.setToRecur')}</span>
                            </span>
                            {activeRecurringRule && (
                                <Badge variant="primary" className="h-4 px-1.5 text-[10px]">
                                    {modeLabel(activeRecurringRule.schedule_mode)}
                                </Badge>
                            )}
                        </button>

                        {canAdminister && (
                            <Link
                                href={createRuleHref}
                                onClick={isOverlay ? onClose : undefined}
                                data-testid="issue-create-automation-link"
                                className="flex w-full items-center gap-2 rounded px-1.5 py-1.5 text-xs font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            >
                                <Plus className="size-3.5 text-[var(--text-muted)]" />
                                <span>{t('issues.automationPanel.createAutomation')}</span>
                            </Link>
                        )}
                    </div>
                </div>
            )}

            {/* Inline Drill-Down: Recent rule runs */}
            {expanded && view === 'runs' && (
                <div
                    className="mt-3 space-y-2.5 text-xs"
                    data-testid="automation-panel-runs-view"
                    data-inline-editing="true"
                    onKeyDown={(e) => {
                        if (e.key === 'Escape') {
                            e.preventDefault();
                            e.stopPropagation();
                            setView('main');
                        }
                    }}
                >
                    <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
                        <div className="flex items-center gap-1.5">
                            <button
                                type="button"
                                data-testid="automation-runs-back-btn"
                                aria-label={t('common.back')}
                                onClick={() => setView('main')}
                                className="inline-flex size-6 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            >
                                <ArrowLeft className="size-3.5" />
                            </button>
                            <span className="font-semibold text-[var(--text-primary)]">
                                {t('issues.automationPanel.recentRuleRuns')}
                            </span>
                        </div>
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <button
                                    type="button"
                                    data-testid="automation-runs-refresh-btn"
                                    aria-label={t('issues.automationPanel.refreshRuns')}
                                    disabled={runsLoading}
                                    onClick={() => void fetchRuns()}
                                    className="inline-flex size-6 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-50"
                                >
                                    <RefreshCw className={`size-3.5 ${runsLoading ? 'animate-spin' : ''}`} />
                                </button>
                            </TooltipTrigger>
                            <TooltipContent>{t('issues.automationPanel.refreshRuns')}</TooltipContent>
                        </Tooltip>
                    </div>

                    {runsLoading && !runsLoaded ? (
                        <p className="py-4 text-center text-[11px] text-[var(--text-muted)]">{t('common.loading')}</p>
                    ) : runs.length === 0 ? (
                        <div className="space-y-2 py-4 text-center" data-testid="automation-runs-empty">
                            <p className="text-[11px] text-[var(--text-muted)]">
                                {t('issues.automationPanel.noRecentRuns')}
                            </p>
                            {canAdminister && (
                                <Link
                                    href={createRuleHref}
                                    onClick={isOverlay ? onClose : undefined}
                                    className="inline-block text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                                >
                                    {t('issues.automationPanel.createNewRule')}
                                </Link>
                            )}
                        </div>
                    ) : (
                        <ul className="space-y-1.5" data-testid="automation-runs-list">
                            {runs.map((run) => (
                                <li
                                    key={run.id}
                                    className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-2.5 py-2"
                                >
                                    <div className="flex items-start justify-between gap-2">
                                        {canAdminister ? (
                                            <Link
                                                href={`/projects/${issue.project_id}/automation/${run.automation_rule_id}/runs`}
                                                onClick={isOverlay ? onClose : undefined}
                                                className="truncate font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
                                            >
                                                {run.rule_name}
                                            </Link>
                                        ) : (
                                            <span className="truncate font-medium text-[var(--text-primary)]">
                                                {run.rule_name}
                                            </span>
                                        )}
                                        <Badge variant={runStatusVariant(run.status)} className="shrink-0 text-[10px]">
                                            {run.status}
                                        </Badge>
                                    </div>
                                    <div className="mt-1 flex items-center justify-between gap-2 text-[10px] text-[var(--text-muted)]">
                                        <Tooltip>
                                            <TooltipTrigger asChild>
                                                <span className="inline-flex cursor-default items-center gap-1">
                                                    <Clock className="size-2.5" />
                                                    <span>{formatRunRelative(run.started_at, locale)}</span>
                                                </span>
                                            </TooltipTrigger>
                                            <TooltipContent>
                                                {new Date(run.started_at).toLocaleString(
                                                    locale === 'vi' ? 'vi-VN' : 'en-US',
                                                )}
                                            </TooltipContent>
                                        </Tooltip>
                                        {run.duration_ms != null && <span>{run.duration_ms} ms</span>}
                                    </div>
                                    {run.error_message && (
                                        <p className="mt-1 flex items-start gap-1 text-[10px] text-[var(--danger-fg)]">
                                            <AlertCircle className="mt-0.5 size-3 shrink-0" />
                                            <span className="line-clamp-2">{run.error_message}</span>
                                        </p>
                                    )}
                                </li>
                            ))}
                        </ul>
                    )}
                </div>
            )}

            {/* Set to Recur Dialog (Native Recurring Tasks) */}
            <Dialog open={recurringOpen} onOpenChange={setRecurringOpen}>
                <DialogContent className="max-w-md" data-testid="issue-recurring-dialog">
                    <DialogHeader>
                        <DialogTitle className="flex items-center gap-2 text-base">
                            <Repeat className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('issues.automationPanel.recurDialogTitle')}</span>
                        </DialogTitle>
                        <DialogDescription>
                            {t('issues.automationPanel.recurDialogDesc', { key: issue.key })}
                        </DialogDescription>
                    </DialogHeader>

                    {recurringRules.length > 0 && (
                        <div className="space-y-2 border-b border-[var(--border-subtle)] pb-3">
                            <p className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                {t('issues.automationPanel.activeRecurRules')}
                            </p>
                            {recurringRules.map((rule) => (
                                <div
                                    key={rule.id}
                                    data-testid={`recurring-rule-row-${rule.id}`}
                                    className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs"
                                >
                                    <div className="min-w-0 flex-1">
                                        <div className="flex items-center gap-1.5">
                                            <span className="truncate font-medium text-[var(--text-primary)]">
                                                {rule.summary}
                                            </span>
                                            <Badge variant="outline" className="shrink-0 text-[10px]">
                                                {modeLabel(rule.schedule_mode)}
                                            </Badge>
                                        </div>
                                        {rule.next_run_at && (
                                            <p className="mt-0.5 text-[10px] text-[var(--text-muted)]">
                                                {t('issues.automationPanel.nextRun')}:{' '}
                                                {new Date(rule.next_run_at).toLocaleString(
                                                    locale === 'vi' ? 'vi-VN' : 'en-US',
                                                )}
                                            </p>
                                        )}
                                    </div>
                                    <div className="flex shrink-0 items-center gap-1.5">
                                        <Switch
                                            checked={rule.enabled}
                                            onCheckedChange={(val) => void toggleRecurringRule(rule, val)}
                                            aria-label={rule.summary}
                                        />
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            className="size-7 text-[var(--danger-fg)]"
                                            aria-label={t('common.delete')}
                                            onClick={() => void deleteRecurringRule(rule.id)}
                                        >
                                            <Trash2 className="size-3.5" />
                                        </Button>
                                    </div>
                                </div>
                            ))}
                        </div>
                    )}

                    {canCreateIssues ? (
                        <form onSubmit={(e) => void submitRecurringRule(e)} className="space-y-3 text-xs">
                            <div className="space-y-1">
                                <Label htmlFor="recur-summary" className="text-xs">
                                    {t('issues.cloneSummaryLabel')}
                                </Label>
                                <Input
                                    id="recur-summary"
                                    required
                                    maxLength={255}
                                    value={recurSummary}
                                    onChange={(e) => setRecurSummary(e.target.value)}
                                    className="h-8 text-xs"
                                />
                            </div>

                            <div className="grid gap-3 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('issues.automationPanel.recurFrequency')}</Label>
                                    <Select value={recurMode} onValueChange={(v) => setRecurMode(v as RecurrenceMode)}>
                                        <SelectTrigger className="h-8 text-xs" data-testid="recur-mode-select">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="daily">
                                                {t('issues.automationPanel.recurDaily')}
                                            </SelectItem>
                                            <SelectItem value="weekly">
                                                {t('issues.automationPanel.recurWeekly')}
                                            </SelectItem>
                                            <SelectItem value="monthly">
                                                {t('issues.automationPanel.recurMonthly')}
                                            </SelectItem>
                                            <SelectItem value="after_completion">
                                                {t('issues.automationPanel.recurAfterCompletion')}
                                            </SelectItem>
                                            <SelectItem value="cron">
                                                {t('issues.automationPanel.recurCron')}
                                            </SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>

                                {recurMode === 'cron' ? (
                                    <div className="space-y-1">
                                        <Label htmlFor="recur-cron" className="text-xs">
                                            {t('issues.automationPanel.recurCronExpr')}
                                        </Label>
                                        <Input
                                            id="recur-cron"
                                            value={recurCron}
                                            onChange={(e) => setRecurCron(e.target.value)}
                                            placeholder="0 9 * * 1"
                                            className="h-8 font-mono text-xs"
                                        />
                                    </div>
                                ) : (
                                    <div className="space-y-1">
                                        <Label htmlFor="recur-interval" className="text-xs">
                                            {t('issues.automationPanel.recurIntervalDays')}
                                        </Label>
                                        <Input
                                            id="recur-interval"
                                            type="number"
                                            min={1}
                                            value={recurIntervalDays}
                                            onChange={(e) => setRecurIntervalDays(e.target.value)}
                                            placeholder={t('issues.automationPanel.recurIntervalAuto')}
                                            className="h-8 text-xs"
                                        />
                                    </div>
                                )}
                            </div>

                            <div className="space-y-2 pt-1">
                                <label className="flex cursor-pointer items-center gap-2">
                                    <Checkbox
                                        checked={recurResetSubtasks}
                                        onCheckedChange={(v) => setRecurResetSubtasks(Boolean(v))}
                                    />
                                    <span>{t('issues.automationPanel.recurResetSubtasks')}</span>
                                </label>
                                <label className="flex cursor-pointer items-center gap-2">
                                    <Checkbox
                                        checked={recurResetChecklists}
                                        onCheckedChange={(v) => setRecurResetChecklists(Boolean(v))}
                                    />
                                    <span>{t('issues.automationPanel.recurResetChecklists')}</span>
                                </label>
                                <label className="flex cursor-pointer items-center gap-2">
                                    <Checkbox
                                        checked={recurAutoSprint}
                                        onCheckedChange={(v) => setRecurAutoSprint(Boolean(v))}
                                    />
                                    <span>{t('issues.automationPanel.recurAutoSprint')}</span>
                                </label>
                            </div>

                            <div className="flex justify-end gap-2 pt-2">
                                <Button type="button" size="sm" variant="ghost" onClick={() => setRecurringOpen(false)}>
                                    {t('common.cancel')}
                                </Button>
                                <Button type="submit" size="sm" disabled={recurringSaving} data-testid="recur-save-btn">
                                    {recurringSaving ? t('common.saving') : t('issues.automationPanel.recurCreateBtn')}
                                </Button>
                            </div>
                        </form>
                    ) : (
                        <p className="text-xs text-[var(--text-muted)]">
                            {t('issues.automationPanel.recurNoPermission')}
                        </p>
                    )}
                </DialogContent>
            </Dialog>
        </div>
    );
}
