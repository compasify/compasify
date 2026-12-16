import { Head, Link, router, useForm } from '@inertiajs/react';
import {
    Activity,
    AlertOctagon,
    AlertTriangle,
    ArrowLeft,
    ArrowRight,
    CheckCircle2,
    Clock,
    History,
    Inbox,
    Info,
    MessageSquare,
    Pause,
    Play,
    RefreshCw,
    RotateCcw,
    Shield,
    Sliders,
    Sparkles,
    XCircle,
} from 'lucide-react';
import { useState } from 'react';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { cn } from '@/lib/utils';
import type { Project } from '@/types/org';

type Action = 'summary' | 'comment' | 'transition';
type Mode = 'preview' | 'approval' | 'automatic';
type Decision = 'approved' | 'rejected' | 'changes_requested';
type ConsoleTab = 'approvals' | 'runs' | 'policies' | 'dead_letters';

type Run = { id: number; issue_key: string; state: string; version: number };
type DeadLetter = { id: number; issue_key: string; attempts: number; reason: string; may_redrive: boolean };
type Approval = {
    id: number;
    issue_key: string;
    version: number;
    expires_at: number;
    action_kind: Action;
    current_summary: string | null;
    transition: { from_name: string; to_name: string } | null;
    stale_revision: boolean;
    payload: { summary?: string; body?: string; transition_id?: number };
};
type PreviewSuggestion = {
    delivery_id: number;
    issue_key: string;
    action_kind: Action;
    current_summary: string | null;
    payload: { summary?: string; body?: string; transition_id?: number };
    created_at: number;
};
type PolicyEntry = { agent_account_id: number; action_kind: Action; mode: number; version: number };
type RunEvent = {
    sequence: number;
    event_kind: string;
    reason_code: string | null;
    reference_id: number | null;
    created_at: number;
};

const ACTIONS: Action[] = ['summary', 'comment', 'transition'];
const MODES: Mode[] = ['preview', 'approval', 'automatic'];

function formatUnix(ts: number): string {
    if (!Number.isFinite(ts) || ts <= 0) return '—';
    const ms = ts > 1_000_000_000_000 ? ts : ts * 1000;
    const date = new Date(ms);
    if (Number.isNaN(date.getTime())) return '—';
    return date.toLocaleString();
}

function modeBadgeVariant(mode: Mode): 'default' | 'warning' | 'success' {
    if (mode === 'automatic') return 'success';
    if (mode === 'approval') return 'warning';
    return 'default';
}

function runStateBadgeVariant(state: string): 'primary' | 'warning' | 'default' | 'success' {
    if (state === 'running') return 'primary';
    if (state === 'waiting' || state === 'resume_queued') return 'warning';
    return 'default';
}

