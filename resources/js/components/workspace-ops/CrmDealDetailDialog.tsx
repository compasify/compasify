import { Link } from '@inertiajs/react';
import { Check, CheckCircle2, ExternalLink, Plus, XCircle } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Separator } from '@/components/ui/separator';
import { useTranslation } from '@/i18n';
import {
    type CrmActivity,
    type CrmBlueprintOption,
    type CrmDeal,
    type CrmLineItem,
    type CrmMutationFn,
    type CrmProduct,
    type CrmStage,
    fmtMoney,
} from './crmTypes';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

export function CrmDealDetailDialog({
    deal,
    open,
    onOpenChange,
    stages,
    products,
    lineItems,
    activities,
    blueprints,
    busy,
    runMutation,
}: {
    deal: CrmDeal | null;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    stages: CrmStage[];
    products: CrmProduct[];
    lineItems: CrmLineItem[];
    activities: CrmActivity[];
    blueprints: CrmBlueprintOption[];
    busy: boolean;
    runMutation: CrmMutationFn;
}) {
    const { t } = useTranslation();

    const [lostReason, setLostReason] = useState('');
    const [winBlueprintId, setWinBlueprintId] = useState('none');
    const [winProjectKey, setWinProjectKey] = useState('');
    const [winProjectName, setWinProjectName] = useState('');

    // Line item form
    const [itemProductId, setItemProductId] = useState('none');
    const [itemDesc, setItemDesc] = useState('');
    const [itemQty, setItemQty] = useState('1');
    const [itemUnitPriceCents, setItemUnitPriceCents] = useState('0');
    const [itemDiscountPct, setItemDiscountPct] = useState('0');

    // Activity form
    const [actKind, setActKind] = useState('call');
    const [actSubject, setActSubject] = useState('');

    useEffect(() => {
        if (!deal) return;
        setLostReason('');
        setWinBlueprintId('none');
        setWinProjectKey('');
        setWinProjectName('');
    }, [deal?.id]);

    const dealLineItems = useMemo(
        () => (deal ? lineItems.filter((li) => li.deal_id === deal.id) : []),
        [deal, lineItems],
    );
    const dealActivities = useMemo(
        () => (deal ? activities.filter((a) => a.deal_id === deal.id) : []),
        [deal, activities],
    );

    if (!deal) return null;

    const handleProductSelect = (val: string) => {
        setItemProductId(val);
        if (val !== 'none') {
            const p = products.find((prod) => String(prod.id) === val);
            if (p) {
                if (!itemDesc.trim()) setItemDesc(p.name);
                setItemUnitPriceCents(String(p.unit_price_cents));
            }
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-2xl max-h-[88vh] overflow-y-auto">
                <DialogHeader>
                    <DialogTitle className="flex flex-wrap items-center gap-2">
                        <span>{t('crmHub.dealDetailsTitle')}:</span>
                        <span className="text-[var(--accent-fg)]">{deal.title}</span>
                        <Badge
                            variant={deal.status === 'won' ? 'success' : deal.status === 'lost' ? 'danger' : 'outline'}
                        >
                            {deal.status}
                        </Badge>
                    </DialogTitle>
                </DialogHeader>

                <div className="space-y-5 text-sm">
                    {/* Stage & Key Actions */}
                    <div className="grid gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 sm:grid-cols-2">
                        <div className="space-y-1">
                            <Label className="text-xs">{t('crmHub.stageLabel')}</Label>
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
                                <SelectTrigger className="h-8 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {stages.map((st) => (
                                        <SelectItem key={st.id} value={String(st.id)}>
                                            {st.name} ({st.win_probability}%)
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex flex-col justify-end gap-1 text-xs text-[var(--text-secondary)]">
                            <div>
                                {deal.customer_account_name && (
                                    <span className="font-medium text-[var(--text-primary)]">
                                        {deal.customer_account_name} ·{' '}
                                    </span>
                                )}
                                <strong className="text-[var(--text-primary)]">
                                    {fmtMoney(deal.value_cents, deal.currency_code)}
                                </strong>
                            </div>
                            <div className="flex flex-wrap gap-2">
                                {deal.smart_doc_page_id && (
                                    <Link
                                        href={`/docs/${deal.smart_doc_page_id}`}
                                        className="inline-flex items-center gap-1 font-medium text-[var(--accent-fg)] hover:underline"
                                    >
                                        <ExternalLink className="h-3 w-3" />
                                        <span>{t('crmHub.openProposalDoc')}</span>
                                    </Link>
                                )}
                                {deal.delivery_project_id && (
                                    <Link
                                        href={`/projects/${deal.delivery_project_id}/board`}
                                        className="inline-flex items-center gap-1 font-medium text-[var(--accent-fg)] hover:underline"
                                    >
                                        <ExternalLink className="h-3 w-3" />
                                        <span>{t('crmHub.openDeliveryProject')}</span>
                                    </Link>
                                )}
                            </div>
                        </div>
                    </div>

                    {/* Smart Doc & Win Handoff / Mark Lost */}
                    {deal.status === 'open' && (
                        <div className="space-y-3 rounded-lg border border-[var(--border-subtle)] p-3">
                            <div className="flex flex-wrap items-center gap-2">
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
                                    <DocsLineIcon className="h-3.5 w-3.5" />
                                    <span>{t('crmHub.generateProposal')}</span>
                                </Button>
                            </div>

                            <div className="grid gap-2 sm:grid-cols-4 items-end">
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('blueprints.title')}</Label>
                                    <Select value={winBlueprintId} onValueChange={setWinBlueprintId}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {blueprints.map((bp) => (
                                                <SelectItem key={bp.id} value={String(bp.id)}>
                                                    {bp.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('blueprints.projectKey')}</Label>
                                    <Input
                                        className="h-8 text-xs"
                                        value={winProjectKey}
                                        onChange={(e) => setWinProjectKey(e.target.value)}
                                        placeholder="DL1"
                                    />
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('blueprints.projectName')}</Label>
                                    <Input
                                        className="h-8 text-xs"
                                        value={winProjectName}
                                        onChange={(e) => setWinProjectName(e.target.value)}
                                        placeholder={deal.title}
                                    />
                                </div>
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={busy}
                                    onClick={() =>
                                        void runMutation(
                                            `/crm/deals/${deal.id}/win`,
                                            'POST',
                                            {
                                                blueprint_id: winBlueprintId !== 'none' ? Number(winBlueprintId) : null,
                                                project_key: winProjectKey.trim() || null,
                                                project_name: winProjectName.trim() || null,
                                            },
                                            t('crmHub.dealWonToast'),
                                        )
                                    }
                                >
                                    <CheckCircle2 className="h-3.5 w-3.5" />
                                    <span>{t('crmHub.markWonHandoff')}</span>
                                </Button>
                            </div>

                            <div className="flex flex-wrap items-center gap-2 pt-1">
                                <Input
                                    className="h-8 flex-1 min-w-48 text-xs"
                                    value={lostReason}
                                    onChange={(e) => setLostReason(e.target.value)}
                                    placeholder={t('crmHub.lostReasonLabel')}
                                />
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="destructive"
                                    disabled={busy}
                                    onClick={() =>
                                        void runMutation(
                                            `/crm/deals/${deal.id}`,
                                            'PATCH',
                                            { status: 'lost', lost_reason: lostReason.trim() || null },
                                            t('crmHub.markLost'),
                                            () => setLostReason(''),
                                        )
                                    }
                                >
                                    <XCircle className="h-3.5 w-3.5" />
                                    <span>{t('crmHub.markLost')}</span>
                                </Button>
                            </div>
                        </div>
                    )}

                    <Separator />

                    {/* Line Items */}
                    <div className="space-y-2.5">
                        <h3 className="text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {t('crmHub.lineItemsTitle')}
                        </h3>
                        {dealLineItems.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">{t('crmHub.emptyLineItems')}</p>
                        ) : (
                            <div className="space-y-1.5">
                                {dealLineItems.map((li) => (
                                    <div
                                        key={li.id}
                                        className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs"
                                    >
                                        <span>
                                            {li.description} ({li.quantity} ×{' '}
                                            {fmtMoney(li.unit_price_cents, deal.currency_code)}
                                            {li.discount_pct > 0 ? ` · -${li.discount_pct}%` : ''})
                                        </span>
                                        <span className="font-semibold">
                                            {fmtMoney(li.total_cents, deal.currency_code)}
                                        </span>
                                    </div>
                                ))}
                            </div>
                        )}
                        <div className="grid gap-2 sm:grid-cols-6">
                            <Select value={itemProductId} onValueChange={handleProductSelect}>
                                <SelectTrigger className="h-8 text-xs sm:col-span-2">
                                    <SelectValue placeholder={t('crmHub.productLabel')} />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="none">{t('common.none')}</SelectItem>
                                    {products.map((p) => (
                                        <SelectItem key={p.id} value={String(p.id)}>
                                            {p.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                            <Input
                                className="h-8 text-xs sm:col-span-2"
                                value={itemDesc}
                                onChange={(e) => setItemDesc(e.target.value)}
                                placeholder={t('crmHub.lineItemDescPlaceholder')}
                            />
                            <Input
                                type="number"
                                min={1}
                                className="h-8 text-xs"
                                value={itemQty}
                                onChange={(e) => setItemQty(e.target.value)}
                                placeholder={t('crmHub.quantityLabel')}
                            />
                            <Input
                                type="number"
                                min={0}
                                className="h-8 text-xs"
                                value={itemUnitPriceCents}
                                onChange={(e) => setItemUnitPriceCents(e.target.value)}
                                placeholder={t('crmHub.unitPriceLabel')}
                            />
                            <Input
                                type="number"
                                min={0}
                                max={100}
                                className="h-8 text-xs"
                                value={itemDiscountPct}
                                onChange={(e) => setItemDiscountPct(e.target.value)}
                                placeholder={t('crmHub.discountPctLabel')}
                            />
                            <Button
                                type="button"
                                size="sm"
                                className="sm:col-span-2"
                                disabled={busy || !itemDesc.trim()}
                                onClick={() =>
                                    void runMutation(
                                        `/crm/deals/${deal.id}/line-items`,
                                        'POST',
                                        {
                                            product_id: itemProductId !== 'none' ? Number(itemProductId) : null,
                                            description: itemDesc.trim(),
                                            quantity: Number(itemQty) || 1,
                                            unit_price_cents: Number(itemUnitPriceCents) || 0,
                                            discount_pct: Number(itemDiscountPct) || 0,
                                        },
                                        t('crmHub.addLineItem'),
                                        () => {
                                            setItemDesc('');
                                            setItemProductId('none');
                                        },
                                    )
                                }
                            >
                                <Plus className="h-3.5 w-3.5" />
                                <span>{t('crmHub.addLineItem')}</span>
                            </Button>
                        </div>
                    </div>

                    <Separator />

                    {/* Activities */}
                    <div className="space-y-2.5">
                        <h3 className="text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                            {t('crmHub.activitiesTitle')}
                        </h3>
                        {dealActivities.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">{t('crmHub.emptyActivities')}</p>
                        ) : (
                            <div className="space-y-1.5">
                                {dealActivities.map((act) => (
                                    <div
                                        key={act.id}
                                        className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs"
                                    >
                                        <div className="flex items-center gap-2">
                                            <Badge variant="outline">{act.kind}</Badge>
                                            <span className="font-medium text-[var(--text-primary)]">
                                                {act.subject}
                                            </span>
                                        </div>
                                        {act.completed_at ? (
                                            <Badge variant="success">{t('crmHub.completedBadge')}</Badge>
                                        ) : (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-7 text-[11px]"
                                                disabled={busy}
                                                onClick={() =>
                                                    void runMutation(
                                                        `/crm/activities/${act.id}/complete`,
                                                        'POST',
                                                        {},
                                                        t('crmHub.completedBadge'),
                                                    )
                                                }
                                            >
                                                <Check className="h-3 w-3" />
                                                <span>{t('crmHub.completeActivity')}</span>
                                            </Button>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                        <div className="flex flex-wrap gap-2">
                            <Select value={actKind} onValueChange={setActKind}>
                                <SelectTrigger className="h-8 w-32 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="call">call</SelectItem>
                                    <SelectItem value="meeting">meeting</SelectItem>
                                    <SelectItem value="demo">demo</SelectItem>
                                    <SelectItem value="email">email</SelectItem>
                                    <SelectItem value="follow_up">follow_up</SelectItem>
                                </SelectContent>
                            </Select>
                            <Input
                                className="h-8 flex-1 min-w-44 text-xs"
                                value={actSubject}
                                onChange={(e) => setActSubject(e.target.value)}
                                placeholder={t('crmHub.activitySubjectPlaceholder')}
                            />
                            <Button
                                type="button"
                                size="sm"
                                disabled={busy || !actSubject.trim()}
                                onClick={() =>
                                    void runMutation(
                                        '/crm/activities',
                                        'POST',
                                        {
                                            deal_id: deal.id,
                                            kind: actKind,
                                            subject: actSubject.trim(),
                                        },
                                        t('crmHub.activityCreatedToast'),
                                        () => setActSubject(''),
                                    )
                                }
                            >
                                <Plus className="h-3.5 w-3.5" />
                                <span>{t('crmHub.addActivity')}</span>
                            </Button>
                        </div>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}
