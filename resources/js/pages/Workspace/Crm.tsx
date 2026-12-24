import { Head, Link, router } from '@inertiajs/react';
import { AlertTriangle, Briefcase, CheckCircle2, ExternalLink, Flame, Plus, SlidersHorizontal } from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { CrmDealDetailDialog } from '@/components/workspace-ops/CrmDealDetailDialog';
import { CrmSecondaryTabs } from '@/components/workspace-ops/CrmSecondaryTabs';
import { type CrmMutationFn, type CrmPayload, fmtMoney } from '@/components/workspace-ops/crmTypes';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { apiRequest } from '@/lib/http';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

export default function Crm({ organization, crm }: { organization: { id: number; name: string }; crm: CrmPayload }) {
    const { t } = useTranslation();
    const [activeTab, setActiveTab] = useState('pipeline');
    const [dealTitle, setDealTitle] = useState('');
    const [dealValue, setDealValue] = useState('500000');
    const [dealAccount, setDealAccount] = useState('none');
    const [dealBlueprint, setDealBlueprint] = useState('none');
    const [selectedDealId, setSelectedDealId] = useState<number | null>(null);
    const [busy, setBusy] = useState(false);

    const runMutation: CrmMutationFn = async (url, method, body, successMessage, onSuccess) => {
        setBusy(true);
        try {
            const res = await apiRequest(url, {
                method,
                body,
                fallbackError: t('errors.serverErrorTitle'),
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return false;
            }
            toast.success(successMessage);
            onSuccess?.();
            router.reload({ only: ['crm'] });
            return true;
        } finally {
            setBusy(false);
        }
    };

    const selectedDeal = useMemo(
        () => (selectedDealId ? (crm.deals.find((d) => d.id === selectedDealId) ?? null) : null),
        [crm.deals, selectedDealId],
    );

    if (!crm.is_enabled) {
        return (
            <AppShell>
                <Head title={`${organization.name} · ${t('crmHub.title')}`} />
                <div className="mx-auto max-w-xl space-y-4">
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                        <Briefcase className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('crmHub.title')}</span>
                    </h1>
                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('crmHub.enableTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            <p className="text-sm text-[var(--text-muted)]">{t('crmHub.enableDesc')}</p>
                            {crm.is_admin === false ? (
                                <p className="text-xs text-[var(--text-muted)]">{t('crmHub.adminOnlyNotice')}</p>
                            ) : (
                                <Button
                                    type="button"
                                    disabled={busy}
                                    onClick={() =>
                                        void runMutation(
                                            '/crm/settings',
                                            'PATCH',
                                            {
                                                is_enabled: true,
                                                default_currency: crm.default_currency || 'USD',
                                            },
                                            t('crmHub.settingsSavedToast'),
                                        )
                                    }
                                >
                                    {t('crmHub.enableButton')}
                                </Button>
                            )}
                        </CardContent>
                    </Card>
                </div>
            </AppShell>
        );
    }

    return (
        <AppShell>
            <Head title={`${organization.name} · ${t('crmHub.title')}`} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                        <Briefcase className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('crmHub.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('crmHub.subtitle')}</p>
                </div>

                {/* Summary KPI Strip */}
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

                <Tabs value={activeTab} onValueChange={setActiveTab}>
                    <TabsList className="flex flex-wrap">
                        <TabsTrigger value="pipeline">{t('crmHub.tabPipeline')}</TabsTrigger>
                        <TabsTrigger value="leads">{t('crmHub.tabLeads')}</TabsTrigger>
                        <TabsTrigger value="accounts">{t('crmHub.tabAccountsContacts')}</TabsTrigger>
                        <TabsTrigger value="products">{t('crmHub.tabProducts')}</TabsTrigger>
                        <TabsTrigger value="settings">{t('crmHub.tabSettings')}</TabsTrigger>
                    </TabsList>

                    <TabsContent value="pipeline" className="space-y-4">
                        {/* Create Deal */}
                        <Card>
                            <CardContent className="grid gap-3 pt-6 md:grid-cols-5">
                                <Input
                                    value={dealTitle}
                                    onChange={(e) => setDealTitle(e.target.value)}
                                    placeholder={t('crmHub.dealTitlePlaceholder')}
                                />
                                <Input
                                    type="number"
                                    min={0}
                                    value={dealValue}
                                    onChange={(e) => setDealValue(e.target.value)}
                                    placeholder={t('crmHub.valueCentsPlaceholder')}
                                />
                                <Select value={dealAccount} onValueChange={setDealAccount}>
                                    <SelectTrigger>
                                        <SelectValue placeholder={t('crmHub.customerAccountPlaceholder')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('common.none')}</SelectItem>
                                        {crm.accounts.map((a) => (
                                            <SelectItem key={a.id} value={String(a.id)}>
                                                {a.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Select value={dealBlueprint} onValueChange={setDealBlueprint}>
                                    <SelectTrigger>
                                        <SelectValue placeholder={t('blueprints.title')} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">{t('common.none')}</SelectItem>
                                        {crm.blueprints.map((bp) => (
                                            <SelectItem key={bp.id} value={String(bp.id)}>
                                                {bp.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Button
                                    type="button"
                                    disabled={busy || !dealTitle.trim()}
                                    onClick={() =>
                                        void runMutation(
                                            '/crm/deals',
                                            'POST',
                                            {
                                                title: dealTitle.trim(),
                                                value_cents: Number(dealValue) || 0,
                                                customer_account_id:
                                                    dealAccount !== 'none' ? Number(dealAccount) : null,
                                                delivery_blueprint_id:
                                                    dealBlueprint !== 'none' ? Number(dealBlueprint) : null,
                                                currency_code: crm.default_currency || 'USD',
                                            },
                                            t('crmHub.dealCreatedToast'),
                                            () => setDealTitle(''),
                                        )
                                    }
                                >
                                    <Plus className="h-4 w-4" />
                                    <span>{t('crmHub.newDeal')}</span>
                                </Button>
                            </CardContent>
                        </Card>

                        {/* Visual Multi-Stage Kanban Pipeline */}
                        <div className="grid gap-4 md:grid-cols-2 lg:grid-cols-3 xl:grid-cols-5">
                            {crm.stages.map((stage) => {
                                const stageDeals = crm.deals.filter((d) => d.stage_id === stage.id);
                                const stageSum = stageDeals.reduce((acc, d) => acc + d.value_cents, 0);
                                return (
                                    <div
                                        key={stage.id}
                                        className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3"
                                    >
                                        <div className="flex items-center justify-between">
                                            <span className="text-sm font-semibold text-[var(--text-primary)]">
                                                {stage.name}
                                            </span>
                                            <Badge variant="outline">{stage.win_probability}%</Badge>
                                        </div>
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {fmtMoney(stageSum, crm.default_currency)} · {stageDeals.length}
                                        </div>
                                        {stageDeals.length === 0 ? (
                                            <p className="rounded border border-dashed border-[var(--border-subtle)] p-3 text-center text-xs text-[var(--text-muted)]">
                                                {t('crmHub.emptyDeals')}
                                            </p>
                                        ) : (
                                            <div className="space-y-2">
                                                {stageDeals.map((deal) => (
                                                    <Card
                                                        key={deal.id}
                                                        className={deal.is_rotting ? 'border-red-500/60' : undefined}
                                                    >
                                                        <CardContent className="space-y-2 p-3 text-xs">
                                                            <div className="flex items-start justify-between gap-2">
                                                                <button
                                                                    type="button"
                                                                    onClick={() => setSelectedDealId(deal.id)}
                                                                    className="text-left text-sm font-semibold text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline cursor-pointer"
                                                                >
                                                                    {deal.title}
                                                                </button>
                                                                <Button
                                                                    type="button"
                                                                    size="icon"
                                                                    variant="ghost"
                                                                    className="h-6 w-6 shrink-0"
                                                                    aria-label={t('crmHub.dealDetailsTitle')}
                                                                    onClick={() => setSelectedDealId(deal.id)}
                                                                >
                                                                    <SlidersHorizontal className="h-3.5 w-3.5" />
                                                                </Button>
                                                            </div>
                                                            {deal.customer_account_name && (
                                                                <div className="text-[var(--text-muted)]">
                                                                    {deal.customer_account_name}
                                                                </div>
                                                            )}
                                                            <div className="font-medium text-[var(--text-primary)]">
                                                                {fmtMoney(deal.value_cents, deal.currency_code)}
                                                            </div>
                                                            <div className="flex flex-wrap gap-1">
                                                                <Badge
                                                                    variant={
                                                                        deal.status === 'won'
                                                                            ? 'success'
                                                                            : deal.status === 'lost'
                                                                              ? 'danger'
                                                                              : 'outline'
                                                                    }
                                                                >
                                                                    {deal.status}
                                                                </Badge>
                                                                {deal.is_rotting && (
                                                                    <Badge variant="danger">
                                                                        <Flame className="h-3 w-3" />
                                                                        <span>
                                                                            {t('crmHub.rottingBadge', {
                                                                                days: deal.days_in_stage,
                                                                            })}
                                                                        </span>
                                                                    </Badge>
                                                                )}
                                                                {deal.activity_health === 'missing' && (
                                                                    <Badge variant="outline">
                                                                        <AlertTriangle className="h-3 w-3 text-amber-500" />
                                                                        <span>{t('crmHub.missingActivity')}</span>
                                                                    </Badge>
                                                                )}
                                                                {deal.activity_health === 'overdue' && (
                                                                    <Badge variant="danger">
                                                                        {t('crmHub.overdueActivity')}
                                                                    </Badge>
                                                                )}
                                                            </div>

                                                            <Select
                                                                value={String(deal.stage_id)}
                                                                disabled={busy}
                                                                onValueChange={(sid) =>
                                                                    void runMutation(
                                                                        `/crm/deals/${deal.id}`,
                                                                        'PATCH',
                                                                        { stage_id: Number(sid) },
                                                                        t('crmHub.settingsSavedToast'),
                                                                    )
                                                                }
                                                            >
                                                                <SelectTrigger
                                                                    aria-label={t('crmHub.stageLabel')}
                                                                    className="h-7 text-[11px]"
                                                                >
                                                                    <SelectValue />
                                                                </SelectTrigger>
                                                                <SelectContent>
                                                                    {crm.stages.map((st) => (
                                                                        <SelectItem key={st.id} value={String(st.id)}>
                                                                            {st.name}
                                                                        </SelectItem>
                                                                    ))}
                                                                </SelectContent>
                                                            </Select>

                                                            {(deal.smart_doc_page_id || deal.delivery_project_id) && (
                                                                <div className="flex flex-wrap gap-2 pt-0.5">
                                                                    {deal.smart_doc_page_id && (
                                                                        <Link
                                                                            href={`/docs/${deal.smart_doc_page_id}`}
                                                                            className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                                                                        >
                                                                            <ExternalLink className="h-3 w-3" />
                                                                            <span>{t('crmHub.openProposalDoc')}</span>
                                                                        </Link>
                                                                    )}
                                                                    {deal.delivery_project_id && (
                                                                        <Link
                                                                            href={`/projects/${deal.delivery_project_id}/board`}
                                                                            className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                                                                        >
                                                                            <ExternalLink className="h-3 w-3" />
                                                                            <span>
                                                                                {t('crmHub.openDeliveryProject')}
                                                                            </span>
                                                                        </Link>
                                                                    )}
                                                                </div>
                                                            )}

                                                            {deal.status === 'open' && (
                                                                <div className="flex flex-wrap gap-1 pt-1">
                                                                    <Button
                                                                        type="button"
                                                                        size="sm"
                                                                        variant="outline"
                                                                        disabled={busy}
                                                                        onClick={() =>
                                                                            void runMutation(
                                                                                `/crm/deals/${deal.id}/smart-doc`,
                                                                                'POST',
                                                                                {},
                                                                                t('crmHub.smartDocCreatedToast'),
                                                                            )
                                                                        }
                                                                    >
                                                                        <DocsLineIcon className="h-3 w-3" />
                                                                        <span>{t('crmHub.generateProposal')}</span>
                                                                    </Button>
                                                                    <Button
                                                                        type="button"
                                                                        size="sm"
                                                                        disabled={busy}
                                                                        onClick={() =>
                                                                            void runMutation(
                                                                                `/crm/deals/${deal.id}/win`,
                                                                                'POST',
                                                                                {},
                                                                                t('crmHub.dealWonToast'),
                                                                            )
                                                                        }
                                                                    >
                                                                        <CheckCircle2 className="h-3 w-3" />
                                                                        <span>{t('crmHub.markWonHandoff')}</span>
                                                                    </Button>
                                                                </div>
                                                            )}
                                                        </CardContent>
                                                    </Card>
                                                ))}
                                            </div>
                                        )}
                                    </div>
                                );
                            })}
                        </div>
                    </TabsContent>

                    <CrmSecondaryTabs crm={crm} busy={busy} runMutation={runMutation} />
                </Tabs>
            </div>

            <CrmDealDetailDialog
                deal={selectedDeal}
                open={selectedDeal !== null}
                onOpenChange={(o) => !o && setSelectedDealId(null)}
                stages={crm.stages}
                products={crm.products}
                lineItems={crm.line_items ?? []}
                activities={crm.activities ?? []}
                blueprints={crm.blueprints ?? []}
                busy={busy}
                runMutation={runMutation}
            />
        </AppShell>
    );
}
