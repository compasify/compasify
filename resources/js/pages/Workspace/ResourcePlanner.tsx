import { Head, router } from '@inertiajs/react';
import { ArrowRightLeft, Plus, Users } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

interface UtilizationRow {
    user_id: number;
    name: string;
    email: string;
    hard_booking_minutes: number;
    soft_booking_minutes: number;
    planned_booking_minutes: number;
    assigned_effort_minutes: number;
    logged_timesheet_minutes: number;
    utilization_pct: number;
    overallocated: boolean;
}

interface PlannerPayload {
    job_roles: { id: number; name: string; default_cost_rate_cents: number; default_bill_rate_cents: number }[];
    placeholders: {
        id: number;
        name: string;
        job_role_id: number | null;
        replaced_by_user_id: number | null;
        planned_booking_minutes: number;
    }[];
    bookings: {
        id: number;
        project_name: string;
        booking_type: string;
        allocation_mode: string;
        start_date: string;
        end_date: string;
        total_minutes: number;
    }[];
    utilization: UtilizationRow[];
    projects: { id: number; key: string; name: string }[];
    members: { id: number; name: string }[];
}

const fmtHours = (mins: number) => `${(mins / 60).toFixed(1)}h`;

export default function ResourcePlanner({
    organization,
    planner,
}: {
    organization: { id: number; name: string };
    planner: PlannerPayload;
}) {
    const { t } = useTranslation();
    const [placeholderName, setPlaceholderName] = useState('');
    const [bookingProject, setBookingProject] = useState(planner.projects[0] ? String(planner.projects[0].id) : '');
    const [bookingUser, setBookingUser] = useState(planner.members[0] ? String(planner.members[0].id) : '');
    const [bookingType, setBookingType] = useState('hard');
    const [bookingMinutes, setBookingMinutes] = useState('480');
    const [swapTargets, setSwapTargets] = useState<Record<number, string>>({});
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
                router.reload({ only: ['planner'] });
            }
        } finally {
            setBusy(false);
        }
    };

    const today = new Date().toISOString().slice(0, 10);

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('resourcePlannerHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                        <Users className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('resourcePlannerHub.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('resourcePlannerHub.subtitle')}</p>
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">{t('resourcePlannerHub.utilizationTitle')}</CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {planner.utilization.map((row) => (
                            <div
                                key={row.user_id}
                                className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-[var(--border-subtle)] p-3 text-sm"
                            >
                                <div>
                                    <div className="flex items-center gap-2 font-medium">
                                        <span>{row.name}</span>
                                        {row.overallocated && (
                                            <Badge variant="danger">{t('resourcePlannerHub.overallocated')}</Badge>
                                        )}
                                    </div>
                                    <div className="text-xs text-[var(--text-muted)]">{row.email}</div>
                                </div>
                                <div className="flex flex-wrap items-center gap-4 text-xs">
                                    <span>
                                        {t('resourcePlannerHub.plannedBookings')}:{' '}
                                        <strong>{fmtHours(row.planned_booking_minutes)}</strong>
                                    </span>
                                    <span>
                                        {t('resourcePlannerHub.assignedEffort')}:{' '}
                                        <strong>{fmtHours(row.assigned_effort_minutes)}</strong>
                                    </span>
                                    <span>
                                        {t('resourcePlannerHub.loggedTimesheets')}:{' '}
                                        <strong>{fmtHours(row.logged_timesheet_minutes)}</strong>
                                    </span>
                                    <Badge variant={row.utilization_pct > 100 ? 'danger' : 'outline'}>
                                        {row.utilization_pct}%
                                    </Badge>
                                </div>
                            </div>
                        ))}
                    </CardContent>
                </Card>

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('resourcePlannerHub.addBooking')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            <div className="grid gap-2 sm:grid-cols-2">
                                <Select value={bookingProject} onValueChange={setBookingProject}>
                                    <SelectTrigger>
                                        <SelectValue placeholder="Project" />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {planner.projects.map((p) => (
                                            <SelectItem key={p.id} value={String(p.id)}>
                                                {p.key} · {p.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Select value={bookingUser} onValueChange={setBookingUser}>
                                    <SelectTrigger>
                                        <SelectValue placeholder="Member" />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {planner.members.map((m) => (
                                            <SelectItem key={m.id} value={String(m.id)}>
                                                {m.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Select value={bookingType} onValueChange={setBookingType}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="hard">{t('resourcePlannerHub.hardBooking')}</SelectItem>
                                        <SelectItem value="soft">{t('resourcePlannerHub.softBooking')}</SelectItem>
                                    </SelectContent>
                                </Select>
                                <Input
                                    type="number"
                                    value={bookingMinutes}
                                    onChange={(e) => setBookingMinutes(e.target.value)}
                                    placeholder="Minutes"
                                />
                            </div>
                            <Button
                                disabled={busy || !bookingProject || !bookingUser}
                                onClick={() =>
                                    postJson('/resource-bookings', {
                                        project_id: Number(bookingProject),
                                        user_id: Number(bookingUser),
                                        booking_type: bookingType,
                                        allocation_mode: 'basic',
                                        start_date: today,
                                        end_date: today,
                                        total_minutes: Number(bookingMinutes) || 480,
                                    })
                                }
                            >
                                <Plus className="mr-1.5 h-4 w-4" />
                                {t('resourcePlannerHub.addBooking')}
                            </Button>
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('resourcePlannerHub.addPlaceholder')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            <div className="flex gap-2">
                                <Input
                                    value={placeholderName}
                                    onChange={(e) => setPlaceholderName(e.target.value)}
                                    placeholder="e.g. TBD Senior Designer"
                                />
                                <Button
                                    disabled={busy || !placeholderName.trim()}
                                    onClick={() => {
                                        void postJson('/placeholder-users', { name: placeholderName.trim() });
                                        setPlaceholderName('');
                                    }}
                                >
                                    <Plus className="mr-1.5 h-4 w-4" />
                                    {t('resourcePlannerHub.addPlaceholder')}
                                </Button>
                            </div>
                            <div className="space-y-2">
                                {planner.placeholders.map((ph) => (
                                    <div
                                        key={ph.id}
                                        className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] p-2 text-sm"
                                    >
                                        <span>
                                            {ph.name} ({fmtHours(ph.planned_booking_minutes)})
                                        </span>
                                        {ph.replaced_by_user_id ? (
                                            <Badge variant="outline">Swapped</Badge>
                                        ) : (
                                            <div className="flex items-center gap-2">
                                                <Select
                                                    value={swapTargets[ph.id] ?? ''}
                                                    onValueChange={(v) =>
                                                        setSwapTargets((prev) => ({ ...prev, [ph.id]: v }))
                                                    }
                                                >
                                                    <SelectTrigger className="w-36">
                                                        <SelectValue placeholder="Select user" />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {planner.members.map((m) => (
                                                            <SelectItem key={m.id} value={String(m.id)}>
                                                                {m.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={busy || !swapTargets[ph.id]}
                                                    onClick={() =>
                                                        postJson(`/placeholder-users/${ph.id}/swap`, {
                                                            user_id: Number(swapTargets[ph.id]),
                                                        })
                                                    }
                                                >
                                                    <ArrowRightLeft className="mr-1 h-3.5 w-3.5" />
                                                    {t('resourcePlannerHub.swapPlaceholder')}
                                                </Button>
                                            </div>
                                        )}
                                    </div>
                                ))}
                            </div>
                        </CardContent>
                    </Card>
                </div>
            </div>
        </AppShell>
    );
}
