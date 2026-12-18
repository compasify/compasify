import { Head, router } from '@inertiajs/react';
import { ArrowRightLeft, Briefcase, Pencil, Plus, Trash2, Users } from 'lucide-react';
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
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { apiRequest } from '@/lib/http';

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

interface JobRoleRow {
    id: number;
    name: string;
    default_cost_rate_cents: number;
    default_bill_rate_cents: number;
    currency_code?: string;
}

interface PlaceholderRow {
    id: number;
    name: string;
    job_role_id: number | null;
    replaced_by_user_id: number | null;
    planned_booking_minutes: number;
}

interface BookingRow {
    id: number;
    project_id: number;
    project_name: string;
    user_id: number | null;
    placeholder_user_id: number | null;
    job_role_id: number | null;
    booking_type: string;
    allocation_mode: string;
    start_date: string;
    end_date: string;
    total_minutes: number;
    notes: string | null;
}

interface PlannerPayload {
    is_admin: boolean;
    job_roles: JobRoleRow[];
    placeholders: PlaceholderRow[];
    bookings: BookingRow[];
    utilization: UtilizationRow[];
    projects: { id: number; key: string; name: string }[];
    members: { id: number; name: string }[];
}

const fmtHours = (mins: number) => `${(mins / 60).toFixed(1)}h`;
const fmtRate = (cents: number) => `$${(cents / 100).toFixed(2)}`;

