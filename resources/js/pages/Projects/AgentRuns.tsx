import { Head, Link, router, useForm } from '@inertiajs/react';
import {
    AlertTriangle,
    ArrowRight,
    MoreHorizontal,
    Pause,
    Play,
    RefreshCw,
    RotateCcw,
    SquareTerminal,
    X,
    XCircle,
} from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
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
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { type TranslationKey, useTranslation } from '@/i18n';
import { ProjectSettingsLayout } from '@/layouts/ProjectSettingsLayout';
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

const RUN_BADGES: Record<string, 'primary' | 'warning'> = {
    running: 'primary',
    waiting: 'warning',
    resume_queued: 'warning',
};

function formatUnix(ts: number, locale: string): string {
    if (!Number.isFinite(ts) || ts <= 0) return '—';
    const date = new Date(ts > 1_000_000_000_000 ? ts : ts * 1000);
    if (Number.isNaN(date.getTime())) return '—';
    return date.toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });
}

function IssueLink({ issueKey }: { issueKey: string }) {
    return (
        <Link href={`/issues/${issueKey}`} className="font-mono text-[var(--accent-fg)] hover:underline">
            {issueKey}
        </Link>
    );
}

/** What the agent wants to change, shown the same way for proposals and previews. */
function ProposedChange({
    kind,
    current,
    payload,
    transition,
}: {
    kind: Action;
    current: string | null;
    payload: Approval['payload'];
    transition?: Approval['transition'];
}) {
    const { t } = useTranslation();
    if (kind === 'summary') {
        return (
            <dl className="grid gap-x-6 gap-y-3 text-sm sm:grid-cols-2">
                <div className="min-w-0">
                    <dt className="text-xs text-[var(--text-muted)]">{t('agentConsole.currentSummary')}</dt>
                    <dd className="mt-0.5 wrap-anywhere text-[var(--text-secondary)]">{current ?? '—'}</dd>
                </div>
                <div className="min-w-0">
                    <dt className="text-xs text-[var(--text-muted)]">{t('agentConsole.proposedSummary')}</dt>
                    <dd className="mt-0.5 font-medium wrap-anywhere">{payload.summary ?? '—'}</dd>
                </div>
            </dl>
        );
    }
    if (kind === 'comment') {
        return (
            <p className="border-l-2 border-[var(--border-strong)] pl-3 text-sm wrap-anywhere whitespace-pre-wrap">
                {payload.body}
            </p>
        );
    }
    return transition ? (
        <p className="flex flex-wrap items-center gap-2">
            <Badge>{transition.from_name}</Badge>
            <ArrowRight className="size-3.5 text-[var(--text-muted)]" />
            <Badge variant="primary">{transition.to_name}</Badge>
        </p>
    ) : (
        <p className="text-sm text-[var(--text-secondary)]">
            {t('agentConsole.transitionId', { id: String(payload.transition_id ?? '') })}
        </p>
    );
}

function ApprovalRow({ item, endpoint }: { item: Approval; endpoint: string }) {
    const { t, locale } = useTranslation();
    const form = useForm({ version: item.version, decision: 'approved' as Decision, reason: '' });
    const writeable = !form.processing && form.data.reason.trim().length > 0;

    function decide(decision: Decision) {
        if (!writeable || (decision === 'approved' && item.stale_revision)) return;
        form.transform((data) => ({ ...data, reason: data.reason.trim(), decision }));
        form.post(endpoint, { preserveScroll: true });
    }

    return (
        <SettingsRow
            className="hover:bg-transparent"
            title={<IssueLink issueKey={item.issue_key} />}
            meta={
                <>
                    <span>{t(`agentConsole.action.${item.action_kind}`)}</span>
                    {item.stale_revision && <Badge variant="warning">{t('agentConsole.staleBadge')}</Badge>}
                </>
            }
            description={t('agentConsole.expiresAt', { time: formatUnix(item.expires_at, locale) })}
        >
            <div className="mt-3 space-y-4">
                {item.stale_revision && (
                    <SettingsNote role="status" tone="warning" icon={AlertTriangle}>
                        {t('agentConsole.stale')}
                    </SettingsNote>
                )}
                <ProposedChange
                    kind={item.action_kind}
                    current={item.current_summary}
                    payload={item.payload}
                    transition={item.transition}
                />
                <div className="flex flex-wrap items-end gap-3">
                    <SettingsField
                        id={`review-reason-${item.id}`}
                        label={t('agentConsole.reason')}
                        error={form.errors.reason}
                        className="flex-1 basis-64"
                    >
                        <Input
                            id={`review-reason-${item.id}`}
                            value={form.data.reason}
                            maxLength={500}
                            placeholder={t('agentConsole.reasonPlaceholder')}
                            onChange={(event) => form.setData('reason', event.currentTarget.value)}
                        />
                    </SettingsField>
                    <div className="flex flex-wrap items-center gap-2">
                        <Button
                            type="button"
                            variant="ghost"
                            className="text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)]"
                            disabled={!writeable}
                            onClick={() => decide('rejected')}
                        >
                            {t('agentConsole.reject')}
                        </Button>
                        <Button
                            type="button"
                            variant="outline"
                            disabled={!writeable}
                            onClick={() => decide('changes_requested')}
                        >
                            {t('agentConsole.requestChanges')}
                        </Button>
                        <Button
                            type="button"
                            disabled={!writeable || item.stale_revision}
                            onClick={() => decide('approved')}
                        >
                            {t('agentConsole.approve')}
                        </Button>
                    </div>
                </div>
            </div>
        </SettingsRow>
    );
}

