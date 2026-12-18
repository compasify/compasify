import { Head, router } from '@inertiajs/react';
import { Activity, AlertTriangle, CreditCard, DollarSign, Plus, TrendingUp, Wallet } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { apiRequest } from '@/lib/http';
import type { UserSummary } from '@/types/auth';
import type { Project, TeamDto } from '@/types/org';

interface BudgetItemDto {
    id: number;
    category: string;
    cost_class: string;
    description: string;
    quantity: number;
    unit_cost_cents: number;
    planned_cents: number;
    actual_cents: number;
}

interface BudgetRowDto {
    budget: {
        id: number;
        name: string;
        currency_code: string;
        budget_type: string;
        planned_labor_cents: number;
        planned_non_labor_cents: number;
    };
    items: BudgetItemDto[];
}

interface RateCardDto {
    id: number;
    resource: string;
    effective_from: string;
    minutes: number;
    points: number;
    hourly_cents: number | null;
    cost_rate_cents: number | null;
    bill_rate_cents: number | null;
    currency_code: string;
    job_role_id: number | null;
}

interface JobRoleDto {
    id: number;
    name: string;
    default_cost_rate_cents: number;
    default_bill_rate_cents: number;
    currency_code: string;
}

interface EvmMetrics {
    status: string;
    bac: number;
    pv: number;
    ev: number;
    ac: number;
    sv: number;
    cv: number;
    spi: number | null;
    cpi: number | null;
    eac: number | null;
    vac?: number | null;
    tcpi_bac?: number | null;
}

interface EvmDiagnostics {
    baseline_slot: number;
    status_date: string;
    leaf_count: number;
    baselined_count: number;
    unbaselined_count: number;
    priced_count: number;
    unpriced_count: number;
    excluded_summary_count: number;
}

interface FinancialsPayload {
    can_admin: boolean;
    summary: {
        currency_code: string;
        planned_labor_cents: number;
        planned_non_labor_cents: number;
        planned_total_cents: number;
        actual_labor_cost_cents: number;
        actual_billable_revenue_cents: number;
        actual_non_labor_cents: number;
        actual_total_cost_cents: number;
        gross_margin_cents: number;
        gross_margin_pct: number;
        burn_rate_pct: number;
        triggered_alerts: number[];
    };
    budgets: BudgetRowDto[];
    rate_cards?: RateCardDto[];
    job_roles?: JobRoleDto[];
    members?: UserSummary[];
    teams?: TeamDto[];
    evm?: {
        evm: EvmMetrics | null;
        diagnostics: EvmDiagnostics;
    } | null;
    monte_carlo: {
        open_tasks: number;
        p10_days: number;
        p50_days: number;
        p80_days: number;
        p90_days: number;
        drivers: { key: string; summary: string; spread_days: number }[];
    };
}

const fmtMoney = (cents: number, currency: string) =>
    `${currency} ${(cents / 100).toLocaleString(undefined, { minimumFractionDigits: 2 })}`;

const NONE_VALUE = '__none__';

