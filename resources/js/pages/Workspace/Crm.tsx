import { Head, router } from '@inertiajs/react';
import { AlertTriangle, Briefcase, CheckCircle2, FileText, Flame, Plus } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

interface CrmStage {
    id: number;
    name: string;
    win_probability: number;
    rotting_days: number | null;
}

interface CrmDeal {
    id: number;
    stage_id: number;
    title: string;
    value_cents: number;
    weighted_value_cents: number;
    currency_code: string;
    status: string;
    customer_account_name: string | null;
    delivery_project_id: number | null;
    smart_doc_page_id: number | null;
    days_in_stage: number;
    is_rotting: boolean;
    activity_health: 'closed' | 'scheduled' | 'overdue' | 'missing';
}

interface CrmPayload {
    is_enabled: boolean;
    default_currency: string;
    stages: CrmStage[];
    deals: CrmDeal[];
    accounts: { id: number; name: string }[];
    summary: {
        open_value_cents: number;
        weighted_forecast_cents: number;
        won_value_cents: number;
        rotting_deals_count: number;
        missing_activity_count: number;
    };
}

const fmtMoney = (cents: number, currency: string) =>
    `${currency} ${(cents / 100).toLocaleString(undefined, { minimumFractionDigits: 0 })}`;

export default function Crm({
    organization,
    crm,
}: {
    organization: { id: number; name: string };
    crm: CrmPayload;
}) {
    const { t } = useTranslation();
    const [dealTitle, setDealTitle] = useState('');
    const [dealValue, setDealValue] = useState('500000');
    const [dealAccount, setDealAccount] = useState(crm.accounts[0] ? String(crm.accounts[0].id) : '');
    const [busy, setBusy] = useState(false);

    const requestJson = async (url: string, method: 'POST' | 'PATCH', body: Record<string, unknown>) => {
        setBusy(true);
        try {
            const res = await fetch(url, {
                method,
                headers: buildJsonHeaders(),
                body: JSON.stringify(body),
            });
            if (res.ok) {
                router.reload({ only: ['crm'] });
            }
        } finally {
            setBusy(false);
        }
    };

    if (!crm.is_enabled) {
        return (
            <AppShell>
                <Head title={`${organization.name} · ${t('crmHub.title')}`} />
                <Card className="mx-auto max-w-xl">
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2">
                            <Briefcase className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('crmHub.enableTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <p className="text-sm text-[var(--text-muted)]">{t('crmHub.enableDesc')}</p>
                        <Button
                            disabled={busy}
                            onClick={() =>
                                requestJson('/crm/settings', 'PATCH', {
                                    is_enabled: true,
                                    default_currency: crm.default_currency || 'USD',
                                })
                            }
                        >
                            {t('crmHub.enableButton')}
                        </Button>
                    </CardContent>
                </Card>
            </AppShell>
        );
    }

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('crmHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                        <Briefcase className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('crmHub.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('crmHub.subtitle')}</p>
                </div>

                <div className="grid gap-4 md:grid-cols-4">
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('crmHub.openPipeline')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">
                            {fmtMoney(crm.summary.open_value_cents, crm.default_currency)}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('crmHub.weightedForecast')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">
                            {fmtMoney(crm.summary.weighted_forecast_cents, crm.default_currency)}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">{t('crmHub.wonRevenue')}</CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">
                            {fmtMoney(crm.summary.won_value_cents, crm.default_currency)}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-xs text-[var(--text-muted)]">
                                {t('crmHub.rottingDeals')}
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="text-xl font-semibold">{crm.summary.rotting_deals_count}</CardContent>
                    </Card>
                </div>

                <Card>
                    <CardContent className="pt-6 grid gap-3 md:grid-cols-4">
                        <Input
                            value={dealTitle}
                            onChange={(e) => setDealTitle(e.target.value)}
                            placeholder={t('crmHub.dealTitlePlaceholder')}
                        />
                        <Input
                            type="number"
                            value={dealValue}
                            onChange={(e) => setDealValue(e.target.value)}
                            placeholder={t('crmHub.valueCentsPlaceholder')}
                        />
                        <Select value={dealAccount} onValueChange={setDealAccount}>
                            <SelectTrigger>
                                <SelectValue placeholder={t('crmHub.customerAccountPlaceholder')} />
                            </SelectTrigger>
                            <SelectContent>
                                {crm.accounts.map((a) => (
                                    <SelectItem key={a.id} value={String(a.id)}>
                                        {a.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        <Button
                            disabled={busy || !dealTitle.trim()}
                            onClick={() => {
                                requestJson('/crm/deals', 'POST', {
                                    title: dealTitle.trim(),
                                    value_cents: Number(dealValue) || 0,
                                    customer_account_id: dealAccount ? Number(dealAccount) : null,
                                });
                                setDealTitle('');
                            }}
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('crmHub.newDeal')}
                        </Button>
                    </CardContent>
                </Card>

                {/* Visual Multi-Stage Kanban Pipeline */}
                <div className="grid gap-4 md:grid-cols-5">
                    {crm.stages.map((stage) => {
                        const stageDeals = crm.deals.filter((d) => d.stage_id === stage.id);
                        const stageSum = stageDeals.reduce((acc, d) => acc + d.value_cents, 0);
                        return (
                            <div
                                key={stage.id}
                                className="rounded-lg border border-[var(--border-subtle)] bg-[var(--surface-subtle)] p-3 space-y-3"
                            >
                                <div className="flex items-center justify-between">
                                    <span className="text-sm font-semibold">{stage.name}</span>
                                    <Badge variant="outline">{stage.win_probability}%</Badge>
                                </div>
                                <div className="text-xs text-[var(--text-muted)]">
                                    {fmtMoney(stageSum, crm.default_currency)} · {stageDeals.length}
                                </div>
                                <div className="space-y-2">
                                    {stageDeals.map((deal) => (
                                        <Card
                                            key={deal.id}
                                            className={deal.is_rotting ? 'border-red-500/60' : undefined}
                                        >
                                            <CardContent className="p-3 space-y-2 text-xs">
                                                <div className="font-semibold text-sm">{deal.title}</div>
                                                {deal.customer_account_name && (
                                                    <div className="text-[var(--text-muted)]">
                                                        {deal.customer_account_name}
                                                    </div>
                                                )}
                                                <div className="font-medium">
                                                    {fmtMoney(deal.value_cents, deal.currency_code)}
                                                </div>
                                                <div className="flex flex-wrap gap-1">
                                                    <Badge variant={deal.status === 'won' ? 'default' : 'outline'}>
                                                        {deal.status}
                                                    </Badge>
                                                    {deal.is_rotting && (
                                                        <Badge variant="danger">
                                                            <Flame className="mr-1 h-3 w-3" />
                                                            {t('crmHub.rottingBadge', { days: deal.days_in_stage })}
                                                        </Badge>
                                                    )}
                                                    {deal.activity_health === 'missing' && (
                                                        <Badge variant="outline">
                                                            <AlertTriangle className="mr-1 h-3 w-3 text-amber-500" />
                                                            {t('crmHub.missingActivity')}
                                                        </Badge>
                                                    )}
                                                    {deal.activity_health === 'overdue' && (
                                                        <Badge variant="danger">{t('crmHub.overdueActivity')}</Badge>
                                                    )}
                                                </div>
                                                {deal.status === 'open' && (
                                                    <div className="flex flex-wrap gap-1 pt-1">
                                                        <Button
                                                            size="sm"
                                                            variant="outline"
                                                            disabled={busy}
                                                            onClick={() =>
                                                                requestJson(
                                                                    `/crm/deals/${deal.id}/smart-doc`,
                                                                    'POST',
                                                                    {},
                                                                )
                                                            }
                                                        >
                                                            <FileText className="mr-1 h-3 w-3" />
                                                            {t('crmHub.generateProposal')}
                                                        </Button>
                                                        <Button
                                                            size="sm"
                                                            disabled={busy}
                                                            onClick={() =>
                                                                requestJson(`/crm/deals/${deal.id}/win`, 'POST', {})
                                                            }
                                                        >
                                                            <CheckCircle2 className="mr-1 h-3 w-3" />
                                                            {t('crmHub.markWonHandoff')}
                                                        </Button>
                                                    </div>
                                                )}
                                            </CardContent>
                                        </Card>
                                    ))}
                                </div>
                            </div>
                        );
                    })}
                </div>
            </div>
        </AppShell>
    );
}