function ApprovalCard({ item, endpoint }: { item: Approval; endpoint: string }) {
    const { t } = useTranslation();
    const form = useForm({ version: item.version, decision: 'approved' as Decision, reason: '' });
    const writeable = !form.processing && form.data.reason.trim().length > 0;
    const isSummary = item.action_kind === 'summary';

    function decide(decision: Decision) {
        if (!writeable || (decision === 'approved' && item.stale_revision)) return;
        form.transform((data) => ({ ...data, reason: data.reason.trim(), decision }));
        form.post(endpoint, { preserveScroll: true });
    }

    return (
        <Card className={cn(item.stale_revision && 'border-[var(--warning-fg)]/40')}>
            <CardHeader className="border-b border-[var(--border-subtle)] pb-3.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2">
                        <Link
                            href={`/issues/${item.issue_key}`}
                            className="font-mono text-sm font-semibold text-[var(--accent-fg)] hover:underline"
                        >
                            {item.issue_key}
                        </Link>
                        <Badge variant="primary">{t(`agentConsole.action.${item.action_kind}`)}</Badge>
                        {item.stale_revision && <Badge variant="warning">{t('agentConsole.staleBadge')}</Badge>}
                    </div>
                    <span className="inline-flex items-center gap-1 text-xs text-[var(--text-muted)]">
                        <Clock className="size-3.5" />
                        <span>{t('agentConsole.expiresAt', { time: formatUnix(item.expires_at) })}</span>
                    </span>
                </div>
            </CardHeader>

            <CardContent className="space-y-4 pt-4">
                {item.stale_revision && (
                    <div
                        role="status"
                        className="flex items-start gap-2 rounded-md border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] px-3 py-2 text-xs text-[var(--warning-fg)]"
                    >
                        <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                        <span>{t('agentConsole.stale')}</span>
                    </div>
                )}

                {isSummary ? (
                    <div className="grid gap-3 sm:grid-cols-2">
                        <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3">
                            <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('agentConsole.currentSummary')}
                            </p>
                            <p className="mt-1 break-words text-sm text-[var(--text-secondary)]">
                                {item.current_summary ?? '—'}
                            </p>
                        </div>
                        <div className="rounded-md border border-[var(--success-fg)]/30 bg-[var(--success-bg)]/40 p-3">
                            <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--success-fg)]">
                                {t('agentConsole.proposedSummary')}
                            </p>
                            <p className="mt-1 break-words text-sm font-medium text-[var(--text-primary)]">
                                {item.payload.summary ?? '—'}
                            </p>
                        </div>
                    </div>
                ) : item.action_kind === 'comment' ? (
                    <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5">
                        <div className="mb-1.5 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                            <MessageSquare className="size-3.5" />
                            <span>{t('agentConsole.action.comment')}</span>
                        </div>
                        <p className="whitespace-pre-wrap break-words text-sm text-[var(--text-primary)]">
                            {item.payload.body}
                        </p>
                    </div>
                ) : (
                    <div className="flex flex-wrap items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5 text-sm">
                        <Badge variant="outline" className="font-mono text-xs">
                            {t('agentConsole.transitionId', { id: String(item.payload.transition_id ?? '') })}
                        </Badge>
                        {item.transition && (
                            <span className="inline-flex items-center gap-2 font-medium text-[var(--text-primary)]">
                                <Badge variant="default">{item.transition.from_name}</Badge>
                                <ArrowRight className="size-3.5 text-[var(--text-muted)]" />
                                <Badge variant="primary">{item.transition.to_name}</Badge>
                            </span>
                        )}
                    </div>
                )}

                <div className="space-y-1.5">
                    <Label htmlFor={`review-reason-${item.id}`} className="text-xs">
                        {t('agentConsole.reason')}
                    </Label>
                    <Input
                        id={`review-reason-${item.id}`}
                        value={form.data.reason}
                        maxLength={500}
                        placeholder={t('agentConsole.reasonPlaceholder')}
                        onChange={(event) => form.setData('reason', event.currentTarget.value)}
                    />
                    {form.errors.reason && (
                        <p role="alert" className="text-xs text-[var(--danger-fg)]">
                            {form.errors.reason}
                        </p>
                    )}
                </div>

                <div className="flex flex-wrap items-center justify-end gap-2 border-t border-[var(--border-subtle)] pt-3">
                    <Button
                        type="button"
                        size="sm"
                        variant="destructive"
                        disabled={!writeable}
                        onClick={() => decide('rejected')}
                        className="gap-1.5"
                    >
                        <XCircle className="size-3.5" />
                        <span>{t('agentConsole.reject')}</span>
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        disabled={!writeable}
                        onClick={() => decide('changes_requested')}
                    >
                        {t('agentConsole.requestChanges')}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        disabled={!writeable || item.stale_revision}
                        onClick={() => decide('approved')}
                        className="gap-1.5"
                    >
                        <CheckCircle2 className="size-3.5" />
                        <span>{t('agentConsole.approve')}</span>
                    </Button>
                </div>
            </CardContent>
        </Card>
    );
}

function DeadLetterCard({ item, endpoint }: { item: DeadLetter; endpoint: string }) {
    const { t } = useTranslation();
    const form = useForm({ attempts: item.attempts, reason: '' });
    const reasons: Record<string, string> = {
        checkpoint_closed: t('agentConsole.checkpointClosed'),
        runner_stopped: t('agentConsole.runnerStopped'),
        runner_unknown: t('agentConsole.runnerUnknown'),
        attempts_exhausted: t('agentConsole.attemptsExhausted'),
        last_retry: t('agentConsole.attemptsExhausted'),
    };
    const reason = reasons[item.reason] ?? t('agentConsole.notRedrivable');

    return (
        <Card className="border-[var(--danger-fg)]/30">
            <CardHeader className="pb-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2">
                        <Link
                            href={`/issues/${item.issue_key}`}
                            className="font-mono text-sm font-semibold text-[var(--accent-fg)] hover:underline"
                        >
                            {item.issue_key}
                        </Link>
                        <Badge variant="danger">{reason}</Badge>
                    </div>
                    <Badge variant="outline">{t('agentConsole.attemptsLabel', { count: String(item.attempts) })}</Badge>
                </div>
            </CardHeader>
            <CardContent>
                {item.may_redrive ? (
                    <form
                        className="flex flex-col gap-2.5 sm:flex-row sm:items-end"
                        onSubmit={(event) => {
                            event.preventDefault();
                            if (!form.processing && form.data.reason.trim()) {
                                form.transform((data) => ({ ...data, reason: data.reason.trim() }));
                                form.post(endpoint, { preserveScroll: true });
                            }
                        }}
                    >
                        <div className="flex-1 space-y-1.5">
                            <Label htmlFor={`redrive-reason-${item.id}`} className="text-xs">
                                {t('agentConsole.reason')}
                            </Label>
                            <Input
                                id={`redrive-reason-${item.id}`}
                                value={form.data.reason}
                                maxLength={500}
                                placeholder={t('agentConsole.reasonPlaceholder')}
                                onChange={(event) => form.setData('reason', event.currentTarget.value)}
                            />
                            {form.errors.reason && (
                                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                    {form.errors.reason}
                                </p>
                            )}
                        </div>
                        <Button
                            size="sm"
                            disabled={form.processing || !form.data.reason.trim()}
                            type="submit"
                            className="gap-1.5"
                        >
                            <RefreshCw className="size-3.5" />
                            <span>{t('agentConsole.redrive')}</span>
                        </Button>
                    </form>
                ) : (
                    <p className="text-xs text-[var(--text-muted)]">{t('agentConsole.notRedrivable')}</p>
                )}
            </CardContent>
        </Card>
    );
}

