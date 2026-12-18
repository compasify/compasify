import { Head, Link, router, usePage } from '@inertiajs/react';
import { ChevronLeft, ChevronRight, Clock, Download, Lock, Play, Plus, Square, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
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
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { apiRequest } from '@/lib/http';
import type { SharedPageProps, UserSummary } from '@/types/auth';

interface TimesheetEntry {
    id: number;
    issue_id: number;
    issue_key: string;
    issue_summary: string;
    project_name: string;
    date: string;
    minutes: number;
    is_billable: boolean;
    activity_type_id: number | null;
    approval_status: string;
    description: string | null;
    cost_cents: number;
    bill_cents: number;
}

interface TimesheetPeriod {
    id: number;
    user_id: number;
    period_start: string;
    period_end: string;
    status: string;
    total_minutes: number;
    billable_minutes: number;
    review_note?: string | null;
}

interface ActivityTypeDto {
    id: number;
    name: string;
    is_billable_default: boolean;
}

interface TimesheetPayload {
    period_start: string;
    period_end: string;
    current_period: TimesheetPeriod | null;
    periods: TimesheetPeriod[];
    entries: TimesheetEntry[];
    activity_types: ActivityTypeDto[];
    active_timer: { id: number; issue_id: number; activity_type_id?: number | null; started_at: string } | null;
    active_timer_issue: { id: number; key: string; summary: string } | null;
    issue_options: { id: number; key: string; summary: string }[];
    members: UserSummary[];
    selected_user_id: number;
    is_admin: boolean;
    summary: {
        total_minutes: number;
        billable_minutes: number;
        non_billable_minutes: number;
        total_cost_cents: number;
        total_bill_cents: number;
    };
}

const fmtHours = (mins: number) => `${(mins / 60).toFixed(1)}h`;
const fmtMoney = (cents: number) => `$${(cents / 100).toLocaleString(undefined, { minimumFractionDigits: 2 })}`;

function shiftIsoDate(iso: string, deltaDays: number): string {
    const [y, m, d] = iso.split('-').map(Number);
    const dt = new Date(Date.UTC(y, (m || 1) - 1, d || 1));
    dt.setUTCDate(dt.getUTCDate() + deltaDays);
    return dt.toISOString().slice(0, 10);
}

function formatElapsed(startedAt: string, nowMs: number): string {
    const startMs = Date.parse(startedAt);
    const totalSecs = Number.isFinite(startMs) ? Math.max(0, Math.floor((nowMs - startMs) / 1000)) : 0;
    const hrs = Math.floor(totalSecs / 3600);
    const mins = Math.floor((totalSecs % 3600) / 60);
    const secs = totalSecs % 60;
    return [hrs, mins, secs].map((v) => String(v).padStart(2, '0')).join(':');
}

export default function Timesheets({
    organization,
    timesheet,
}: {
    organization: { id: number; name: string };
    timesheet: TimesheetPayload;
}) {
    const { t } = useTranslation();
    const [selectedIssue, setSelectedIssue] = useState(
        timesheet.issue_options[0] ? String(timesheet.issue_options[0].id) : '',
    );
    const [selectedActivityType, setSelectedActivityType] = useState('none');
    const [entryDate, setEntryDate] = useState(timesheet.period_start);
    const [minutes, setMinutes] = useState('60');
    const [billable, setBillable] = useState('yes');
    const [description, setDescription] = useState('');
    const [busy, setBusy] = useState(false);

    const [newActivityName, setNewActivityName] = useState('');
    const [newActivityBillable, setNewActivityBillable] = useState(true);

    const [reviewNotes, setReviewNotes] = useState<Record<number, string>>({});
    const [deleteEntryTarget, setDeleteEntryTarget] = useState<TimesheetEntry | null>(null);
    const [lockPeriodTarget, setLockPeriodTarget] = useState<TimesheetPeriod | null>(null);
    const [nowMs, setNowMs] = useState(() => Date.now());

    useEffect(() => {
        setEntryDate(timesheet.period_start);
    }, [timesheet.period_start]);

    useEffect(() => {
        if (!selectedIssue && timesheet.issue_options[0]) {
            setSelectedIssue(String(timesheet.issue_options[0].id));
        }
    }, [timesheet.issue_options, selectedIssue]);

    useEffect(() => {
        if (!timesheet.active_timer) return;
        setNowMs(Date.now());
        const id = window.setInterval(() => setNowMs(Date.now()), 1000);
        return () => window.clearInterval(id);
    }, [timesheet.active_timer]);

    const membersMap = useMemo(() => {
        const map = new Map<number, UserSummary>();
        for (const m of timesheet.members) {
            map.set(m.id, m);
        }
        return map;
    }, [timesheet.members]);

    const activityTypesMap = useMemo(() => {
        const map = new Map<number, ActivityTypeDto>();
        for (const act of timesheet.activity_types) {
            map.set(act.id, act);
        }
        return map;
    }, [timesheet.activity_types]);

    const navigatePeriod = (periodStart: string | null, periodEnd: string | null, userId?: number) => {
        const params: Record<string, string | number> = {};
        if (periodStart && periodEnd) {
            params.period_start = periodStart;
            params.period_end = periodEnd;
        }
        const targetUid = userId ?? timesheet.selected_user_id;
        if (timesheet.is_admin && targetUid) {
            params.user_id = targetUid;
        }
        router.get('/timesheets', params, { preserveScroll: true });
    };

    const runMutation = async (
        url: string,
        method: 'POST' | 'DELETE',
        body: unknown,
        successMessage: string,
        onSuccess?: () => void,
    ) => {
        setBusy(true);
        try {
            const res = await apiRequest(url, {
                method,
                body,
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(successMessage);
            onSuccess?.();
            router.reload({ only: ['timesheet'] });
        } finally {
            setBusy(false);
        }
    };

    const handleActivityTypeSelect = (val: string) => {
        setSelectedActivityType(val);
        if (val !== 'none') {
            const found = activityTypesMap.get(Number(val));
            if (found) {
                setBillable(found.is_billable_default ? 'yes' : 'no');
            }
        }
    };

    const authUserId = usePage<SharedPageProps>().props.auth?.user?.id;
    const isViewingOther = Boolean(authUserId && timesheet.selected_user_id !== authUserId);
    const isLocked = timesheet.current_period?.status === 'locked';
    const exportHref = `/timesheets/export?period_start=${encodeURIComponent(timesheet.period_start)}&period_end=${encodeURIComponent(timesheet.period_end)}${
        timesheet.is_admin ? `&user_id=${timesheet.selected_user_id}` : ''
    }`;

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('timesheetsHub.title')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-4">
                    <div>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                            <Clock className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('timesheetsHub.title')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('timesheetsHub.subtitle')}</p>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        {!isViewingOther && (
                            <>
                                {timesheet.active_timer ? (
                                    <Button
                                        type="button"
                                        variant="destructive"
                                        disabled={busy}
                                        onClick={() =>
                                            void runMutation(
                                                `/timers/${timesheet.active_timer!.id}/stop`,
                                                'POST',
                                                {},
                                                t('timesheetsHub.entryLoggedToast'),
                                            )
                                        }
                                    >
                                        <Square className="h-4 w-4" />
                                        <span>{t('timesheetsHub.stopTimer')}</span>
                                    </Button>
                                ) : (
                                    <Button
                                        type="button"
                                        variant="secondary"
                                        disabled={busy || !selectedIssue}
                                        onClick={() =>
                                            void runMutation(
                                                '/timers/start',
                                                'POST',
                                                {
                                                    issue_id: Number(selectedIssue),
                                                    activity_type_id:
                                                        selectedActivityType !== 'none'
                                                            ? Number(selectedActivityType)
                                                            : null,
                                                    is_billable: billable === 'yes',
                                                    description: description.trim() || null,
                                                },
                                                t('timesheetsHub.timerRunning'),
                                            )
                                        }
                                    >
                                        <Play className="h-4 w-4" />
                                        <span>{t('timesheetsHub.startTimer')}</span>
                                    </Button>
                                )}
                                <Button
                                    type="button"
                                    disabled={busy || isLocked}
                                    onClick={() =>
                                        void runMutation(
                                            '/timesheets/submit',
                                            'POST',
                                            {
                                                period_start: timesheet.period_start,
                                                period_end: timesheet.period_end,
                                            },
                                            t('timesheetsHub.periodSubmittedToast'),
                                        )
                                    }
                                >
                                    {t('timesheetsHub.submitPeriod')}
                                </Button>
                            </>
                        )}
                        <Button type="button" variant="outline" asChild>
                            <a href={exportHref}>
                                <Download className="h-4 w-4" />
                                <span>{t('timesheetsHub.exportCsv')}</span>
                            </a>
                        </Button>
                    </div>
                </div>

                {/* Week navigation + Admin member filter */}
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-2.5">
                    <div className="flex flex-wrap items-center gap-2">
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            aria-label={t('timesheetsHub.prevWeek')}
                            onClick={() =>
                                navigatePeriod(
                                    shiftIsoDate(timesheet.period_start, -7),
                                    shiftIsoDate(timesheet.period_end, -7),
                                )
                            }
                        >
                            <ChevronLeft className="h-4 w-4" />
                            <span>{t('timesheetsHub.prevWeek')}</span>
                        </Button>
                        <span className="px-2 font-mono text-xs font-semibold text-[var(--text-primary)]">
                            {timesheet.period_start} → {timesheet.period_end}
                        </span>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            aria-label={t('timesheetsHub.nextWeek')}
                            onClick={() =>
                                navigatePeriod(
                                    shiftIsoDate(timesheet.period_start, 7),
                                    shiftIsoDate(timesheet.period_end, 7),
                                )
                            }
                        >
                            <span>{t('timesheetsHub.nextWeek')}</span>
                            <ChevronRight className="h-4 w-4" />
                        </Button>
                        <Button type="button" size="sm" variant="ghost" onClick={() => navigatePeriod(null, null)}>
                            {t('timesheetsHub.currentWeek')}
                        </Button>
                    </div>

                    {timesheet.is_admin && timesheet.members.length > 0 && (
                        <div className="flex items-center gap-2">
                            <Label className="text-xs text-[var(--text-muted)]">
                                {t('timesheetsHub.memberFilter')}
                            </Label>
                            <Select
                                value={String(timesheet.selected_user_id)}
                                onValueChange={(uid) =>
                                    navigatePeriod(timesheet.period_start, timesheet.period_end, Number(uid))
                                }
                            >
                                <SelectTrigger className="h-8 w-52 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {timesheet.members.map((m) => (
                                        <SelectItem key={m.id} value={String(m.id)}>
                                            {m.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                    )}
                </div>

                {isViewingOther && (
                    <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] px-4 py-2 text-sm text-[var(--text-secondary)]">
                        {t('timesheetsHub.viewingMemberReadOnly')}
                    </div>
                )}

                {!isViewingOther && timesheet.active_timer && (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] px-4 py-2.5 text-sm">
                        <div className="flex flex-wrap items-center gap-2">
                            <Badge variant="primary">{t('timesheetsHub.timerRunning')}</Badge>
                            {timesheet.active_timer_issue && (
                                <Link
                                    href={`/browse/${timesheet.active_timer_issue.key}`}
                                    className="font-medium text-[var(--accent-fg)] hover:underline"
                                >
                                    {timesheet.active_timer_issue.key} · {timesheet.active_timer_issue.summary}
                                </Link>
                            )}
                        </div>
                        <div className="font-mono text-xs font-semibold text-[var(--text-primary)]">
                            {t('timesheetsHub.timerElapsed')}: {formatElapsed(timesheet.active_timer.started_at, nowMs)}
                        </div>
                    </div>
                )}

                {!isViewingOther && isLocked && (
                    <div className="flex items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--warning-bg)] px-4 py-2 text-sm text-[var(--warning-fg)]">
                        <Lock className="h-4 w-4" />
                        <span>{t('timesheetsHub.lockedNotice')}</span>
                    </div>
                )}

                <div className="grid gap-4 md:grid-cols-4">
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs font-medium text-[var(--text-muted)]">
                                {t('timesheetsHub.totalHours')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-2xl font-semibold">
                            {fmtHours(timesheet.summary.total_minutes)}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs font-medium text-[var(--text-muted)]">
                                {t('timesheetsHub.billableHours')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-2xl font-semibold">
                            {fmtHours(timesheet.summary.billable_minutes)}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs font-medium text-[var(--text-muted)]">
                                {t('timesheetsHub.laborCost')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-2xl font-semibold">
                            {fmtMoney(timesheet.summary.total_cost_cents)}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs font-medium text-[var(--text-muted)]">
                                {t('timesheetsHub.billableRevenue')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-2xl font-semibold">
                            {fmtMoney(timesheet.summary.total_bill_cents)}
                        </CardContent>
                    </Card>
                </div>

                {/* Log Entry Form */}
                {!isViewingOther && (
                    <Card>
                        <CardContent className="space-y-3 pt-6">
                            {timesheet.issue_options.length === 0 ? (
                                <p className="text-sm text-[var(--text-muted)]">
                                    {t('timesheetsHub.noIssuesAvailable')}
                                </p>
                            ) : (
                                <>
                                    <div className="grid gap-3 md:grid-cols-6">
                                        <div className="md:col-span-2">
                                            <Select value={selectedIssue} onValueChange={setSelectedIssue}>
                                                <SelectTrigger>
                                                    <SelectValue placeholder={t('timesheetsHub.issueLabel')} />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {timesheet.issue_options.map((iss) => (
                                                        <SelectItem key={iss.id} value={String(iss.id)}>
                                                            {iss.key} · {iss.summary}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                        <Select value={selectedActivityType} onValueChange={handleActivityTypeSelect}>
                                            <SelectTrigger>
                                                <SelectValue placeholder={t('timesheetsHub.activityTypeLabel')} />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="none">
                                                    {t('timesheetsHub.noActivityType')}
                                                </SelectItem>
                                                {timesheet.activity_types.map((act) => (
                                                    <SelectItem key={act.id} value={String(act.id)}>
                                                        {act.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                        <Input
                                            type="date"
                                            value={entryDate}
                                            onChange={(e) => setEntryDate(e.target.value)}
                                        />
                                        <Input
                                            type="number"
                                            min={1}
                                            max={1440}
                                            value={minutes}
                                            onChange={(e) => setMinutes(e.target.value)}
                                            placeholder={t('timesheetsHub.minutesLabel')}
                                        />
                                        <Select value={billable} onValueChange={setBillable}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="yes">{t('timesheetsHub.billableHours')}</SelectItem>
                                                <SelectItem value="no">{t('timesheetsHub.nonBillable')}</SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>
                                    <div className="flex flex-wrap gap-3">
                                        <Input
                                            className="flex-1 min-w-56"
                                            value={description}
                                            onChange={(e) => setDescription(e.target.value)}
                                            placeholder={t('timesheetsHub.descriptionPlaceholder')}
                                        />
                                        <Button
                                            type="button"
                                            disabled={busy || isLocked || !selectedIssue}
                                            onClick={() =>
                                                void runMutation(
                                                    '/timesheets/entries',
                                                    'POST',
                                                    {
                                                        issue_id: Number(selectedIssue),
                                                        entry_date: entryDate,
                                                        minutes: Number(minutes) || 60,
                                                        activity_type_id:
                                                            selectedActivityType !== 'none'
                                                                ? Number(selectedActivityType)
                                                                : null,
                                                        is_billable: billable === 'yes',
                                                        description: description.trim() || null,
                                                    },
                                                    t('timesheetsHub.entryLoggedToast'),
                                                    () => setDescription(''),
                                                )
                                            }
                                        >
                                            <Plus className="h-4 w-4" />
                                            <span>{t('timesheetsHub.logEntry')}</span>
                                        </Button>
                                    </div>
                                </>
                            )}
                        </CardContent>
                    </Card>
                )}

                {/* Entries List */}
                <Card>
                    <CardContent className="pt-6">
                        {timesheet.entries.length === 0 ? (
                            <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                {t('timesheetsHub.empty')}
                            </p>
                        ) : (
                            <div className="space-y-2">
                                {timesheet.entries.map((entry) => {
                                    const act = entry.activity_type_id
                                        ? activityTypesMap.get(entry.activity_type_id)
                                        : undefined;
                                    const canDeleteEntry =
                                        entry.approval_status !== 'approved' && entry.approval_status !== 'locked';
                                    return (
                                        <div
                                            key={entry.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                        >
                                            <div className="space-y-0.5">
                                                <Link
                                                    href={`/browse/${entry.issue_key}`}
                                                    className="font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
                                                >
                                                    {entry.issue_key} · {entry.issue_summary}
                                                </Link>
                                                <div className="text-xs text-[var(--text-muted)]">
                                                    {entry.date} · {entry.project_name}
                                                    {entry.description ? ` · ${entry.description}` : ''}
                                                </div>
                                            </div>
                                            <div className="flex items-center gap-2">
                                                {act && <Badge variant="default">{act.name}</Badge>}
                                                <Badge variant={entry.is_billable ? 'primary' : 'outline'}>
                                                    {fmtHours(entry.minutes)}
                                                </Badge>
                                                <Badge variant="outline">{entry.approval_status}</Badge>
                                                {canDeleteEntry && !isViewingOther && (
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        aria-label={t('common.delete')}
                                                        disabled={busy}
                                                        onClick={() => setDeleteEntryTarget(entry)}
                                                        className="h-7 w-7 text-[var(--danger-fg)]"
                                                    >
                                                        <Trash2 className="h-3.5 w-3.5" />
                                                    </Button>
                                                )}
                                            </div>
                                        </div>
                                    );
                                })}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {/* Admin Activity Types & Period Approvals */}
                {timesheet.is_admin && (
                    <div className="grid gap-6 lg:grid-cols-3">
                        <Card>
                            <CardHeader>
                                <CardTitle className="text-base">{t('timesheetsHub.newActivityType')}</CardTitle>
                            </CardHeader>
                            <CardContent className="space-y-3">
                                <Input
                                    value={newActivityName}
                                    onChange={(e) => setNewActivityName(e.target.value)}
                                    placeholder={t('timesheetsHub.activityTypePlaceholder')}
                                />
                                <label className="flex items-center gap-2 text-xs text-[var(--text-secondary)]">
                                    <Checkbox
                                        checked={newActivityBillable}
                                        onCheckedChange={(v) => setNewActivityBillable(Boolean(v))}
                                    />
                                    <span>{t('timesheetsHub.billableHours')}</span>
                                </label>
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={busy || !newActivityName.trim()}
                                    onClick={() =>
                                        void runMutation(
                                            '/activity-types',
                                            'POST',
                                            {
                                                name: newActivityName.trim(),
                                                is_billable_default: newActivityBillable,
                                            },
                                            t('timesheetsHub.newActivityType'),
                                            () => setNewActivityName(''),
                                        )
                                    }
                                >
                                    <Plus className="h-3.5 w-3.5" />
                                    <span>{t('common.add')}</span>
                                </Button>
                            </CardContent>
                        </Card>

                        <Card className="lg:col-span-2">
                            <CardHeader>
                                <CardTitle className="text-base">{t('timesheetsHub.periodApprovalsTitle')}</CardTitle>
                            </CardHeader>
                            <CardContent className="space-y-3">
                                {timesheet.periods.length === 0 ? (
                                    <p className="text-sm text-[var(--text-muted)]">{t('timesheetsHub.empty')}</p>
                                ) : (
                                    timesheet.periods.map((p) => {
                                        const memberName = membersMap.get(p.user_id)?.name ?? `#${p.user_id}`;
                                        return (
                                            <div
                                                key={p.id}
                                                className="space-y-2 rounded-md border border-[var(--border-subtle)] px-3 py-2.5 text-sm"
                                            >
                                                <div className="flex flex-wrap items-center justify-between gap-2">
                                                    <div>
                                                        <span className="font-semibold text-[var(--text-primary)]">
                                                            {memberName}
                                                        </span>{' '}
                                                        <span className="text-[var(--text-muted)]">
                                                            · {p.period_start} → {p.period_end} ·{' '}
                                                            {fmtHours(p.total_minutes)}
                                                        </span>
                                                    </div>
                                                    <Badge variant="outline">{p.status}</Badge>
                                                </div>

                                                {p.status === 'submitted' && (
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <Input
                                                            value={reviewNotes[p.id] ?? ''}
                                                            onChange={(e) =>
                                                                setReviewNotes((prev) => ({
                                                                    ...prev,
                                                                    [p.id]: e.target.value,
                                                                }))
                                                            }
                                                            placeholder={t('timesheetsHub.reviewNotePlaceholder')}
                                                            className="h-8 flex-1 min-w-48 text-xs"
                                                        />
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            disabled={busy}
                                                            onClick={() =>
                                                                void runMutation(
                                                                    `/timesheets/${p.id}/review`,
                                                                    'POST',
                                                                    {
                                                                        decision: 'approved',
                                                                        review_note: reviewNotes[p.id]?.trim() || null,
                                                                    },
                                                                    t('timesheetsHub.periodReviewedToast'),
                                                                )
                                                            }
                                                        >
                                                            {t('timesheetsHub.approvePeriod')}
                                                        </Button>
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            disabled={busy}
                                                            onClick={() =>
                                                                void runMutation(
                                                                    `/timesheets/${p.id}/review`,
                                                                    'POST',
                                                                    {
                                                                        decision: 'rejected',
                                                                        review_note: reviewNotes[p.id]?.trim() || null,
                                                                    },
                                                                    t('timesheetsHub.periodReviewedToast'),
                                                                )
                                                            }
                                                        >
                                                            {t('timesheetsHub.rejectPeriod')}
                                                        </Button>
                                                    </div>
                                                )}

                                                {p.status === 'approved' && (
                                                    <div className="flex justify-end">
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="secondary"
                                                            disabled={busy}
                                                            onClick={() => setLockPeriodTarget(p)}
                                                        >
                                                            <Lock className="h-3.5 w-3.5" />
                                                            <span>{t('timesheetsHub.lockPeriod')}</span>
                                                        </Button>
                                                    </div>
                                                )}
                                            </div>
                                        );
                                    })
                                )}
                            </CardContent>
                        </Card>
                    </div>
                )}
            </div>

            <AlertDialog open={deleteEntryTarget !== null} onOpenChange={(o) => !o && setDeleteEntryTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('timesheetsHub.deleteEntryTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('timesheetsHub.deleteEntryDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={busy}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            disabled={busy}
                            onClick={() => {
                                if (!deleteEntryTarget) return;
                                const target = deleteEntryTarget;
                                void runMutation(
                                    `/issues/${target.issue_id}/worklogs/${target.id}`,
                                    'DELETE',
                                    undefined,
                                    t('common.delete'),
                                    () => setDeleteEntryTarget(null),
                                );
                            }}
                        >
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            <AlertDialog open={lockPeriodTarget !== null} onOpenChange={(o) => !o && setLockPeriodTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('timesheetsHub.confirmLockTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('timesheetsHub.confirmLockDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={busy}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            variant="default"
                            disabled={busy}
                            onClick={() => {
                                if (!lockPeriodTarget) return;
                                const target = lockPeriodTarget;
                                void runMutation(
                                    `/timesheets/${target.id}/lock`,
                                    'POST',
                                    {},
                                    t('timesheetsHub.periodLockedToast'),
                                    () => setLockPeriodTarget(null),
                                );
                            }}
                        >
                            {t('timesheetsHub.lockPeriod')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </AppShell>
    );
}