function DeadLetterRow({ item, endpoint }: { item: DeadLetter; endpoint: string }) {
    const { t } = useTranslation();
    const form = useForm({ attempts: item.attempts, reason: '' });
    const reasons: Record<string, string> = {
        checkpoint_closed: t('agentConsole.checkpointClosed'),
        runner_stopped: t('agentConsole.runnerStopped'),
        runner_unknown: t('agentConsole.runnerUnknown'),
        attempts_exhausted: t('agentConsole.attemptsExhausted'),
        last_retry: t('agentConsole.attemptsExhausted'),
    };

    return (
        <SettingsRow
            className="hover:bg-transparent"
            title={<IssueLink issueKey={item.issue_key} />}
            meta={reasons[item.reason] ? <Badge variant="danger">{reasons[item.reason]}</Badge> : null}
            description={
                <>
                    {t('agentConsole.attemptsLabel', { count: String(item.attempts) })}
                    {!item.may_redrive && ` · ${t('agentConsole.notRedrivable')}`}
                </>
            }
        >
            {item.may_redrive && (
                <form
                    className="mt-3 flex flex-wrap items-end gap-3"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (!form.processing && form.data.reason.trim()) {
                            form.transform((data) => ({ ...data, reason: data.reason.trim() }));
                            form.post(endpoint, { preserveScroll: true });
                        }
                    }}
                >
                    <SettingsField
                        id={`redrive-reason-${item.id}`}
                        label={t('agentConsole.reason')}
                        error={form.errors.reason}
                        className="flex-1 basis-64"
                    >
                        <Input
                            id={`redrive-reason-${item.id}`}
                            value={form.data.reason}
                            maxLength={500}
                            placeholder={t('agentConsole.reasonPlaceholder')}
                            onChange={(event) => form.setData('reason', event.currentTarget.value)}
                        />
                    </SettingsField>
                    <Button type="submit" variant="outline" disabled={form.processing || !form.data.reason.trim()}>
                        <RefreshCw className="size-4" />
                        {t('agentConsole.redrive')}
                    </Button>
                </form>
            )}
        </SettingsRow>
    );
}

