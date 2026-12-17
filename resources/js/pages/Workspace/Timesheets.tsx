import { Head, router } from '@inertiajs/react';
import { Clock, Download, Lock, Play, Plus, Square } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

interface TimesheetEntry {
    id: number;
    issue_id: number;
    issue_key: string;
    issue_summary: string;
    project_name: string;
    date: string;
    minutes: number;
    is_billable: boolean;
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
}

interface TimesheetPayload {
    period_start: string;
    period_end: string;
    current_period: TimesheetPeriod | null;
    periods: TimesheetPeriod[];
    entries: TimesheetEntry[];
    activity_types: { id: number; name: string; is_billable_default: boolean }[];
    active_timer: { id: number; issue_id: number; started_at: string } | null;
    issue_options: { id: number; key: string; summary: string }[];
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
    const [entryDate, setEntryDate] = useState(timesheet.period_start);
    const [minutes, setMinutes] = useState('60');
    const [billable, setBillable] = useState('yes');
    const [description, setDescription] = useState('');
    const [busy, setBusy] = useState(false);

    const postJson = async (url: string, body: Record<string, unknown>) => {
        setBusy(true);
        try {
            const res = await fetch(url, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify(body),
            });
            if (res.ok) {
                router.reload({ only: ['timesheet'] });
            }
        } finally {
            setBusy(false);
        }
    };

    const isLocked = timesheet.current_period?.status === 'locked';

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('timesheetsHub.title')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-4">
                    <div>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                            <Clock className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('timesheetsHub.title')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">{t('timesheetsHub.subtitle')}</p>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        {timesheet.active_timer ? (
                            <Button
                                variant="destructive"
                                disabled={busy}
                                onClick={() => postJson(`/timers/${timesheet.active_timer!.id}/stop`, {})}
                            >
                                <Square className="mr-1.5 h-4 w-4" />
                                {t('timesheetsHub.stopTimer')}
                            </Button>
                        ) : (
                            <Button
                                variant="secondary"
                                disabled={busy || !selectedIssue}
                                onClick={() =>
                                    postJson('/timers/start', {
                                        issue_id: Number(selectedIssue),
                                        is_billable: billable === 'yes',
                                    })
                                }
                            >
                                <Play className="mr-1.5 h-4 w-4" />
                                {t('timesheetsHub.startTimer')}
                            </Button>
                        )}
                        <Button
                            disabled={busy || isLocked}
                            onClick={() =>
                                postJson('/timesheets/submit', {
                                    period_start: timesheet.period_start,
                                    period_end: timesheet.period_end,
                                })
                            }
                        >
                            {t('timesheetsHub.submitPeriod')}
                        </Button>
                        <Button variant="outline" asChild>
                            <a
                                href={`/timesheets/export?period_start=${timesheet.period_start}&period_end=${timesheet.period_end}`}
                            >
                                <Download className="mr-1.5 h-4 w-4" />
                                {t('timesheetsHub.exportCsv')}
                            </a>
                        </Button>
                    </div>
                </div>

                {isLocked && (
                    <div className="flex items-center gap-2 rounded-md border border-amber-500/40 bg-amber-500/10 px-4 py-2 text-sm">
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

                <Card>
                    <CardContent className="pt-6">
                        <div className="grid gap-3 md:grid-cols-6">
                            <div className="md:col-span-2">
                                <Select value={selectedIssue} onValueChange={setSelectedIssue}>
                                    <SelectTrigger>
                                        <SelectValue placeholder="Issue" />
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
                            <Input type="date" value={entryDate} onChange={(e) => setEntryDate(e.target.value)} />
                            <Input
                                type="number"
                                min={1}
                                max={1440}
                                value={minutes}
                                onChange={(e) => setMinutes(e.target.value)}
                                placeholder="Minutes"
                            />
                            <Select value={billable} onValueChange={setBillable}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="yes">{t('timesheetsHub.billableHours')}</SelectItem>
                                    <SelectItem value="no">Non-billable</SelectItem>
                                </SelectContent>
                            </Select>
                            <Button
                                disabled={busy || isLocked || !selectedIssue}
                                onClick={() =>
                                    postJson('/timesheets/entries', {
                                        issue_id: Number(selectedIssue),
                                        entry_date: entryDate,
                                        minutes: Number(minutes) || 60,
                                        is_billable: billable === 'yes',
                                        description,
                                    })
                                }
                            >
                                <Plus className="mr-1.5 h-4 w-4" />
                                {t('timesheetsHub.logEntry')}
                            </Button>
                        </div>
                        <div className="mt-3">
                            <Input
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                                placeholder="Work description (optional)"
                            />
                        </div>
                    </CardContent>
                </Card>

                <Card>
                    <CardContent className="pt-6">
                        {timesheet.entries.length === 0 ? (
                            <p className="text-sm text-[var(--text-muted)]">{t('timesheetsHub.empty')}</p>
                        ) : (
                            <div className="space-y-2">
                                {timesheet.entries.map((entry) => (
                                    <div
                                        key={entry.id}
                                        className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                    >
                                        <div className="space-y-0.5">
                                            <div className="font-medium">
                                                {entry.issue_key} · {entry.issue_summary}
                                            </div>
                                            <div className="text-xs text-[var(--text-muted)]">
                                                {entry.date} · {entry.project_name}
                                                {entry.description ? ` · ${entry.description}` : ''}
                                            </div>
                                        </div>
                                        <div className="flex items-center gap-2">
                                            <Badge variant={entry.is_billable ? 'default' : 'outline'}>
                                                {fmtHours(entry.minutes)}
                                            </Badge>
                                            <Badge variant="outline">{entry.approval_status}</Badge>
                                        </div>
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {timesheet.is_admin && timesheet.periods.length > 0 && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">Period Approvals & Locking</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-2">
                            {timesheet.periods.map((p) => (
                                <div
                                    key={p.id}
                                    className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                >
                                    <div>
                                        <span className="font-medium">
                                            {p.period_start} → {p.period_end}
                                        </span>{' '}
                                        · {fmtHours(p.total_minutes)}
                                    </div>
                                    <div className="flex items-center gap-2">
                                        <Badge variant="outline">{p.status}</Badge>
                                        {p.status === 'submitted' && (
                                            <>
                                                <Button
                                                    size="sm"
                                                    disabled={busy}
                                                    onClick={() =>
                                                        postJson(`/timesheets/${p.id}/review`, { decision: 'approved' })
                                                    }
                                                >
                                                    {t('timesheetsHub.approvePeriod')}
                                                </Button>
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={busy}
                                                    onClick={() =>
                                                        postJson(`/timesheets/${p.id}/review`, { decision: 'rejected' })
                                                    }
                                                >
                                                    {t('timesheetsHub.rejectPeriod')}
                                                </Button>
                                            </>
                                        )}
                                        {p.status === 'approved' && (
                                            <Button
                                                size="sm"
                                                variant="secondary"
                                                disabled={busy}
                                                onClick={() => postJson(`/timesheets/${p.id}/lock`, {})}
                                            >
                                                <Lock className="mr-1 h-3.5 w-3.5" />
                                                {t('timesheetsHub.lockPeriod')}
                                            </Button>
                                        )}
                                    </div>
                                </div>
                            ))}
                        </CardContent>
                    </Card>
                )}
            </div>
        </AppShell>
    );
}