export default function ResourcePlanner({
    organization,
    planner,
}: {
    organization: { id: number; name: string };
    planner: PlannerPayload;
}) {
    const { t } = useTranslation();
    const today = useMemo(() => new Date().toISOString().slice(0, 10), []);

    // Job role form
    const [roleName, setRoleName] = useState('');
    const [roleCostCents, setRoleCostCents] = useState('0');
    const [roleBillCents, setRoleBillCents] = useState('0');

    // Placeholder form
    const [placeholderName, setPlaceholderName] = useState('');
    const [placeholderRoleId, setPlaceholderRoleId] = useState('none');
    const [swapTargets, setSwapTargets] = useState<Record<number, string>>({});

    // Booking create form
    const [bookingProject, setBookingProject] = useState(planner.projects[0] ? String(planner.projects[0].id) : '');
    const [bookingAssigneeKind, setBookingAssigneeKind] = useState<'member' | 'placeholder'>('member');
    const [bookingUser, setBookingUser] = useState(planner.members[0] ? String(planner.members[0].id) : '');
    const [bookingPlaceholder, setBookingPlaceholder] = useState('');
    const [bookingRoleId, setBookingRoleId] = useState('none');
    const [bookingType, setBookingType] = useState('hard');
    const [bookingStartDate, setBookingStartDate] = useState(today);
    const [bookingEndDate, setBookingEndDate] = useState(today);
    const [bookingMinutes, setBookingMinutes] = useState('480');
    const [bookingNotes, setBookingNotes] = useState('');

    // Edit & delete booking state
    const [editBooking, setEditBooking] = useState<BookingRow | null>(null);
    const [editType, setEditType] = useState('hard');
    const [editStartDate, setEditStartDate] = useState(today);
    const [editEndDate, setEditEndDate] = useState(today);
    const [editMinutes, setEditMinutes] = useState('480');
    const [editNotes, setEditNotes] = useState('');
    const [deleteTarget, setDeleteTarget] = useState<BookingRow | null>(null);

    const [busy, setBusy] = useState(false);

    const activePlaceholders = useMemo(
        () => planner.placeholders.filter((p) => !p.replaced_by_user_id),
        [planner.placeholders],
    );

    useEffect(() => {
        if (!bookingProject && planner.projects[0]) {
            setBookingProject(String(planner.projects[0].id));
        }
        if (!bookingUser && planner.members[0]) {
            setBookingUser(String(planner.members[0].id));
        }
        if (!bookingPlaceholder && activePlaceholders[0]) {
            setBookingPlaceholder(String(activePlaceholders[0].id));
        }
    }, [planner.projects, planner.members, activePlaceholders, bookingProject, bookingUser, bookingPlaceholder]);

    const membersMap = useMemo(() => new Map(planner.members.map((m) => [m.id, m.name])), [planner.members]);
    const placeholdersMap = useMemo(
        () => new Map(planner.placeholders.map((p) => [p.id, p.name])),
        [planner.placeholders],
    );
    const rolesMap = useMemo(() => new Map(planner.job_roles.map((r) => [r.id, r.name])), [planner.job_roles]);

    const runMutation = async (
        url: string,
        method: 'POST' | 'PATCH' | 'DELETE',
        body: unknown,
        successMsg: string,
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
            toast.success(successMsg);
            onSuccess?.();
            router.reload({ only: ['planner'] });
        } finally {
            setBusy(false);
        }
    };

    const openEditBooking = (b: BookingRow) => {
        setEditBooking(b);
        setEditType(b.booking_type || 'hard');
        setEditStartDate(b.start_date);
        setEditEndDate(b.end_date);
        setEditMinutes(String(b.total_minutes));
        setEditNotes(b.notes ?? '');
    };

    const bookingTargetValid = bookingAssigneeKind === 'member' ? Boolean(bookingUser) : Boolean(bookingPlaceholder);

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('resourcePlannerHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                        <Users className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('resourcePlannerHub.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('resourcePlannerHub.subtitle')}</p>
                </div>

                {!planner.is_admin && (
                    <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] px-4 py-2.5 text-sm text-[var(--text-secondary)]">
                        {t('resourcePlannerHub.adminOnlyNotice')}
                    </div>
                )}

                {/* Utilization Heatmap */}
                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">{t('resourcePlannerHub.utilizationTitle')}</CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {planner.utilization.length === 0 ? (
                            <p className="text-sm text-[var(--text-muted)]">{t('common.noResults')}</p>
                        ) : (
                            planner.utilization.map((row) => (
                                <div
                                    key={row.user_id}
                                    className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-[var(--border-subtle)] p-3 text-sm"
                                >
                                    <div>
                                        <div className="flex items-center gap-2 font-medium text-[var(--text-primary)]">
                                            <span>{row.name}</span>
                                            {row.overallocated && (
                                                <Badge variant="danger">{t('resourcePlannerHub.overallocated')}</Badge>
                                            )}
                                        </div>
                                        <div className="text-xs text-[var(--text-muted)]">{row.email}</div>
                                    </div>
                                    <div className="flex flex-wrap items-center gap-4 text-xs text-[var(--text-secondary)]">
                                        <span>
                                            {t('resourcePlannerHub.plannedBookings')}:{' '}
                                            <strong className="text-[var(--text-primary)]">
                                                {fmtHours(row.planned_booking_minutes)}
                                            </strong>
                                        </span>
                                        <span>
                                            {t('resourcePlannerHub.assignedEffort')}:{' '}
                                            <strong className="text-[var(--text-primary)]">
                                                {fmtHours(row.assigned_effort_minutes)}
                                            </strong>
                                        </span>
                                        <span>
                                            {t('resourcePlannerHub.loggedTimesheets')}:{' '}
                                            <strong className="text-[var(--text-primary)]">
                                                {fmtHours(row.logged_timesheet_minutes)}
                                            </strong>
                                        </span>
                                        <Badge variant={row.utilization_pct > 100 ? 'danger' : 'outline'}>
                                            {row.utilization_pct}%
                                        </Badge>
                                    </div>
                                </div>
                            ))
                        )}
                    </CardContent>
                </Card>

                {/* Bookings List + Create */}
                <div className="grid gap-6 lg:grid-cols-2">
                    {planner.is_admin && (
                        <Card>
                            <CardHeader>
                                <CardTitle className="text-base">{t('resourcePlannerHub.addBooking')}</CardTitle>
                            </CardHeader>
                            <CardContent className="space-y-3">
                                <div className="grid gap-2.5 sm:grid-cols-2">
                                    <div className="space-y-1">
                                        <Label className="text-xs">{t('resourcePlannerHub.projectLabel')}</Label>
                                        <Select value={bookingProject} onValueChange={setBookingProject}>
                                            <SelectTrigger>
                                                <SelectValue placeholder={t('resourcePlannerHub.projectLabel')} />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {planner.projects.map((p) => (
                                                    <SelectItem key={p.id} value={String(p.id)}>
                                                        {p.key} · {p.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                    <div className="space-y-1">
                                        <Label className="text-xs">{t('resourcePlannerHub.toggleBookingType')}</Label>
                                        <Select value={bookingType} onValueChange={setBookingType}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="hard">
                                                    {t('resourcePlannerHub.hardBooking')}
                                                </SelectItem>
                                                <SelectItem value="soft">
                                                    {t('resourcePlannerHub.softBooking')}
                                                </SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    <div className="space-y-1 sm:col-span-2">
                                        <div className="flex items-center justify-between">
                                            <Label className="text-xs">{t('resourcePlannerHub.memberLabel')}</Label>
                                            <div className="flex items-center gap-1">
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant={bookingAssigneeKind === 'member' ? 'secondary' : 'ghost'}
                                                    className="h-6 px-2 text-[11px]"
                                                    onClick={() => setBookingAssigneeKind('member')}
                                                >
                                                    {t('common.member')}
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant={
                                                        bookingAssigneeKind === 'placeholder' ? 'secondary' : 'ghost'
                                                    }
                                                    className="h-6 px-2 text-[11px]"
                                                    onClick={() => setBookingAssigneeKind('placeholder')}
                                                >
                                                    {t('resourcePlannerHub.addPlaceholder')}
                                                </Button>
                                            </div>
                                        </div>
                                        {bookingAssigneeKind === 'member' ? (
                                            <Select value={bookingUser} onValueChange={setBookingUser}>
                                                <SelectTrigger>
                                                    <SelectValue
                                                        placeholder={t('resourcePlannerHub.selectUserPlaceholder')}
                                                    />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {planner.members.map((m) => (
                                                        <SelectItem key={m.id} value={String(m.id)}>
                                                            {m.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        ) : (
                                            <Select value={bookingPlaceholder} onValueChange={setBookingPlaceholder}>
                                                <SelectTrigger>
                                                    <SelectValue placeholder={t('resourcePlannerHub.noPlaceholders')} />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {activePlaceholders.map((ph) => (
                                                        <SelectItem key={ph.id} value={String(ph.id)}>
                                                            {ph.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        )}
                                    </div>

                                    <div className="space-y-1">
                                        <Label className="text-xs">{t('resourcePlannerHub.startDateLabel')}</Label>
                                        <Input
                                            type="date"
                                            value={bookingStartDate}
                                            onChange={(e) => setBookingStartDate(e.target.value)}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label className="text-xs">{t('resourcePlannerHub.endDateLabel')}</Label>
                                        <Input
                                            type="date"
                                            value={bookingEndDate}
                                            onChange={(e) => setBookingEndDate(e.target.value)}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label className="text-xs">{t('resourcePlannerHub.minutesLabel')}</Label>
                                        <Input
                                            type="number"
                                            min={1}
                                            value={bookingMinutes}
                                            onChange={(e) => setBookingMinutes(e.target.value)}
                                            placeholder={t('resourcePlannerHub.minutesLabel')}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label className="text-xs">{t('common.role')}</Label>
                                        <Select value={bookingRoleId} onValueChange={setBookingRoleId}>
                                            <SelectTrigger>
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="none">{t('common.none')}</SelectItem>
                                                {planner.job_roles.map((r) => (
                                                    <SelectItem key={r.id} value={String(r.id)}>
                                                        {r.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('resourcePlannerHub.notesLabel')}</Label>
                                    <Input
                                        value={bookingNotes}
                                        onChange={(e) => setBookingNotes(e.target.value)}
                                        placeholder={t('resourcePlannerHub.notesLabel')}
                                    />
                                </div>
                                <Button
                                    type="button"
                                    disabled={busy || !bookingProject || !bookingTargetValid}
                                    onClick={() =>
                                        void runMutation(
                                            '/resource-bookings',
                                            'POST',
                                            {
                                                project_id: Number(bookingProject),
                                                user_id: bookingAssigneeKind === 'member' ? Number(bookingUser) : null,
                                                placeholder_user_id:
                                                    bookingAssigneeKind === 'placeholder'
                                                        ? Number(bookingPlaceholder)
                                                        : null,
                                                job_role_id: bookingRoleId !== 'none' ? Number(bookingRoleId) : null,
                                                booking_type: bookingType,
                                                allocation_mode: 'basic',
                                                start_date: bookingStartDate,
                                                end_date: bookingEndDate,
                                                total_minutes: Number(bookingMinutes) || 480,
                                                notes: bookingNotes.trim() || null,
                                            },
                                            t('resourcePlannerHub.bookingSavedToast'),
                                            () => setBookingNotes(''),
                                        )
                                    }
                                >
                                    <Plus className="h-4 w-4" />
                                    <span>{t('resourcePlannerHub.addBooking')}</span>
                                </Button>
                            </CardContent>
                        </Card>
                    )}

                    {/* Visible Bookings */}
                    <Card className={planner.is_admin ? '' : 'lg:col-span-2'}>
                        <CardHeader>
                            <CardTitle className="text-base">{t('resourcePlannerHub.bookingsTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-2">
                            {planner.bookings.length === 0 ? (
                                <p className="py-4 text-center text-sm text-[var(--text-muted)]">
                                    {t('resourcePlannerHub.noBookings')}
                                </p>
                            ) : (
                                planner.bookings.map((b) => {
                                    const assigneeName = b.user_id
                                        ? (membersMap.get(b.user_id) ?? `#${b.user_id}`)
                                        : b.placeholder_user_id
                                          ? (placeholdersMap.get(b.placeholder_user_id) ?? `#${b.placeholder_user_id}`)
                                          : t('common.none');
                                    const roleName = b.job_role_id ? rolesMap.get(b.job_role_id) : undefined;
                                    return (
                                        <div
                                            key={b.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                        >
                                            <div className="space-y-0.5">
                                                <div className="flex flex-wrap items-center gap-1.5 font-medium text-[var(--text-primary)]">
                                                    <span>{b.project_name}</span>
                                                    <span className="text-[var(--text-muted)]">·</span>
                                                    <span>{assigneeName}</span>
                                                    {roleName && <Badge variant="outline">{roleName}</Badge>}
                                                </div>
                                                <div className="text-xs text-[var(--text-muted)]">
                                                    {b.start_date} → {b.end_date} · {fmtHours(b.total_minutes)}
                                                    {b.notes ? ` · ${b.notes}` : ''}
                                                </div>
                                            </div>
                                            <div className="flex items-center gap-1.5">
                                                <Badge variant={b.booking_type === 'hard' ? 'primary' : 'outline'}>
                                                    {b.booking_type === 'hard'
                                                        ? t('resourcePlannerHub.hardBooking')
                                                        : t('resourcePlannerHub.softBooking')}
                                                </Badge>
                                                {planner.is_admin && (
                                                    <>
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            aria-label={t('common.edit')}
                                                            onClick={() => openEditBooking(b)}
                                                            className="h-7 w-7"
                                                        >
                                                            <Pencil className="h-3.5 w-3.5" />
                                                        </Button>
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            aria-label={t('common.delete')}
                                                            onClick={() => setDeleteTarget(b)}
                                                            className="h-7 w-7 text-[var(--danger-fg)]"
                                                        >
                                                            <Trash2 className="h-3.5 w-3.5" />
                                                        </Button>
                                                    </>
                                                )}
                                            </div>
                                        </div>
                                    );
                                })
                            )}
                        </CardContent>
                    </Card>
                </div>

                {/* Placeholders + Job Roles */}
                <div className="grid gap-6 lg:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('resourcePlannerHub.addPlaceholder')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {planner.is_admin && (
                                <div className="grid gap-2 sm:grid-cols-3">
                                    <Input
                                        className="sm:col-span-2"
                                        value={placeholderName}
                                        onChange={(e) => setPlaceholderName(e.target.value)}
                                        placeholder={t('resourcePlannerHub.placeholderInputPlaceholder')}
                                    />
                                    <Select value={placeholderRoleId} onValueChange={setPlaceholderRoleId}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {planner.job_roles.map((r) => (
                                                <SelectItem key={r.id} value={String(r.id)}>
                                                    {r.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                    <div className="sm:col-span-3">
                                        <Button
                                            type="button"
                                            size="sm"
                                            disabled={busy || !placeholderName.trim()}
                                            onClick={() =>
                                                void runMutation(
                                                    '/placeholder-users',
                                                    'POST',
                                                    {
                                                        name: placeholderName.trim(),
                                                        job_role_id:
                                                            placeholderRoleId !== 'none'
                                                                ? Number(placeholderRoleId)
                                                                : null,
                                                    },
                                                    t('resourcePlannerHub.placeholderCreatedToast'),
                                                    () => setPlaceholderName(''),
                                                )
                                            }
                                        >
                                            <Plus className="h-4 w-4" />
                                            <span>{t('resourcePlannerHub.addPlaceholder')}</span>
                                        </Button>
                                    </div>
                                </div>
                            )}

                            <div className="space-y-2">
                                {planner.placeholders.length === 0 ? (
                                    <p className="py-3 text-center text-sm text-[var(--text-muted)]">
                                        {t('resourcePlannerHub.noPlaceholders')}
                                    </p>
                                ) : (
                                    planner.placeholders.map((ph) => (
                                        <div
                                            key={ph.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] p-2 text-sm"
                                        >
                                            <div className="flex items-center gap-2">
                                                <span>
                                                    {ph.name} ({fmtHours(ph.planned_booking_minutes)})
                                                </span>
                                                {ph.job_role_id && rolesMap.get(ph.job_role_id) && (
                                                    <Badge variant="outline">{rolesMap.get(ph.job_role_id)}</Badge>
                                                )}
                                            </div>
                                            {ph.replaced_by_user_id ? (
                                                <Badge variant="success">{t('resourcePlannerHub.swappedBadge')}</Badge>
                                            ) : (
                                                planner.is_admin && (
                                                    <div className="flex items-center gap-2">
                                                        <Select
                                                            value={swapTargets[ph.id] ?? ''}
                                                            onValueChange={(v) =>
                                                                setSwapTargets((prev) => ({ ...prev, [ph.id]: v }))
                                                            }
                                                        >
                                                            <SelectTrigger className="w-36 h-8 text-xs">
                                                                <SelectValue
                                                                    placeholder={t(
                                                                        'resourcePlannerHub.selectUserPlaceholder',
                                                                    )}
                                                                />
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
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            disabled={busy || !swapTargets[ph.id]}
                                                            onClick={() =>
                                                                void runMutation(
                                                                    `/placeholder-users/${ph.id}/swap`,
                                                                    'POST',
                                                                    { user_id: Number(swapTargets[ph.id]) },
                                                                    t('resourcePlannerHub.placeholderSwappedToast'),
                                                                )
                                                            }
                                                        >
                                                            <ArrowRightLeft className="h-3.5 w-3.5" />
                                                            <span>{t('resourcePlannerHub.swapPlaceholder')}</span>
                                                        </Button>
                                                    </div>
                                                )
                                            )}
                                        </div>
                                    ))
                                )}
                            </div>
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Briefcase className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('resourcePlannerHub.jobRolesTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {planner.is_admin && (
                                <div className="grid gap-2 sm:grid-cols-4">
                                    <Input
                                        className="sm:col-span-2"
                                        value={roleName}
                                        onChange={(e) => setRoleName(e.target.value)}
                                        placeholder={t('resourcePlannerHub.roleNamePlaceholder')}
                                    />
                                    <Input
                                        type="number"
                                        min={0}
                                        value={roleCostCents}
                                        onChange={(e) => setRoleCostCents(e.target.value)}
                                        placeholder={t('resourcePlannerHub.costRateCents')}
                                    />
                                    <Input
                                        type="number"
                                        min={0}
                                        value={roleBillCents}
                                        onChange={(e) => setRoleBillCents(e.target.value)}
                                        placeholder={t('resourcePlannerHub.billRateCents')}
                                    />
                                    <div className="sm:col-span-4">
                                        <Button
                                            type="button"
                                            size="sm"
                                            disabled={busy || !roleName.trim()}
                                            onClick={() =>
                                                void runMutation(
                                                    '/job-roles',
                                                    'POST',
                                                    {
                                                        name: roleName.trim(),
                                                        default_cost_rate_cents: Number(roleCostCents) || 0,
                                                        default_bill_rate_cents: Number(roleBillCents) || 0,
                                                    },
                                                    t('resourcePlannerHub.roleCreatedToast'),
                                                    () => {
                                                        setRoleName('');
                                                        setRoleCostCents('0');
                                                        setRoleBillCents('0');
                                                    },
                                                )
                                            }
                                        >
                                            <Plus className="h-4 w-4" />
                                            <span>{t('resourcePlannerHub.addRole')}</span>
                                        </Button>
                                    </div>
                                </div>
                            )}

                            <div className="space-y-2">
                                {planner.job_roles.length === 0 ? (
                                    <p className="py-3 text-center text-sm text-[var(--text-muted)]">
                                        {t('resourcePlannerHub.noRoles')}
                                    </p>
                                ) : (
                                    planner.job_roles.map((role) => (
                                        <div
                                            key={role.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                        >
                                            <span className="font-medium text-[var(--text-primary)]">{role.name}</span>
                                            <div className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
                                                <span>
                                                    {t('resourcePlannerHub.costRateCents')}:{' '}
                                                    <strong className="text-[var(--text-primary)]">
                                                        {fmtRate(role.default_cost_rate_cents)}
                                                    </strong>
                                                </span>
                                                <span>
                                                    {t('resourcePlannerHub.billRateCents')}:{' '}
                                                    <strong className="text-[var(--text-primary)]">
                                                        {fmtRate(role.default_bill_rate_cents)}
                                                    </strong>
                                                </span>
                                            </div>
                                        </div>
                                    ))
                                )}
                            </div>
                        </CardContent>
                    </Card>
                </div>
            </div>

            <Dialog open={editBooking !== null} onOpenChange={(o) => !o && setEditBooking(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('common.edit')}</DialogTitle>
                    </DialogHeader>
                    <div className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('resourcePlannerHub.toggleBookingType')}</Label>
                            <Select value={editType} onValueChange={setEditType}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="hard">{t('resourcePlannerHub.hardBooking')}</SelectItem>
                                    <SelectItem value="soft">{t('resourcePlannerHub.softBooking')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('resourcePlannerHub.startDateLabel')}</Label>
                                <Input
                                    type="date"
                                    value={editStartDate}
                                    onChange={(e) => setEditStartDate(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('resourcePlannerHub.endDateLabel')}</Label>
                                <Input
                                    type="date"
                                    value={editEndDate}
                                    onChange={(e) => setEditEndDate(e.target.value)}
                                />
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('resourcePlannerHub.minutesLabel')}</Label>
                            <Input
                                type="number"
                                min={1}
                                value={editMinutes}
                                onChange={(e) => setEditMinutes(e.target.value)}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('resourcePlannerHub.notesLabel')}</Label>
                            <Input value={editNotes} onChange={(e) => setEditNotes(e.target.value)} />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setEditBooking(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="button"
                                disabled={busy}
                                onClick={() => {
                                    if (!editBooking) return;
                                    void runMutation(
                                        `/resource-bookings/${editBooking.id}`,
                                        'PATCH',
                                        {
                                            booking_type: editType,
                                            start_date: editStartDate,
                                            end_date: editEndDate,
                                            total_minutes: Number(editMinutes) || 0,
                                            notes: editNotes.trim() || null,
                                        },
                                        t('resourcePlannerHub.bookingSavedToast'),
                                        () => setEditBooking(null),
                                    );
                                }}
                            >
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <AlertDialog open={deleteTarget !== null} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('resourcePlannerHub.deleteBookingTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('resourcePlannerHub.deleteBookingDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={busy}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            disabled={busy}
                            onClick={() => {
                                if (!deleteTarget) return;
                                void runMutation(
                                    `/resource-bookings/${deleteTarget.id}`,
                                    'DELETE',
                                    undefined,
                                    t('common.delete'),
                                    () => setDeleteTarget(null),
                                );
                            }}
                        >
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </AppShell>
    );
}