/** Loads the next page of one list. Keeps the open tab. */
function OlderLink({ href, children }: { href: string; children: ReactNode }) {
    return (
        <Button variant="outline" size="sm" asChild>
            <Link href={href} preserveState preserveScroll>
                {children}
            </Link>
        </Button>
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
    const { t, locale } = useTranslation();
    const [activeTab, setActiveTab] = useState<ConsoleTab>(() => {
        if (focusRun !== null) return 'runs';
        if (approvals.length > 0 || suggestions.length > 0) return 'approvals';
        if (deadLetters.length > 0) return 'dead_letters';
        return 'runs';
    });
    const [busy, setBusy] = useState(false);
    const [failed, setFailed] = useState(false);
    const [confirming, setConfirming] = useState<{ run: Run; action: 'cancel' | 'rollback' } | null>(null);
    const [automatic, setAutomatic] = useState<{ actor: number; action: Action } | null>(null);

    const base = `/projects/${project.id}/agent-runs`;
    const request = {
        preserveScroll: true,
        preserveState: true,
        onStart: () => {
            setBusy(true);
            setFailed(false);
        },
        onError: () => setFailed(true),
        onFinish: () => setBusy(false),
    };

    const policyFor = (actor: number, action: Action) =>
        policies.find((entry) => entry.agent_account_id === actor && entry.action_kind === action);
    // Agents without access any more can still have saved policies; they are shown but not editable.
    const policyActors = [...new Set([0, ...accounts, ...policies.map((entry) => entry.agent_account_id)])];
    const actorName = (actor: number) =>
        actor === 0 ? t('agentConsole.projectCeiling') : t('agentConsole.account', { id: String(actor) });

    function savePolicy(actor: number, action: Action, mode: Mode) {
        router.patch(
            `${base}/policy`,
            { agent_account_id: actor || null, action, mode, version: policyFor(actor, action)?.version ?? 0 },
            request,
        );
    }

    function controlRun(run: Run, command: 'pause' | 'resume' | 'cancel') {
        router.post(`${base}/${run.id}/control`, { command, version: run.version }, request);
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

    function reasonLabel(event: RunEvent) {
        const known = event.reason_code ? `agentConsole.event.${event.reason_code}` : null;
        const label = known
            ? t(known as TranslationKey)
            : t(`agentConsole.eventKind.${event.event_kind}` as TranslationKey);
        return label === known ? (event.reason_code ?? '').replaceAll('_', ' ') : label;
    }

    const tabs: { id: ConsoleTab; label: string; count?: number }[] = [
        { id: 'approvals', label: t('agentConsole.tabs.approvals'), count: approvals.length },
        { id: 'runs', label: t('agentConsole.tabs.runs'), count: runs.length },
        ...(canEditPolicy ? [{ id: 'policies' as const, label: t('agentConsole.tabs.policies') }] : []),
        { id: 'dead_letters', label: t('agentConsole.tabs.deadLetters'), count: deadLetters.length },
    ];

    return (
        <ProjectSettingsLayout
            project={project}
            activeSection="agents"
            onSelectSection={(section) => router.visit(`/projects/${project.id}/settings?section=${section}`)}
            canAdminister
            title={t('agentConsole.title')}
            subtitle={t('agentConsole.subtitle')}
            headerActions={
                <Button type="button" size="sm" variant="outline" onClick={() => router.reload()}>
                    <RefreshCw className="size-4" />
                    {t('agentConsole.refresh')}
                </Button>
            }
        >
            <Head title={`${project.key} · ${t('agentConsole.title')}`} />

            {failed && (
                <SettingsNote role="alert" tone="danger" icon={AlertTriangle} className="mb-4">
                    {t('agentConsole.error')}
                </SettingsNote>
            )}

            <Tabs value={activeTab} onValueChange={(value) => setActiveTab(value as ConsoleTab)}>
                <TabsList className="max-w-full overflow-x-auto scrollbar-thin [scrollbar-color:var(--border-strong)_transparent]">
                    {tabs.map((tab) => (
                        <TabsTrigger key={tab.id} value={tab.id} className="shrink-0 gap-1.5 whitespace-nowrap">
                            {tab.label}
                            {Boolean(tab.count) && (
                                <span
                                    className={cn(
                                        'rounded px-1.5 text-xs font-semibold tabular-nums',
                                        tab.id === 'dead_letters'
                                            ? 'bg-[var(--danger-bg)] text-[var(--danger-fg)]'
                                            : 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                                    )}
                                >
                                    {tab.count}
                                </span>
                            )}
                        </TabsTrigger>
                    ))}
                </TabsList>

                <TabsContent value="approvals" className="space-y-6">
                    <div className="space-y-3">
                        <SettingsCard>
                            {approvals.length === 0 ? (
                                <SettingsEmpty className="border-t-0">{t('agentConsole.noApprovals')}</SettingsEmpty>
                            ) : (
                                <SettingsRows className="border-t-0">
                                    {approvals.map((item) => (
                                        <ApprovalRow
                                            key={`${item.id}-${item.version}`}
                                            item={item}
                                            endpoint={`${base}/approvals/${item.id}`}
                                        />
                                    ))}
                                </SettingsRows>
                            )}
                        </SettingsCard>
                        {approvalNext !== null && (
                            <OlderLink href={`${base}?approval_before=${approvalNext}`}>
                                {t('agentConsole.olderApprovals')}
                            </OlderLink>
                        )}
                    </div>

                    {suggestions.length > 0 && (
                        <div className="space-y-3">
                            <SettingsCard
                                title={t('agentConsole.suggestionsTitle')}
                                count={suggestions.length}
                                description={t('agentConsole.suggestionsSubtitle')}
                            >
                                <SettingsRows>
                                    {suggestions.map((suggestion) => (
                                        <SettingsRow
                                            key={suggestion.delivery_id}
                                            className="hover:bg-transparent"
                                            title={<IssueLink issueKey={suggestion.issue_key} />}
                                            meta={<span>{t(`agentConsole.action.${suggestion.action_kind}`)}</span>}
                                            description={formatUnix(suggestion.created_at, locale)}
                                            actions={
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={busy}
                                                    aria-label={`${t('agentConsole.dismissSuggestion')}: ${suggestion.issue_key}`}
                                                    onClick={() =>
                                                        router.post(
                                                            `${base}/suggestions/${suggestion.delivery_id}/dismiss`,
                                                            {},
                                                            request,
                                                        )
                                                    }
                                                >
                                                    {t('agentConsole.dismissSuggestion')}
                                                </Button>
                                            }
                                        >
                                            <div className="mt-3">
                                                <ProposedChange
                                                    kind={suggestion.action_kind}
                                                    current={suggestion.current_summary}
                                                    payload={suggestion.payload}
                                                />
                                            </div>
                                        </SettingsRow>
                                    ))}
                                </SettingsRows>
                            </SettingsCard>
                            {suggestionNext !== null && (
                                <OlderLink href={`${base}?suggestion_before=${suggestionNext}`}>
                                    {t('agentConsole.olderSuggestions')}
                                </OlderLink>
                            )}
                        </div>
                    )}
                </TabsContent>

                <TabsContent value="runs">
                    <div
                        className={cn(
                            'grid items-start gap-6',
                            focusRun !== null && 'xl:grid-cols-[minmax(0,1fr)_20rem]',
                        )}
                    >
                        <div className="min-w-0 space-y-3">
                            {runs.length === 0 ? (
                                <EmptyState
                                    variant="automation"
                                    title={t('agentConsole.noRuns')}
                                    description={t('agentConsole.runsEmptyDesc')}
                                />
                            ) : (
                                <SettingsCard>
                                    <SettingsRows className="border-t-0">
                                        {runs.map((run) => (
                                            <RunRow
                                                key={run.id}
                                                run={run}
                                                state={stateLabel(run.state)}
                                                href={`${base}?focus_run=${run.id}`}
                                                focused={focusRun === run.id}
                                                busy={busy}
                                                onControl={(command) => controlRun(run, command)}
                                                onConfirm={(action) => setConfirming({ run, action })}
                                            />
                                        ))}
                                    </SettingsRows>
                                </SettingsCard>
                            )}
                            {runNext !== null && (
                                <OlderLink href={`${base}?run_before=${runNext}`}>
                                    {t('agentConsole.olderRuns')}
                                </OlderLink>
                            )}
                        </div>

                        {focusRun !== null && (
                            <SettingsCard
                                title={t('agentConsole.activityOf', { id: String(focusRun) })}
                                action={
                                    <Button size="icon" variant="ghost" className="size-6" asChild>
                                        <Link
                                            href={base}
                                            preserveState
                                            preserveScroll
                                            title={t('agentConsole.closeActivity')}
                                            aria-label={t('agentConsole.closeActivity')}
                                        >
                                            <X className="size-4" />
                                        </Link>
                                    </Button>
                                }
                            >
                                {events.length === 0 ? (
                                    <SettingsEmpty>{t('agentConsole.noActivity')}</SettingsEmpty>
                                ) : (
                                    <ol className="space-y-3 border-t border-[var(--border-subtle)] px-5 py-4">
                                        {events.map((event) => (
                                            <li key={event.sequence} className="flex gap-3 text-sm">
                                                <span className="mt-1.5 size-2 shrink-0 rounded-full bg-[var(--border-strong)]" />
                                                <div className="min-w-0">
                                                    <p className="wrap-anywhere">
                                                        {reasonLabel(event)}
                                                        {event.reference_id !== null && (
                                                            <span className="ml-1.5 font-mono text-xs text-[var(--text-muted)]">
                                                                #{event.reference_id}
                                                            </span>
                                                        )}
                                                    </p>
                                                    <p className="text-xs text-[var(--text-muted)]">
                                                        {formatUnix(event.created_at, locale)}
                                                    </p>
                                                </div>
                                            </li>
                                        ))}
                                    </ol>
                                )}
                                {eventNext !== null && (
                                    <div className="px-5 pb-4">
                                        <OlderLink href={`${base}?focus_run=${focusRun}&event_before=${eventNext}`}>
                                            {t('agentConsole.olderActivity')}
                                        </OlderLink>
                                    </div>
                                )}
                            </SettingsCard>
                        )}
                    </div>
                </TabsContent>

                {canEditPolicy && (
                    <TabsContent value="policies">
                        <SettingsCard
                            title={t('agentConsole.tabs.policies')}
                            description={t('agentConsole.policyDesc')}
                        >
                            <SettingsTable>
                                <table>
                                    <thead>
                                        <tr>
                                            <th scope="col">{t('agentConsole.policyScope')}</th>
                                            {ACTIONS.map((action) => (
                                                <th key={action} scope="col">
                                                    {t(`agentConsole.action.${action}`)}
                                                </th>
                                            ))}
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {policyActors.map((actor) => (
                                            <tr key={actor}>
                                                <td className="font-medium whitespace-nowrap">{actorName(actor)}</td>
                                                {ACTIONS.map((action) => (
                                                    <td key={action}>
                                                        <Select
                                                            value={
                                                                MODES[policyFor(actor, action)?.mode ?? 0] ?? 'preview'
                                                            }
                                                            disabled={
                                                                busy || (actor !== 0 && !accounts.includes(actor))
                                                            }
                                                            onValueChange={(mode) =>
                                                                mode === 'automatic'
                                                                    ? setAutomatic({ actor, action })
                                                                    : savePolicy(actor, action, mode as Mode)
                                                            }
                                                        >
                                                            <SelectTrigger
                                                                className="h-8 min-w-40"
                                                                aria-label={`${actorName(actor)}: ${t(`agentConsole.action.${action}`)}`}
                                                            >
                                                                <SelectValue />
                                                            </SelectTrigger>
                                                            <SelectContent>
                                                                {MODES.map((mode) => (
                                                                    <SelectItem key={mode} value={mode}>
                                                                        {t(`agentConsole.mode.${mode}`)}
                                                                    </SelectItem>
                                                                ))}
                                                            </SelectContent>
                                                        </Select>
                                                    </td>
                                                ))}
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </SettingsTable>
                        </SettingsCard>
                    </TabsContent>
                )}

                <TabsContent value="dead_letters" className="space-y-3">
                    <SettingsCard>
                        {deadLetters.length === 0 ? (
                            <SettingsEmpty className="border-t-0">{t('agentConsole.noDeadLetters')}</SettingsEmpty>
                        ) : (
                            <SettingsRows className="border-t-0">
                                {deadLetters.map((item) => (
                                    <DeadLetterRow
                                        key={`${item.id}-${item.attempts}`}
                                        item={item}
                                        endpoint={`${base}/dead-letters/${item.id}/redrive`}
                                    />
                                ))}
                            </SettingsRows>
                        )}
                    </SettingsCard>
                    {deadNext !== null && (
                        <OlderLink href={`${base}?dead_before=${deadNext}`}>
                            {t('agentConsole.olderDeadLetters')}
                        </OlderLink>
                    )}
                </TabsContent>
            </Tabs>

            <AlertDialog open={confirming !== null} onOpenChange={(open) => !open && setConfirming(null)}>
                {confirming && (
                    <AlertDialogContent>
                        <AlertDialogHeader>
                            <AlertDialogTitle>
                                {confirming.action === 'cancel'
                                    ? t('agentConsole.cancelConfirmTitle', { id: String(confirming.run.id) })
                                    : t('agentConsole.rollbackConfirmTitle')}
                            </AlertDialogTitle>
                            <AlertDialogDescription>
                                {confirming.action === 'cancel'
                                    ? t('agentConsole.cancelConfirmDesc', { key: confirming.run.issue_key })
                                    : t('agentConsole.rollbackConfirmDesc', { id: String(confirming.run.id) })}
                            </AlertDialogDescription>
                        </AlertDialogHeader>
                        <AlertDialogFooter>
                            <AlertDialogCancel>
                                {t(confirming.action === 'cancel' ? 'agentConsole.keepRun' : 'common.cancel')}
                            </AlertDialogCancel>
                            <AlertDialogAction
                                onClick={() =>
                                    confirming.action === 'cancel'
                                        ? controlRun(confirming.run, 'cancel')
                                        : router.post(`${base}/${confirming.run.id}/rollback-summary`, {}, request)
                                }
                            >
                                {t(
                                    confirming.action === 'cancel'
                                        ? 'agentConsole.cancel'
                                        : 'agentConsole.rollbackSummary',
                                )}
                            </AlertDialogAction>
                        </AlertDialogFooter>
                    </AlertDialogContent>
                )}
            </AlertDialog>

            <AlertDialog open={automatic !== null} onOpenChange={(open) => !open && setAutomatic(null)}>
                {automatic && (
                    <AlertDialogContent>
                        <AlertDialogHeader>
                            <AlertDialogTitle>{t('agentConsole.automaticConfirmTitle')}</AlertDialogTitle>
                            <AlertDialogDescription>
                                {t('agentConsole.automaticConfirmDesc', {
                                    action: t(`agentConsole.action.${automatic.action}`),
                                    scope: actorName(automatic.actor),
                                })}
                            </AlertDialogDescription>
                        </AlertDialogHeader>
                        <AlertDialogFooter>
                            <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                            <AlertDialogAction
                                variant="default"
                                onClick={() => savePolicy(automatic.actor, automatic.action, 'automatic')}
                            >
                                {t('agentConsole.automaticConfirm')}
                            </AlertDialogAction>
                        </AlertDialogFooter>
                    </AlertDialogContent>
                )}
            </AlertDialog>
        </ProjectSettingsLayout>
    );
}

function RunRow({
    run,
    state,
    href,
    focused,
    busy,
    onControl,
    onConfirm,
}: {
    run: Run;
    state: string;
    href: string;
    focused: boolean;
    busy: boolean;
    onControl: (command: 'pause' | 'resume') => void;
    onConfirm: (action: 'cancel' | 'rollback') => void;
}) {
    const { t } = useTranslation();
    return (
        <SettingsRow
            icon={SquareTerminal}
            className={cn(focused && 'bg-[var(--accent-subtle)] hover:bg-[var(--accent-subtle)]')}
            title={<IssueLink issueKey={run.issue_key} />}
            meta={<Badge variant={RUN_BADGES[run.state] ?? 'default'}>{state}</Badge>}
            description={t('agentConsole.runNumber', { id: String(run.id) })}
            actions={
                <>
                    {!focused && (
                        <Button size="sm" variant="outline" asChild>
                            <Link
                                href={href}
                                preserveState
                                preserveScroll
                                aria-label={t('agentConsole.activityOf', { id: String(run.id) })}
                            >
                                {t('agentConsole.viewActivity')}
                            </Link>
                        </Button>
                    )}
                    {run.state === 'running' && (
                        <Button size="sm" variant="outline" disabled={busy} onClick={() => onControl('pause')}>
                            <Pause className="size-3.5" />
                            {t('agentConsole.pause')}
                        </Button>
                    )}
                    {run.state === 'paused' && (
                        <Button size="sm" variant="outline" disabled={busy} onClick={() => onControl('resume')}>
                            <Play className="size-3.5" />
                            {t('agentConsole.resume')}
                        </Button>
                    )}
                    <DropdownMenu modal={false}>
                        <DropdownMenuTrigger asChild>
                            <Button
                                type="button"
                                size="icon"
                                variant="ghost"
                                disabled={busy}
                                aria-label={t('agentConsole.moreActions', { id: String(run.id) })}
                            >
                                <MoreHorizontal className="size-4" />
                            </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="end">
                            <DropdownMenuItem onSelect={() => onConfirm('rollback')}>
                                <RotateCcw className="size-4" />
                                {t('agentConsole.rollbackSummary')}
                            </DropdownMenuItem>
                            {run.state !== 'stopped' && (
                                <DropdownMenuItem
                                    className="text-[var(--danger-fg)]"
                                    onSelect={() => onConfirm('cancel')}
                                >
                                    <XCircle className="size-4" />
                                    {t('agentConsole.cancel')}
                                </DropdownMenuItem>
                            )}
                        </DropdownMenuContent>
                    </DropdownMenu>
                </>
            }
        />
    );
}
