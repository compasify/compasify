import { Head, router } from '@inertiajs/react';
import { AlertTriangle, DollarSign, Plus, TrendingUp } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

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
    budgets: {
        budget: {
            id: number;
            name: string;
            budget_type: string;
            planned_labor_cents: number;
            planned_non_labor_cents: number;
        };
        items: { id: number; category: string; cost_class: string; description: string; actual_cents: number }[];
    }[];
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

export default function Financials({
    project,
    financials,
}: {
    project: { id: number; key: string; name: string };
    financials: FinancialsPayload;
}) {
    const { t } = useTranslation();
    const [budgetName, setBudgetName] = useState('');
    const [plannedLabor, setPlannedLabor] = useState('100000');
    const [plannedNonLabor, setPlannedNonLabor] = useState('25000');
    const [budgetType, setBudgetType] = useState('time_and_materials');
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
                router.reload({ only: ['financials'] });
            }
        } finally {
            setBusy(false);
        }
    };

    const { summary, monte_carlo } = financials;

    return (
        <AppShell>
            <Head title={`${project.name} · ${t('financialsHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                        <DollarSign className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>
                            {project.key} · {t('financialsHub.title')}
                        </span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('financialsHub.subtitle')}</p>
                </div>

                {summary.triggered_alerts.length > 0 && (
                    <div className="flex items-center gap-2 rounded-md border border-red-500/40 bg-red-500/10 px-4 py-2 text-sm text-red-600 dark:text-red-400">
                        <AlertTriangle className="h-4 w-4" />
                        <span>
                            {t('financialsHub.burnAlertBanner', {
                                thresholds: summary.triggered_alerts.join(' / '),
                            })}
                        </span>
                    </div>
                )}

                <div className="grid gap-4 md:grid-cols-4">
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
                            <CardTitle className="text-base">{t('financialsHub.addBudget')}</CardTitle>
                        </CardHeader>
                        <CardContent className="grid gap-3 md:grid-cols-5">
                            <Input
                                value={budgetName}
                                onChange={(e) => setBudgetName(e.target.value)}
                                placeholder="Budget name"
                            />
                            <Select value={budgetType} onValueChange={setBudgetType}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="time_and_materials">Time & Materials</SelectItem>
                                    <SelectItem value="fixed_price">Fixed Price</SelectItem>
                                    <SelectItem value="capex">CAPEX</SelectItem>
                                    <SelectItem value="opex">OPEX</SelectItem>
                                </SelectContent>
                            </Select>
                            <Input
                                type="number"
                                value={plannedLabor}
                                onChange={(e) => setPlannedLabor(e.target.value)}
                                placeholder="Planned Labor (cents)"
                            />
                            <Input
                                type="number"
                                value={plannedNonLabor}
                                onChange={(e) => setPlannedNonLabor(e.target.value)}
                                placeholder="Planned Non-Labor (cents)"
                            />
                            <Button
                                disabled={busy || !budgetName.trim()}
                                onClick={() => {
                                    void postJson(`/projects/${project.id}/budgets`, {
                                        name: budgetName.trim(),
                                        budget_type: budgetType,
                                        planned_labor_cents: Number(plannedLabor) || 0,
                                        planned_non_labor_cents: Number(plannedNonLabor) || 0,
                                    });
                                    setBudgetName('');
                                }}
                            >
                                <Plus className="mr-1.5 h-4 w-4" />
                                {t('financialsHub.addBudget')}
                            </Button>
                        </CardContent>
                    </Card>
                )}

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
                                <div className="text-xs text-[var(--text-muted)]">P50 (Median)</div>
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
        </AppShell>
    );
}
