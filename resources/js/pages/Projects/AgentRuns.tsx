import { Head, Link, router, useForm } from '@inertiajs/react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project } from '@/types/org';

type Action = 'summary' | 'comment' | 'transition';
type Mode = 'preview' | 'approval' | 'automatic';
type Decision = 'approved' | 'rejected' | 'changes_requested';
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

const ACTIONS: Action[] = ['summary', 'comment', 'transition'];
const MODES: Mode[] = ['preview', 'approval', 'automatic'];

function ApprovalCard({ item, endpoint }: { item: Approval; endpoint: string }) {
    const { t } = useTranslation();
    const form = useForm({ version: item.version, decision: 'approved' as Decision, reason: '' });
    const writeable = !form.processing && form.data.reason.trim().length > 0;
    const summary = item.action_kind === 'summary';

    function decide(decision: Decision) {
        if (!writeable || (decision === 'approved' && item.stale_revision)) return;
        form.transform((data) => ({ ...data, reason: data.reason.trim(), decision }));
        form.post(endpoint, { preserveScroll: true });
    }

    return (
        <Card>
            <CardHeader>
                <CardTitle>
                    {item.issue_key} · {t(`agentConsole.action.${item.action_kind}`)}
                </CardTitle>
            </CardHeader>
            <CardContent className="space-y-3">
                {item.stale_revision && <p role="status">{t('agentConsole.stale')}</p>}
                {summary ? (
                    <dl className="space-y-2">
                        <div>
                            <dt>{t('agentConsole.currentSummary')}</dt>
                            <dd className="break-words">{item.current_summary}</dd>
                        </div>
                        <div>
                            <dt>{t('agentConsole.proposedSummary')}</dt>
                            <dd className="break-words">{item.payload.summary}</dd>
                        </div>
                    </dl>
                ) : item.action_kind === 'comment' ? (
                    <p className="whitespace-pre-wrap break-words">{item.payload.body}</p>
                ) : (
                    <div>
                        <p>{t('agentConsole.transitionId', { id: String(item.payload.transition_id ?? '') })}</p>
                        {item.transition && (
                            <p className="break-words">
                                {t('agentConsole.transitionChange', {
                                    from: item.transition.from_name,
                                    to: item.transition.to_name,
                                })}
                            </p>
                        )}
                    </div>
                )}
                <Label htmlFor={`review-reason-${item.id}`}>{t('agentConsole.reason')}</Label>
                <Input
                    id={`review-reason-${item.id}`}
                    value={form.data.reason}
                    maxLength={500}
                    onChange={(event) => form.setData('reason', event.currentTarget.value)}
                />
                {form.errors.reason && <p role="alert">{form.errors.reason}</p>}
                <div className="flex flex-wrap gap-2">
                    <Button
                        type="button"
                        disabled={!writeable || item.stale_revision}
                        onClick={() => decide('approved')}
                    >
                        {t('agentConsole.approve')}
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
                        variant="destructive"
                        disabled={!writeable}
                        onClick={() => decide('rejected')}
                    >
                        {t('agentConsole.reject')}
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
        <Card>
            <CardHeader>
                <CardTitle>
                    {item.issue_key} · {reason}
                </CardTitle>
            </CardHeader>
            <CardContent>
                {item.may_redrive ? (
                    <form
                        className="space-y-2"
                        onSubmit={(event) => {
                            event.preventDefault();
                            if (!form.processing && form.data.reason.trim()) {
                                form.transform((data) => ({ ...data, reason: data.reason.trim() }));
                                form.post(endpoint, { preserveScroll: true });
                            }
                        }}
                    >
                        <Label htmlFor={`redrive-reason-${item.id}`}>{t('agentConsole.reason')}</Label>
                        <Input
                            id={`redrive-reason-${item.id}`}
                            value={form.data.reason}
                            maxLength={500}
                            onChange={(event) => form.setData('reason', event.currentTarget.value)}
                        />
                        {form.errors.reason && <p role="alert">{form.errors.reason}</p>}
                        <Button disabled={form.processing || !form.data.reason.trim()} type="submit">
                            {t('agentConsole.redrive')}
                        </Button>
                    </form>
                ) : (
                    <p>{t('agentConsole.notRedrivable')}</p>
                )}
            </CardContent>
        </Card>
    );
}