export default function AgentRuns({
    project,
    approvals,
    approvalNext,
    suggestions = [],
    suggestionNext = null,
    runs,
    runNext,
    policies,
    accounts,
    canEditPolicy,
    events,
    eventNext,
    focusRun,
    deadLetters = [],
    deadNext = null,
}: {
    project: Project;
    approvals: Approval[];
    approvalNext: number | null;
    suggestions?: PreviewSuggestion[];
    suggestionNext?: number | null;
    runs: Run[];
    runNext: number | null;
    policies: PolicyEntry[];
    accounts: number[];
    canEditPolicy: boolean;
    events: RunEvent[];
    eventNext: number | null;
    focusRun: number | null;
    deadLetters?: DeadLetter[];
    deadNext?: number | null;
}) {
    const { t } = useTranslation();
    const [activeTab, setActiveTab] = useState<ConsoleTab>(() => {
        if (focusRun !== null) return 'runs';
        if (approvals.length > 0) return 'approvals';
        if (deadLetters.length > 0) return 'dead_letters';
        return 'runs';
    });
    const [actor, setActor] = useState('0');
    const [action, setAction] = useState<Action>('summary');
    const [mode, setMode] = useState<Mode | null>(null);
    const [busy, setBusy] = useState(false);
    const [failed, setFailed] = useState(false);
    const [rollbackTarget, setRollbackTarget] = useState<Run | null>(null);

    const base = `/projects/${project.id}/agent-runs`;
    const found = policies.find((entry) => entry.agent_account_id === Number(actor) && entry.action_kind === action);
    const effectiveMode = MODES[found?.mode ?? 0] ?? 'preview';
    const selectedMode = mode ?? effectiveMode;

    function savePolicy() {
        if (busy || !mode || mode === effectiveMode) return;
        setBusy(true);
        setFailed(false);
        router.patch(
            `${base}/policy`,
            {
                agent_account_id: Number(actor) || null,
                action,
                mode,
                version: found?.version ?? 0,
            },
            {
                preserveScroll: true,
                onSuccess: () => setMode(null),
                onError: () => setFailed(true),
                onFinish: () => setBusy(false),
            },
        );
    }

    function controlRun(run: Run, command: 'pause' | 'resume' | 'cancel') {
        setBusy(true);
        setFailed(false);
        router.post(
            `${base}/${run.id}/control`,
            { command, version: run.version },
            {
                preserveScroll: true,
                onError: () => setFailed(true),
                onFinish: () => setBusy(false),
            },
        );
    }

    function confirmRollback() {
        if (!rollbackTarget || busy) return;
        const target = rollbackTarget;
        setBusy(true);
        setFailed(false);
        router.post(
            `${base}/${target.id}/rollback-summary`,
            {},
            {
                preserveScroll: true,
                onSuccess: () => setRollbackTarget(null),
                onError: () => setFailed(true),
                onFinish: () => setBusy(false),
            },
        );
    }

    function dismissSuggestion(deliveryId: number) {
        if (busy) return;
        setBusy(true);
        setFailed(false);
        router.post(
            `${base}/suggestions/${deliveryId}/dismiss`,
            {},
            {
                preserveScroll: true,
                onError: () => setFailed(true),
                onFinish: () => setBusy(false),
            },
        );
    }

    function stateLabel(state: string) {
        switch (state) {
            case 'running':
                return t('agentConsole.running');
            case 'waiting':
                return t('agentConsole.waiting');
            case 'paused':
                return t('agentConsole.paused');
            case 'resume_queued':
                return t('agentConsole.queued');
            default:
                return t('agentConsole.stopped');
        }
    }

    const tabs: { id: ConsoleTab; label: string; count: number; icon: typeof Inbox }[] = [
        { id: 'approvals', label: t('agentConsole.tabs.approvals'), count: approvals.length, icon: Inbox },
        { id: 'runs', label: t('agentConsole.tabs.runs'), count: runs.length, icon: Activity },
        ...(canEditPolicy
            ? [
                  {
                      id: 'policies' as const,
                      label: t('agentConsole.tabs.policies'),
                      count: policies.length,
                      icon: Sliders,
                  },
              ]
            : []),
        {
            id: 'dead_letters',
            label: t('agentConsole.tabs.deadLetters'),
            count: deadLetters.length,
            icon: AlertOctagon,
        },
    ];

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('agentConsole.title')}`} />

            <div className="mx-auto max-w-6xl space-y-6">
                {/* Header */}
                <div className="space-y-4 border-b border-[var(--border-subtle)] pb-5">
                    <Link
                        href={`/projects/${project.id}/settings?section=agents`}
                        className="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)]"
                    >
                        <ArrowLeft className="size-3.5" />
                        <span>{t('agentConsole.backToSettings')}</span>
                    </Link>

                    <div className="flex flex-wrap items-center justify-between gap-4">
                        <div className="flex min-w-0 flex-1 items-center gap-3.5">
                            <ProjectAvatar
                                projectId={project.id}
                                projectKey={project.key}
                                name={project.name}
                                color={project.avatar_color}
                                avatarUrl={project.avatar_url}
                                avatarPath={project.avatar_path}
                                size="lg"
                            />
                            <div className="min-w-0">
                                <div className="flex flex-wrap items-center gap-2">
                                    <h1 className="text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                                        {t('agentConsole.title')}
                                    </h1>
                                    <Badge variant="outline" className="font-mono text-[11px]">
                                        {project.key}
                                    </Badge>
                                </div>
                                <p className="mt-0.5 text-sm text-[var(--text-muted)]">{t('agentConsole.subtitle')}</p>
                            </div>
                        </div>

                        <div className="ml-auto shrink-0">
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => router.reload()}
                                className="gap-1.5"
                            >
                                <RefreshCw className="size-3.5" />
                                <span>{t('agentConsole.refresh')}</span>
                            </Button>
                        </div>
                    </div>
                </div>

                {/* Guarded execution notice */}
                <div className="flex items-start gap-2.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-3 text-xs text-[var(--text-secondary)]">
                    <Info className="mt-0.5 size-4 shrink-0 text-[var(--accent-fg)]" />
                    <span>{t('agentConsole.noExecution')}</span>
                </div>

                {failed && (
                    <div
                        role="alert"
                        className="flex items-start gap-2 rounded-lg border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-4 py-3 text-xs text-[var(--danger-fg)]"
                    >
                        <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                        <span>{t('agentConsole.error')}</span>
                    </div>
                )}

                {/* Clickable KPI Strip */}
                <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    <button
                        type="button"
                        onClick={() => setActiveTab('approvals')}
                        className={cn(
                            'cursor-pointer rounded-lg border bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:border-[var(--accent-primary)]/50',
                            activeTab === 'approvals'
                                ? 'border-[var(--accent-primary)]'
                                : 'border-[var(--border-default)]',
                        )}
                    >
                        <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                            <span>{t('agentConsole.approvals')}</span>
                            <Inbox className="size-4 text-[var(--warning-fg)]" />
                        </div>
                        <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{approvals.length}</p>
                    </button>

                    <button
                        type="button"
                        onClick={() => setActiveTab('runs')}
                        className={cn(
                            'cursor-pointer rounded-lg border bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:border-[var(--accent-primary)]/50',
                            activeTab === 'runs' ? 'border-[var(--accent-primary)]' : 'border-[var(--border-default)]',
                        )}
                    >
                        <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                            <span>{t('agentConsole.runs')}</span>
                            <Activity className="size-4 text-[var(--accent-fg)]" />
                        </div>
                        <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{runs.length}</p>
                    </button>

                    {canEditPolicy && (
                        <button
                            type="button"
                            onClick={() => setActiveTab('policies')}
                            className={cn(
                                'cursor-pointer rounded-lg border bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:border-[var(--accent-primary)]/50',
                                activeTab === 'policies'
                                    ? 'border-[var(--accent-primary)]'
                                    : 'border-[var(--border-default)]',
                            )}
                        >
                            <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                <span>{t('agentConsole.policies')}</span>
                                <Shield className="size-4 text-[var(--accent-fg)]" />
                            </div>
                            <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{policies.length}</p>
                        </button>
                    )}

                    <button
                        type="button"
                        onClick={() => setActiveTab('dead_letters')}
                        className={cn(
                            'cursor-pointer rounded-lg border bg-[var(--bg-elevated)] p-4 text-left transition-colors hover:border-[var(--accent-primary)]/50',
                            activeTab === 'dead_letters'
                                ? 'border-[var(--accent-primary)]'
                                : 'border-[var(--border-default)]',
                        )}
                    >
                        <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                            <span>{t('agentConsole.deadLetters')}</span>
                            <AlertOctagon
                                className={cn(
                                    'size-4',
                                    deadLetters.length > 0 ? 'text-[var(--danger-fg)]' : 'text-[var(--text-muted)]',
                                )}
                            />
                        </div>
                        <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{deadLetters.length}</p>
                    </button>
                </div>

                {/* How it works 3-step guide */}
                <Card className="bg-[var(--bg-surface)]/70">
                    <CardHeader className="pb-3">
                        <CardTitle className="flex items-center gap-2 text-sm">
                            <Sparkles className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('agentConsole.howItWorksTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="grid gap-3 sm:grid-cols-3">
                        {[
                            { title: t('agentConsole.step1Title'), desc: t('agentConsole.step1Desc') },
                            { title: t('agentConsole.step2Title'), desc: t('agentConsole.step2Desc') },
                            { title: t('agentConsole.step3Title'), desc: t('agentConsole.step3Desc') },
                        ].map((step) => (
                            <div
                                key={step.title}
                                className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3"
                            >
                                <p className="text-xs font-semibold text-[var(--text-primary)]">{step.title}</p>
                                <p className="mt-1 text-xs leading-relaxed text-[var(--text-muted)]">{step.desc}</p>
                            </div>
                        ))}
                    </CardContent>
                </Card>

                {/* Tab bar */}
                <div className="flex flex-wrap items-center gap-1 border-b border-[var(--border-default)]">
                    {tabs.map((tab) => {
                        const Icon = tab.icon;
                        const active = tab.id === activeTab;
                        return (
                            <button
                                key={tab.id}
                                type="button"
                                onClick={() => setActiveTab(tab.id)}
                                className={cn(
                                    'inline-flex cursor-pointer items-center gap-2 border-b-2 px-3.5 py-2.5 text-xs font-medium transition-colors',
                                    active
                                        ? 'border-[var(--accent-primary)] text-[var(--accent-fg)]'
                                        : 'border-transparent text-[var(--text-muted)] hover:text-[var(--text-primary)]',
                                )}
                            >
                                <Icon className="size-3.5" />
                                <span>{tab.label}</span>
                                <span
                                    className={cn(
                                        'rounded px-1.5 py-0.5 text-[10px] font-semibold',
                                        active
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'bg-[var(--bg-subtle)] text-[var(--text-muted)]',
                                    )}
                                >
                                    {tab.count}
                                </span>
                            </button>
                        );
                    })}
                </div>

                {/* Tab 1: Approval Queue */}
                {activeTab === 'approvals' && (
                    <section className="space-y-4">
                        {approvals.length === 0 ? (
                            <Card className="border-dashed">
                                <CardContent className="flex flex-col items-center justify-center py-12 text-center">
                                    <div className="flex size-11 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                                        <Inbox className="size-5" />
                                    </div>
                                    <p className="mt-3 text-sm font-medium text-[var(--text-primary)]">
                                        {t('agentConsole.noApprovals')}
                                    </p>
                                </CardContent>
                            </Card>
                        ) : (
                            approvals.map((item) => (
                                <ApprovalCard
                                    key={`${item.id}-${item.version}`}
                                    item={item}
                                    endpoint={`${base}/approvals/${item.id}`}
                                />
                            ))
                        )}
                        {approvalNext !== null && (
                            <Button variant="outline" size="sm" asChild>
                                <Link
                                    aria-label={t('agentConsole.olderApprovals')}
                                    href={`${base}?approval_before=${approvalNext}`}
                                >
                                    {t('agentConsole.olderApprovals')}
                                </Link>
                            </Button>
                        )}
                        {suggestions.length > 0 && (
                            <div className="space-y-3 pt-2">
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <div>
                                        <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                                            {t('agentConsole.suggestionsTitle')}
                                        </h2>
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('agentConsole.suggestionsSubtitle')}
                                        </p>
                                    </div>
                                    <Badge variant="outline">{suggestions.length}</Badge>
                                </div>
                                {suggestions.map((suggestion) => (
                                    <Card key={suggestion.delivery_id}>
                                        <CardHeader className="border-b border-[var(--border-subtle)] pb-3">
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <Link
                                                        href={`/issues/${suggestion.issue_key}`}
                                                        className="font-mono text-sm font-semibold text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        {suggestion.issue_key}
                                                    </Link>
                                                    <Badge variant="primary">
                                                        {t(`agentConsole.action.${suggestion.action_kind}`)}
                                                    </Badge>
                                                    <Badge variant="default">
                                                        {t('agentConsole.previewOnlyBadge')}
                                                    </Badge>
                                                </div>
                                                <div className="flex items-center gap-2">
                                                    <span className="text-xs text-[var(--text-muted)]">
                                                        {formatUnix(suggestion.created_at)}
                                                    </span>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        disabled={busy}
                                                        onClick={() => dismissSuggestion(suggestion.delivery_id)}
                                                    >
                                                        {t('agentConsole.dismissSuggestion')}
                                                    </Button>
                                                </div>
                                            </div>
                                        </CardHeader>
                                        <CardContent className="pt-4">
                                            {suggestion.action_kind === 'summary' ? (
                                                <div className="grid gap-3 sm:grid-cols-2">
                                                    <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3">
                                                        <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                            {t('agentConsole.currentSummary')}
                                                        </p>
                                                        <p className="mt-1 break-words text-sm text-[var(--text-secondary)]">
                                                            {suggestion.current_summary ?? '—'}
                                                        </p>
                                                    </div>
                                                    <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3">
                                                        <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                            {t('agentConsole.proposedSummary')}
                                                        </p>
                                                        <p className="mt-1 break-words text-sm font-medium text-[var(--text-primary)]">
                                                            {suggestion.payload.summary ?? '—'}
                                                        </p>
                                                    </div>
                                                </div>
                                            ) : (
                                                <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5">
                                                    <div className="mb-1.5 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                        <MessageSquare className="size-3.5" />
                                                        <span>{t('agentConsole.action.comment')}</span>
                                                    </div>
                                                    <p className="whitespace-pre-wrap break-words text-sm text-[var(--text-primary)]">
                                                        {suggestion.payload.body}
                                                    </p>
                                                </div>
                                            )}
                                        </CardContent>
                                    </Card>
                                ))}
                                {suggestionNext !== null && (
                                    <Button variant="outline" size="sm" asChild>
                                        <Link href={`${base}?suggestion_before=${suggestionNext}`}>
                                            {t('agentConsole.olderSuggestions')}
                                        </Link>
                                    </Button>
                                )}
                            </div>
                        )}
                    </section>
                )}

                {/* Tab 2: Runs & Activity Stream */}
                {activeTab === 'runs' && (
                    <div className="grid gap-6 lg:grid-cols-12">
                        <div className="space-y-3 lg:col-span-7">
                            {runs.length === 0 ? (
                                <Card className="border-dashed">
                                    <CardContent className="flex flex-col items-center justify-center py-12 text-center">
                                        <div className="flex size-11 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                                            <Activity className="size-5" />
                                        </div>
                                        <p className="mt-3 text-sm font-medium text-[var(--text-primary)]">
                                            {t('agentConsole.noRuns')}
                                        </p>
                                    </CardContent>
                                </Card>
                            ) : (
                                runs.map((run) => {
                                    const focused = focusRun === run.id;
                                    return (
                                        <Card
                                            key={run.id}
                                            className={cn(
                                                focused &&
                                                    'border-[var(--accent-primary)] ring-1 ring-[var(--accent-primary)]/20',
                                            )}
                                        >
                                            <CardContent className="flex flex-wrap items-center justify-between gap-3 p-4">
                                                <div className="flex flex-wrap items-center gap-2.5">
                                                    <Link
                                                        href={`/issues/${run.issue_key}`}
                                                        className="font-mono text-sm font-semibold text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        {run.issue_key}
                                                    </Link>
                                                    <Badge variant={runStateBadgeVariant(run.state)}>
                                                        {stateLabel(run.state)}
                                                    </Badge>
                                                    <span className="font-mono text-xs text-[var(--text-muted)]">
                                                        {t('agentConsole.runNumber', { id: String(run.id) })}
                                                    </span>
                                                </div>

                                                <div className="flex flex-wrap items-center gap-1.5">
                                                    <Button
                                                        size="sm"
                                                        variant={focused ? 'secondary' : 'outline'}
                                                        asChild
                                                        className="h-7 gap-1 text-xs"
                                                    >
                                                        <Link href={`${base}?focus_run=${run.id}`}>
                                                            <History className="size-3.5" />
                                                            <span>{t('agentConsole.activity')}</span>
                                                        </Link>
                                                    </Button>
                                                    {run.state === 'running' && (
                                                        <Button
                                                            size="sm"
                                                            disabled={busy}
                                                            variant="outline"
                                                            className="h-7 gap-1 text-xs"
                                                            onClick={() => controlRun(run, 'pause')}
                                                        >
                                                            <Pause className="size-3" />
                                                            <span>{t('agentConsole.pause')}</span>
                                                        </Button>
                                                    )}
                                                    {run.state === 'paused' && (
                                                        <Button
                                                            size="sm"
                                                            disabled={busy}
                                                            variant="outline"
                                                            className="h-7 gap-1 text-xs"
                                                            onClick={() => controlRun(run, 'resume')}
                                                        >
                                                            <Play className="size-3" />
                                                            <span>{t('agentConsole.resume')}</span>
                                                        </Button>
                                                    )}
                                                    {run.state !== 'stopped' && (
                                                        <Button
                                                            size="sm"
                                                            disabled={busy}
                                                            variant="outline"
                                                            className="h-7 text-xs text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)]"
                                                            onClick={() => controlRun(run, 'cancel')}
                                                        >
                                                            {t('agentConsole.cancel')}
                                                        </Button>
                                                    )}
                                                    <Button
                                                        size="sm"
                                                        disabled={busy}
                                                        variant="ghost"
                                                        className="h-7 gap-1 text-xs text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                                        onClick={() => setRollbackTarget(run)}
                                                    >
                                                        <RotateCcw className="size-3" />
                                                        <span>{t('agentConsole.rollbackSummary')}</span>
                                                    </Button>
                                                </div>
                                            </CardContent>
                                        </Card>
                                    );
                                })
                            )}
                            {runNext !== null && (
                                <Button variant="outline" size="sm" asChild>
                                    <Link href={`${base}?run_before=${runNext}`}>{t('agentConsole.olderRuns')}</Link>
                                </Button>
                            )}
                        </div>

                        {/* Right: Activity Timeline */}
                        <div className="lg:col-span-5">
                            <Card>
                                <CardHeader className="border-b border-[var(--border-subtle)] pb-3">
                                    <CardTitle className="flex items-center justify-between text-sm">
                                        <span className="flex items-center gap-2">
                                            <History className="size-4 text-[var(--accent-fg)]" />
                                            <span>{t('agentConsole.activity')}</span>
                                        </span>
                                        {focusRun !== null && (
                                            <Badge variant="outline" className="font-mono text-[11px]">
                                                {t('agentConsole.runNumber', { id: String(focusRun) })}
                                            </Badge>
                                        )}
                                    </CardTitle>
                                </CardHeader>
                                <CardContent className="pt-4">
                                    {focusRun === null ? (
                                        <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                            {t('agentConsole.selectRunHint')}
                                        </p>
                                    ) : events.length === 0 ? (
                                        <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                            {t('agentConsole.noActivity')}
                                        </p>
                                    ) : (
                                        <ol className="relative space-y-3 border-l border-[var(--border-default)] pl-4">
                                            {events.map((event) => (
                                                <li key={event.sequence} className="relative text-xs">
                                                    <span className="absolute -left-[21px] top-1 size-2.5 rounded-full border-2 border-[var(--bg-elevated)] bg-[var(--accent-primary)]" />
                                                    <div className="flex flex-wrap items-center gap-1.5">
                                                        <Badge variant="outline" className="font-mono text-[10px]">
                                                            {event.event_kind}
                                                        </Badge>
                                                        {event.reason_code && (
                                                            <span className="text-[var(--text-secondary)]">
                                                                {event.reason_code}
                                                            </span>
                                                        )}
                                                        {event.reference_id !== null && (
                                                            <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                                                #{event.reference_id}
                                                            </span>
                                                        )}
                                                    </div>
                                                    <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                                                        {formatUnix(event.created_at)}
                                                    </p>
                                                </li>
                                            ))}
                                        </ol>
                                    )}
                                    {focusRun !== null && eventNext !== null && (
                                        <div className="mt-4">
                                            <Button variant="outline" size="sm" asChild>
                                                <Link href={`${base}?focus_run=${focusRun}&event_before=${eventNext}`}>
                                                    {t('agentConsole.olderActivity')}
                                                </Link>
                                            </Button>
                                        </div>
                                    )}
                                </CardContent>
                            </Card>
                        </div>
                    </div>
                )}

                {/* Tab 3: Action Policies */}
                {activeTab === 'policies' && canEditPolicy && (
                    <div className="grid gap-6 lg:grid-cols-12">
                        <Card className="lg:col-span-7">
                            <CardHeader>
                                <CardTitle className="flex items-center gap-2 text-base">
                                    <Shield className="size-4 text-[var(--accent-fg)]" />
                                    <span>{t('agentConsole.policyMatrixTitle')}</span>
                                </CardTitle>
                            </CardHeader>
                            <CardContent>
                                {policies.length === 0 ? (
                                    <p className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] py-8 text-center text-xs text-[var(--text-muted)]">
                                        {t('agentConsole.policyMatrixEmpty')}
                                    </p>
                                ) : (
                                    <div className="overflow-x-auto rounded-lg border border-[var(--border-subtle)]">
                                        <table className="w-full text-left text-xs">
                                            <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-muted)]">
                                                <tr>
                                                    <th className="px-3.5 py-2.5 font-medium">
                                                        {t('agentConsole.policyScope')}
                                                    </th>
                                                    <th className="px-3.5 py-2.5 font-medium">
                                                        {t('agentConsole.policyAction')}
                                                    </th>
                                                    <th className="px-3.5 py-2.5 font-medium">
                                                        {t('agentConsole.policyMode')}
                                                    </th>
                                                </tr>
                                            </thead>
                                            <tbody className="divide-y divide-[var(--border-subtle)]">
                                                {policies.map((entry) => {
                                                    const m = MODES[entry.mode] ?? 'preview';
                                                    return (
                                                        <tr key={`${entry.agent_account_id}-${entry.action_kind}`}>
                                                            <td className="px-3.5 py-2.5 font-medium text-[var(--text-primary)]">
                                                                {entry.agent_account_id === 0
                                                                    ? t('agentConsole.projectCeiling')
                                                                    : t('agentConsole.account', {
                                                                          id: String(entry.agent_account_id),
                                                                      })}
                                                            </td>
                                                            <td className="px-3.5 py-2.5 text-[var(--text-secondary)]">
                                                                {t(`agentConsole.action.${entry.action_kind}`)}
                                                            </td>
                                                            <td className="px-3.5 py-2.5">
                                                                <Badge variant={modeBadgeVariant(m)}>
                                                                    {t(`agentConsole.mode.${m}`)}
                                                                </Badge>
                                                            </td>
                                                        </tr>
                                                    );
                                                })}
                                            </tbody>
                                        </table>
                                    </div>
                                )}
                            </CardContent>
                        </Card>

                        <Card className="lg:col-span-5">
                            <CardHeader>
                                <CardTitle className="flex items-center gap-2 text-base">
                                    <Sliders className="size-4 text-[var(--accent-fg)]" />
                                    <span>{t('agentConsole.policyEditorTitle')}</span>
                                </CardTitle>
                                <CardDescription>{t('agentConsole.policyEditorDesc')}</CardDescription>
                            </CardHeader>
                            <CardContent>
                                <form
                                    className="space-y-4"
                                    onSubmit={(event) => {
                                        event.preventDefault();
                                        savePolicy();
                                    }}
                                >
                                    <div className="space-y-1.5">
                                        <Label className="text-xs">{t('agentConsole.policyScope')}</Label>
                                        <Select
                                            value={actor}
                                            onValueChange={(value) => {
                                                setActor(value);
                                                setMode(null);
                                            }}
                                        >
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="0">{t('agentConsole.projectCeiling')}</SelectItem>
                                                {accounts.map((id) => (
                                                    <SelectItem key={id} value={String(id)}>
                                                        {t('agentConsole.account', { id: String(id) })}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    <div className="space-y-1.5">
                                        <Label className="text-xs">{t('agentConsole.policyAction')}</Label>
                                        <Select
                                            value={action}
                                            onValueChange={(value) => {
                                                setAction(value as Action);
                                                setMode(null);
                                            }}
                                        >
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {ACTIONS.map((value) => (
                                                    <SelectItem key={value} value={value}>
                                                        {t(`agentConsole.action.${value}`)}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    <div className="space-y-1.5">
                                        <Label className="text-xs">{t('agentConsole.policyMode')}</Label>
                                        <Select value={selectedMode} onValueChange={(value) => setMode(value as Mode)}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {MODES.map((value) => (
                                                    <SelectItem key={value} value={value}>
                                                        {t(`agentConsole.mode.${value}`)}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                        <p className="text-[11px] text-[var(--text-muted)]">
                                            {selectedMode === 'preview'
                                                ? t('agentConsole.modeHelpPreview')
                                                : selectedMode === 'approval'
                                                  ? t('agentConsole.modeHelpApproval')
                                                  : t('agentConsole.modeHelpAutomatic')}
                                        </p>
                                    </div>

                                    <Button
                                        type="submit"
                                        size="sm"
                                        className="w-full"
                                        disabled={busy || mode === null || mode === effectiveMode}
                                    >
                                        {busy ? t('common.saving') : t('common.save')}
                                    </Button>
                                </form>
                            </CardContent>
                        </Card>
                    </div>
                )}

                {/* Tab 4: Dead Letters */}
                {activeTab === 'dead_letters' && (
                    <section className="space-y-4">
                        {deadLetters.length === 0 ? (
                            <Card className="border-dashed">
                                <CardContent className="flex flex-col items-center justify-center py-12 text-center">
                                    <div className="flex size-11 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[var(--text-muted)]">
                                        <AlertOctagon className="size-5" />
                                    </div>
                                    <p className="mt-3 text-sm font-medium text-[var(--text-primary)]">
                                        {t('agentConsole.noDeadLetters')}
                                    </p>
                                </CardContent>
                            </Card>
                        ) : (
                            deadLetters.map((item) => (
                                <DeadLetterCard
                                    key={item.id}
                                    item={item}
                                    endpoint={`${base}/dead-letters/${item.id}/redrive`}
                                />
                            ))
                        )}
                        {deadNext !== null && (
                            <Button variant="outline" size="sm" asChild>
                                <Link href={`${base}?dead_before=${deadNext}`}>
                                    {t('agentConsole.olderDeadLetters')}
                                </Link>
                            </Button>
                        )}
                    </section>
                )}
            </div>

            {/* Rollback Summary Confirmation Dialog */}
            <AlertDialog open={Boolean(rollbackTarget)} onOpenChange={(open) => !open && setRollbackTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('agentConsole.rollbackConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {rollbackTarget
                                ? t('agentConsole.rollbackConfirmDesc', { id: String(rollbackTarget.id) })
                                : ''}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmRollback}>
                            {t('agentConsole.rollbackSummary')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