export default function Financials({ project, financials }: { project: Project; financials: FinancialsPayload }) {
    const { t } = useTranslation();
    const {
        summary,
        budgets,
        rate_cards = [],
        job_roles = [],
        members = [],
        teams = [],
        evm,
        monte_carlo,
    } = financials;

    const [budgetName, setBudgetName] = useState('');
    const [plannedLabor, setPlannedLabor] = useState('100000');
    const [plannedNonLabor, setPlannedNonLabor] = useState('25000');
    const [budgetType, setBudgetType] = useState('time_and_materials');

    const [expenseBudgetId, setExpenseBudgetId] = useState<number | null>(null);
    const [itemCategory, setItemCategory] = useState('material');
    const [itemCostClass, setItemCostClass] = useState('opex');
    const [itemDesc, setItemDesc] = useState('');
    const [itemActualCents, setItemActualCents] = useState('0');

    const defaultResource = members[0] ? `member:${members[0].id}` : teams[0] ? `team:${teams[0].id}` : '';
    const [rateResource, setRateResource] = useState(defaultResource);

    useEffect(() => {
        setRateResource((prev) => {
            const stillValid =
                prev &&
                (members.some((m) => `member:${m.id}` === prev) || teams.some((tm) => `team:${tm.id}` === prev));
            return stillValid ? prev : defaultResource;
        });
    }, [defaultResource, members, teams]);
    const [rateEffectiveFrom, setRateEffectiveFrom] = useState(() => new Date().toISOString().slice(0, 10));
    const [rateJobRoleId, setRateJobRoleId] = useState(NONE_VALUE);
    const [rateCostCents, setRateCostCents] = useState('5000');
    const [rateBillCents, setRateBillCents] = useState('10000');

    const [busy, setBusy] = useState(false);

    const budgetTypeLabel = (bt: string) => {
        switch (bt) {
            case 'fixed_price':
                return t('financialsHub.typeFixedPrice');
            case 'capex':
                return t('financialsHub.typeCapex');
            case 'opex':
                return t('financialsHub.typeOpex');
            default:
                return t('financialsHub.typeTimeAndMaterials');
        }
    };

    const resolveResourceLabel = (resource: string) => {
        if (resource.startsWith('member:')) {
            const id = Number(resource.slice('member:'.length));
            const m = members.find((u) => u.id === id);
            return m ? `${m.name} (${m.email})` : resource;
        }
        if (resource.startsWith('team:')) {
            const id = Number(resource.slice('team:'.length));
            const tm = teams.find((x) => x.id === id);
            return tm ? `@${tm.handle} (${tm.name})` : resource;
        }
        return resource;
    };

    const handleCreateBudget = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!budgetName.trim() || busy) return;
        setBusy(true);
        const res = await apiRequest(`/projects/${project.id}/budgets`, {
            method: 'POST',
            body: {
                name: budgetName.trim(),
                budget_type: budgetType,
                planned_labor_cents: Number(plannedLabor) || 0,
                planned_non_labor_cents: Number(plannedNonLabor) || 0,
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setBudgetName('');
        toast.success(t('financialsHub.budgetCreatedToast'));
        router.reload({ only: ['financials'] });
    };

    const handleAddExpense = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!expenseBudgetId || !itemDesc.trim() || busy) return;
        setBusy(true);
        const res = await apiRequest(`/projects/${project.id}/budgets/${expenseBudgetId}/items`, {
            method: 'POST',
            body: {
                category: itemCategory,
                cost_class: itemCostClass,
                description: itemDesc.trim(),
                actual_cents: Math.max(0, Number.parseInt(itemActualCents, 10) || 0),
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setExpenseBudgetId(null);
        setItemDesc('');
        setItemActualCents('0');
        toast.success(t('financialsHub.expenseAddedToast'));
        router.reload({ only: ['financials'] });
    };

    const handleRoleChange = (value: string) => {
        setRateJobRoleId(value);
        if (value !== NONE_VALUE) {
            const role = job_roles.find((r) => String(r.id) === value);
            if (role) {
                setRateCostCents(String(role.default_cost_rate_cents));
                setRateBillCents(String(role.default_bill_rate_cents));
            }
        }
    };

    const handleUpsertRateCard = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!rateResource || !rateEffectiveFrom || busy) return;
        setBusy(true);
        const res = await apiRequest(`/projects/${project.id}/rate-cards`, {
            method: 'POST',
            body: {
                resource: rateResource,
                effective_from: rateEffectiveFrom,
                cost_rate_cents: Number.parseInt(rateCostCents, 10) || 0,
                bill_rate_cents: Number.parseInt(rateBillCents, 10) || 0,
                currency_code: summary.currency_code || 'USD',
                job_role_id: rateJobRoleId !== NONE_VALUE ? Number(rateJobRoleId) : null,
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        toast.success(t('financialsHub.rateCardSavedToast'));
        router.reload({ only: ['financials'] });
    };

    const evmData = evm?.evm ?? null;
    const evmDiag = evm?.diagnostics ?? null;

    return (
        <ProjectLayout project={project} tabs activeTab="financials">
            <Head title={`${project.key} · ${t('financialsHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-xl font-bold tracking-tight text-[var(--text-primary)]">
                        <DollarSign className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('financialsHub.title')}</span>
                    </h1>
                    <p className="text-xs text-[var(--text-muted)]">{t('financialsHub.subtitle')}</p>
                </div>

                {summary.triggered_alerts.length > 0 && (
                    <div className="flex items-center gap-2 rounded-md border border-red-500/40 bg-[var(--danger-bg)] px-4 py-2 text-sm text-[var(--danger-fg)]">
                        <AlertTriangle className="h-4 w-4 shrink-0" />
                        <span>
                            {t('financialsHub.burnAlertBanner', {
                                thresholds: summary.triggered_alerts.join(' / '),
                            })}
                        </span>
                    </div>
                )}

                <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('financialsHub.plannedBudget')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">
                            {fmtMoney(summary.planned_total_cents, summary.currency_code)}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('financialsHub.actualCost')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="flex items-center gap-2 text-xl font-semibold">
                            <span>{fmtMoney(summary.actual_total_cost_cents, summary.currency_code)}</span>
                            <Badge variant={summary.burn_rate_pct >= 90 ? 'danger' : 'outline'}>
                                {summary.burn_rate_pct}%
                            </Badge>
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('financialsHub.billableRevenue')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">
                            {fmtMoney(summary.actual_billable_revenue_cents, summary.currency_code)}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('financialsHub.grossMargin')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="flex items-center gap-2 text-xl font-semibold">
                            <span>{fmtMoney(summary.gross_margin_cents, summary.currency_code)}</span>
                            <Badge variant="outline">{summary.gross_margin_pct}%</Badge>
                        </CardContent>
                    </Card>
                </div>

                {financials.can_admin && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Wallet className="h-4 w-4" />
                                <span>{t('financialsHub.addBudget')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={(e) => void handleCreateBudget(e)} className="grid gap-3 md:grid-cols-5">
                                <Input
                                    value={budgetName}
                                    onChange={(e) => setBudgetName(e.target.value)}
                                    placeholder={t('financialsHub.budgetNamePlaceholder')}
                                    required
                                    data-testid="financials-budget-name"
                                />
                                <Select value={budgetType} onValueChange={setBudgetType}>
                                    <SelectTrigger>
                                        <SelectValue placeholder={t('financialsHub.budgetTypeLabel')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="time_and_materials">
                                            {t('financialsHub.typeTimeAndMaterials')}
                                        </SelectItem>
                                        <SelectItem value="fixed_price">{t('financialsHub.typeFixedPrice')}</SelectItem>
                                        <SelectItem value="capex">{t('financialsHub.typeCapex')}</SelectItem>
                                        <SelectItem value="opex">{t('financialsHub.typeOpex')}</SelectItem>
                                    </SelectContent>
                                </Select>
                                <Input
                                    type="number"
                                    min={0}
                                    value={plannedLabor}
                                    onChange={(e) => setPlannedLabor(e.target.value)}
                                    placeholder={t('financialsHub.plannedLaborPlaceholder')}
                                />
                                <Input
                                    type="number"
                                    min={0}
                                    value={plannedNonLabor}
                                    onChange={(e) => setPlannedNonLabor(e.target.value)}
                                    placeholder={t('financialsHub.plannedNonLaborPlaceholder')}
                                />
                                <Button
                                    type="submit"
                                    disabled={busy || !budgetName.trim()}
                                    data-testid="financials-create-budget"
                                >
                                    <Plus className="mr-1.5 h-4 w-4" />
                                    <span>{t('financialsHub.addBudget')}</span>
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                )}

                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">{t('financialsHub.budgetsListTitle')}</CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        {budgets.length === 0 ? (
                            <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                {t('financialsHub.emptyBudgets')}
                            </p>
                        ) : (
                            budgets.map(({ budget, items }) => (
                                <div
                                    key={budget.id}
                                    className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-4"
                                >
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="font-semibold text-sm text-[var(--text-primary)]">
                                                {budget.name}
                                            </span>
                                            <Badge variant="outline">{budgetTypeLabel(budget.budget_type)}</Badge>
                                        </div>
                                        <div className="flex flex-wrap items-center gap-3 text-xs text-[var(--text-secondary)]">
                                            <span>
                                                {t('financialsHub.plannedLaborPlaceholder')}:{' '}
                                                {fmtMoney(budget.planned_labor_cents, budget.currency_code)}
                                            </span>
                                            <span>
                                                {t('financialsHub.plannedNonLaborPlaceholder')}:{' '}
                                                {fmtMoney(budget.planned_non_labor_cents, budget.currency_code)}
                                            </span>
                                            {financials.can_admin && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={busy}
                                                    onClick={() => setExpenseBudgetId(budget.id)}
                                                    data-testid={`financials-add-expense-${budget.id}`}
                                                >
                                                    <Plus className="h-3.5 w-3.5" />
                                                    <span>{t('financialsHub.addExpense')}</span>
                                                </Button>
                                            )}
                                        </div>
                                    </div>
                                    {items.length > 0 && (
                                        <div className="space-y-1.5">
                                            {items.map((it) => (
                                                <div
                                                    key={it.id}
                                                    className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs"
                                                >
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <Badge variant="outline">{it.category}</Badge>
                                                        <Badge variant="default">{it.cost_class.toUpperCase()}</Badge>
                                                        <span className="text-[var(--text-primary)]">
                                                            {it.description}
                                                        </span>
                                                    </div>
                                                    <span className="font-mono font-medium text-[var(--text-primary)]">
                                                        {fmtMoney(it.actual_cents, budget.currency_code)}
                                                    </span>
                                                </div>
                                            ))}
                                        </div>
                                    )}
                                </div>
                            ))
                        )}
                    </CardContent>
                </Card>

                {financials.can_admin && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <CreditCard className="h-4 w-4" />
                                <span>{t('financialsHub.rateCardsTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            <form onSubmit={(e) => void handleUpsertRateCard(e)} className="grid gap-3 md:grid-cols-6">
                                <div className="space-y-1 md:col-span-2">
                                    <Label className="text-xs">{t('financialsHub.resourceLabel')}</Label>
                                    <Select value={rateResource} onValueChange={setRateResource}>
                                        <SelectTrigger>
                                            <SelectValue placeholder={t('common.selectPlaceholder')} />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {members.map((m) => (
                                                <SelectItem key={`member:${m.id}`} value={`member:${m.id}`}>
                                                    {m.name} ({m.email})
                                                </SelectItem>
                                            ))}
                                            {teams.map((tm) => (
                                                <SelectItem key={`team:${tm.id}`} value={`team:${tm.id}`}>
                                                    @{tm.handle} ({tm.name})
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('common.role')}</Label>
                                    <Select value={rateJobRoleId} onValueChange={handleRoleChange}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value={NONE_VALUE}>{t('common.none')}</SelectItem>
                                            {job_roles.map((r) => (
                                                <SelectItem key={r.id} value={String(r.id)}>
                                                    {r.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('financialsHub.effectiveFromLabel')}</Label>
                                    <Input
                                        type="date"
                                        value={rateEffectiveFrom}
                                        onChange={(e) => setRateEffectiveFrom(e.target.value)}
                                        required
                                    />
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('financialsHub.costRateCentsLabel')}</Label>
                                    <Input
                                        type="number"
                                        min={0}
                                        value={rateCostCents}
                                        onChange={(e) => setRateCostCents(e.target.value)}
                                    />
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('financialsHub.billRateCentsLabel')}</Label>
                                    <div className="flex gap-2">
                                        <Input
                                            type="number"
                                            min={0}
                                            value={rateBillCents}
                                            onChange={(e) => setRateBillCents(e.target.value)}
                                        />
                                        <Button type="submit" disabled={busy || !rateResource}>
                                            {t('financialsHub.addRateCard')}
                                        </Button>
                                    </div>
                                </div>
                            </form>

                            {rate_cards.length === 0 ? (
                                <p className="py-4 text-center text-sm text-[var(--text-muted)]">
                                    {t('financialsHub.emptyRateCards')}
                                </p>
                            ) : (
                                <div className="space-y-2">
                                    {rate_cards.map((rc) => {
                                        const role = rc.job_role_id
                                            ? job_roles.find((jr) => jr.id === rc.job_role_id)
                                            : undefined;
                                        return (
                                            <div
                                                key={rc.id}
                                                className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-xs"
                                            >
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <span className="font-medium text-[var(--text-primary)]">
                                                        {resolveResourceLabel(rc.resource)}
                                                    </span>
                                                    {role && <Badge variant="outline">{role.name}</Badge>}
                                                    <span className="text-[var(--text-muted)]">
                                                        {rc.effective_from}
                                                    </span>
                                                </div>
                                                <div className="flex items-center gap-3 font-mono">
                                                    <span>
                                                        {t('financialsHub.costRateCentsLabel')}:{' '}
                                                        {fmtMoney(
                                                            rc.cost_rate_cents ?? rc.hourly_cents ?? 0,
                                                            rc.currency_code,
                                                        )}
                                                    </span>
                                                    <span>
                                                        {t('financialsHub.billRateCentsLabel')}:{' '}
                                                        {fmtMoney(
                                                            rc.bill_rate_cents ?? rc.hourly_cents ?? 0,
                                                            rc.currency_code,
                                                        )}
                                                    </span>
                                                </div>
                                            </div>
                                        );
                                    })}
                                </div>
                            )}
                        </CardContent>
                    </Card>
                )}

                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Activity className="h-4 w-4" />
                            <span>{t('financialsHub.evmTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        {evmData ? (
                            <>
                                <div className="grid gap-3 sm:grid-cols-4 lg:grid-cols-7">
                                    <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 text-center">
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {t('financialsHub.evmBac')}
                                        </div>
                                        <div className="text-sm font-semibold">
                                            {fmtMoney(evmData.bac, summary.currency_code)}
                                        </div>
                                    </div>
                                    <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 text-center">
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {t('financialsHub.evmPv')}
                                        </div>
                                        <div className="text-sm font-semibold">
                                            {fmtMoney(evmData.pv, summary.currency_code)}
                                        </div>
                                    </div>
                                    <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 text-center">
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {t('financialsHub.evmEv')}
                                        </div>
                                        <div className="text-sm font-semibold">
                                            {fmtMoney(evmData.ev, summary.currency_code)}
                                        </div>
                                    </div>
                                    <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 text-center">
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {t('financialsHub.evmAc')}
                                        </div>
                                        <div className="text-sm font-semibold">
                                            {fmtMoney(evmData.ac, summary.currency_code)}
                                        </div>
                                    </div>
                                    <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 text-center">
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {t('financialsHub.evmSpi')}
                                        </div>
                                        <div className="text-sm font-semibold">
                                            {evmData.spi !== null ? evmData.spi.toFixed(2) : '—'}
                                        </div>
                                    </div>
                                    <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 text-center">
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {t('financialsHub.evmCpi')}
                                        </div>
                                        <div className="text-sm font-semibold">
                                            {evmData.cpi !== null ? evmData.cpi.toFixed(2) : '—'}
                                        </div>
                                    </div>
                                    <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 text-center">
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {t('financialsHub.evmEac')}
                                        </div>
                                        <div className="text-sm font-semibold">
                                            {evmData.eac !== null ? fmtMoney(evmData.eac, summary.currency_code) : '—'}
                                        </div>
                                    </div>
                                </div>
                            </>
                        ) : evmDiag ? (
                            <p className="text-sm text-[var(--text-muted)]">
                                {t('planning.exchange.noPricedBudget', {
                                    unpriced: evmDiag.unpriced_count,
                                    leaves: evmDiag.leaf_count,
                                })}
                            </p>
                        ) : (
                            <p className="text-sm text-[var(--text-muted)]">{t('planning.exchange.projectEvmHint')}</p>
                        )}
                        {evmDiag && (
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('planning.exchange.diagnosticsSummary', {
                                    leaves: evmDiag.leaf_count,
                                    baselined: evmDiag.baselined_count,
                                    unbaselined: evmDiag.unbaselined_count,
                                    priced: evmDiag.priced_count,
                                    unpriced: evmDiag.unpriced_count,
                                    summaries: evmDiag.excluded_summary_count,
                                })}
                            </p>
                        )}
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <TrendingUp className="h-4 w-4" />
                            <span>{t('financialsHub.monteCarloTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="grid gap-3 sm:grid-cols-4">
                            <div className="rounded-md border border-[var(--border-subtle)] p-3 text-center">
                                <div className="text-xs text-[var(--text-muted)]">P10</div>
                                <div className="text-lg font-semibold">{monte_carlo.p10_days}d</div>
                            </div>
                            <div className="rounded-md border border-[var(--border-subtle)] p-3 text-center">
                                <div className="text-xs text-[var(--text-muted)]">{t('financialsHub.p50Median')}</div>
                                <div className="text-lg font-semibold">{monte_carlo.p50_days}d</div>
                            </div>
                            <div className="rounded-md border border-[var(--border-subtle)] p-3 text-center">
                                <div className="text-xs text-[var(--text-muted)]">P80</div>
                                <div className="text-lg font-semibold">{monte_carlo.p80_days}d</div>
                            </div>
                            <div className="rounded-md border border-[var(--border-subtle)] p-3 text-center">
                                <div className="text-xs text-[var(--text-muted)]">P90</div>
                                <div className="text-lg font-semibold">{monte_carlo.p90_days}d</div>
                            </div>
                        </div>
                        {monte_carlo.drivers.length > 0 && (
                            <div className="space-y-1.5">
                                {monte_carlo.drivers.map((d) => (
                                    <div
                                        key={d.key}
                                        className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-1.5 text-xs"
                                    >
                                        <span>
                                            <strong>{d.key}</strong> · {d.summary}
                                        </span>
                                        <Badge variant="outline">±{d.spread_days}d</Badge>
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            </div>

            <Dialog open={expenseBudgetId !== null} onOpenChange={(o) => !o && setExpenseBudgetId(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('financialsHub.addExpense')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleAddExpense(e)} className="space-y-3">
                        <div className="grid grid-cols-2 gap-2">
                            <div className="space-y-1">
                                <Label>{t('financialsHub.itemCategoryLabel')}</Label>
                                <Select value={itemCategory} onValueChange={setItemCategory}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="labor">labor</SelectItem>
                                        <SelectItem value="material">material</SelectItem>
                                        <SelectItem value="fixed">fixed</SelectItem>
                                        <SelectItem value="unit">unit</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('financialsHub.itemCostClassLabel')}</Label>
                                <Select value={itemCostClass} onValueChange={setItemCostClass}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="opex">{t('financialsHub.typeOpex')}</SelectItem>
                                        <SelectItem value="capex">{t('financialsHub.typeCapex')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('financialsHub.itemDescPlaceholder')}</Label>
                            <Input value={itemDesc} onChange={(e) => setItemDesc(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('financialsHub.itemActualCentsPlaceholder')}</Label>
                            <Input
                                type="number"
                                min={0}
                                value={itemActualCents}
                                onChange={(e) => setItemActualCents(e.target.value)}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setExpenseBudgetId(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={busy || !itemDesc.trim()}>
                                {busy ? t('common.saving') : t('common.add')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