export default function AgentRuns({
    project,
    approvals,
    approvalNext,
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
    runs: Run[];
    runNext: number | null;
    policies: { agent_account_id: number; action_kind: Action; mode: number; version: number }[];
    accounts: number[];
    canEditPolicy: boolean;
    events: {
        sequence: number;
        event_kind: string;
        reason_code: string | null;
        reference_id: number | null;
        created_at: number;
    }[];
    eventNext: number | null;
    focusRun: number | null;
    deadLetters?: DeadLetter[];
    deadNext?: number | null;
}) {
    const { t } = useTranslation();
    const [actor, setActor] = useState('0');
    const [action, setAction] = useState<Action>('summary');
    const [mode, setMode] = useState<Mode | null>(null);
    const [busy, setBusy] = useState(false);
    const [failed, setFailed] = useState(false);
    const base = `/projects/${project.id}/agent-runs`;
    const found = policies.find((entry) => entry.agent_account_id === Number(actor) && entry.action_kind === action);
    const effectiveMode = MODES[found?.mode ?? 0] ?? 'preview';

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

    return (
        <ProjectLayout project={project}>
            <Head title={t('agentConsole.title')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-semibold">{t('agentConsole.title')}</h1>
                    <p className="text-muted-foreground">{t('agentConsole.noExecution')}</p>
                </div>
                {failed && <p role="alert">{t('agentConsole.error')}</p>}
                {canEditPolicy && (
                    <Card>
                        <CardHeader>
                            <CardTitle>{t('agentConsole.policies')}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form
                                className="flex flex-wrap items-end gap-3"
                                onSubmit={(event) => {
                                    event.preventDefault();
                                    savePolicy();
                                }}
                            >
                                <label className="flex flex-col gap-1">
                                    {t('agentConsole.policyScope')}
                                    <select
                                        value={actor}
                                        onChange={(event) => {
                                            setActor(event.target.value);
                                            setMode(null);
                                        }}
                                    >
                                        <option value="0">{t('agentConsole.projectCeiling')}</option>
                                        {accounts.map((id) => (
                                            <option key={id} value={id}>
                                                {t('agentConsole.account', { id: String(id) })}
                                            </option>
                                        ))}
                                    </select>
                                </label>
                                <label className="flex flex-col gap-1">
                                    {t('agentConsole.policyAction')}
                                    <select
                                        value={action}
                                        onChange={(event) => {
                                            setAction(event.target.value as Action);
                                            setMode(null);
                                        }}
                                    >
                                        {ACTIONS.map((value) => (
                                            <option key={value} value={value}>
                                                {t(`agentConsole.action.${value}`)}
                                            </option>
                                        ))}
                                    </select>
                                </label>
                                <label className="flex flex-col gap-1">
                                    {t('agentConsole.policyMode')}
                                    <select
                                        value={mode ?? effectiveMode}
                                        onChange={(event) => setMode(event.target.value as Mode)}
                                    >
                                        {MODES.map((value) => (
                                            <option key={value} value={value}>
                                                {t(`agentConsole.mode.${value}`)}
                                            </option>
                                        ))}
                                    </select>
                                </label>
                                <Button type="submit" disabled={busy || mode === null || mode === effectiveMode}>
                                    {t('common.save')}
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                )}
                <section className="space-y-3">
                    <h2 className="text-xl font-semibold">{t('agentConsole.approvals')}</h2>
                    {!approvals.length && <p>{t('agentConsole.noApprovals')}</p>}
                    {approvals.map((item) => (
                        <ApprovalCard
                            key={`${item.id}-${item.version}`}
                            item={item}
                            endpoint={`${base}/approvals/${item.id}`}
                        />
                    ))}
                    {approvalNext !== null && (
                        <Link
                            aria-label={t('agentConsole.olderApprovals')}
                            href={`${base}?approval_before=${approvalNext}`}
                        >
                            {t('agentConsole.olderApprovals')}
                        </Link>
                    )}
                </section>
                <section className="space-y-3">
                    <h2 className="text-xl font-semibold">{t('agentConsole.runs')}</h2>
                    {!runs.length && <p>{t('agentConsole.noRuns')}</p>}
                    {runs.map((run) => (
                        <Card key={run.id}>
                            <CardContent className="flex flex-wrap items-center justify-between gap-3 pt-6">
                                <p>
                                    {run.issue_key} · {stateLabel(run.state)}
                                </p>
                                <div className="flex flex-wrap gap-2">
                                    <Button variant="outline" asChild>
                                        <Link href={`${base}?focus_run=${run.id}`}>{t('agentConsole.activity')}</Link>
                                    </Button>
                                    {run.state === 'running' && (
                                        <Button
                                            disabled={busy}
                                            variant="outline"
                                            onClick={() => controlRun(run, 'pause')}
                                        >
                                            {t('agentConsole.pause')}
                                        </Button>
                                    )}
                                    {run.state === 'paused' && (
                                        <Button
                                            disabled={busy}
                                            variant="outline"
                                            onClick={() => controlRun(run, 'resume')}
                                        >
                                            {t('agentConsole.resume')}
                                        </Button>
                                    )}
                                    {run.state !== 'stopped' && (
                                        <Button
                                            disabled={busy}
                                            variant="outline"
                                            onClick={() => controlRun(run, 'cancel')}
                                        >
                                            {t('agentConsole.cancel')}
                                        </Button>
                                    )}
                                </div>
                            </CardContent>
                        </Card>
                    ))}
                    {runNext !== null && (
                        <Link href={`${base}?run_before=${runNext}`}>{t('agentConsole.olderRuns')}</Link>
                    )}
                </section>
                <section className="space-y-3">
                    <h2 className="text-xl font-semibold">{t('agentConsole.deadLetters')}</h2>
                    {!deadLetters.length && <p>{t('agentConsole.noDeadLetters')}</p>}
                    {deadLetters.map((item) => (
                        <DeadLetterCard
                            key={item.id}
                            item={item}
                            endpoint={`${base}/dead-letters/${item.id}/redrive`}
                        />
                    ))}
                    {deadNext !== null && (
                        <Link href={`${base}?dead_before=${deadNext}`}>{t('agentConsole.olderDeadLetters')}</Link>
                    )}
                </section>
                {focusRun !== null && (
                    <section className="space-y-3">
                        <h2 className="text-xl font-semibold">{t('agentConsole.activity')}</h2>
                        {events.length ? (
                            <ul className="space-y-2">
                                {events.map((event) => (
                                    <li key={event.sequence}>
                                        {event.event_kind}
                                        {event.reason_code ? ` · ${event.reason_code}` : ''}
                                        {event.reference_id === null ? '' : ` · #${event.reference_id}`}
                                    </li>
                                ))}
                            </ul>
                        ) : (
                            <p>{t('agentConsole.noActivity')}</p>
                        )}
                        {eventNext !== null && (
                            <Link href={`${base}?focus_run=${focusRun}&event_before=${eventNext}`}>
                                {t('agentConsole.olderActivity')}
                            </Link>
                        )}
                    </section>
                )}
            </div>
        </ProjectLayout>
    );
}
