import { ArrowRight, Building2, Package, Plus, Settings, UserPlus, Users } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { TabsContent } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { type CrmMutationFn, type CrmPayload, fmtMoney } from './crmTypes';

export function CrmSecondaryTabs({
    crm,
    busy,
    runMutation,
}: {
    crm: CrmPayload;
    busy: boolean;
    runMutation: CrmMutationFn;
}) {
    const { t } = useTranslation();

    // Lead form
    const [leadTitle, setLeadTitle] = useState('');
    const [leadSource, setLeadSource] = useState('inbound');
    const [leadValueCents, setLeadValueCents] = useState('0');
    const [leadAccountId, setLeadAccountId] = useState('none');

    // Account form
    const [accName, setAccName] = useState('');
    const [accDomain, setAccDomain] = useState('');
    const [accTier, setAccTier] = useState('growth');
    const [accArrCents, setAccArrCents] = useState('0');

    // Contact form
    const [contactFirstName, setContactFirstName] = useState('');
    const [contactLastName, setContactLastName] = useState('');
    const [contactEmail, setContactEmail] = useState('');
    const [contactPhone, setContactPhone] = useState('');
    const [contactJobTitle, setContactJobTitle] = useState('');
    const [contactAccountId, setContactAccountId] = useState('none');

    // Product form
    const [prodName, setProdName] = useState('');
    const [prodSku, setProdSku] = useState('');
    const [prodPriceCents, setProdPriceCents] = useState('0');
    const [prodCycle, setProdCycle] = useState('one_time');
    const [prodBlueprintId, setProdBlueprintId] = useState('none');

    // Settings
    const [currency, setCurrency] = useState(crm.default_currency || 'USD');
    useEffect(() => {
        setCurrency(crm.default_currency || 'USD');
    }, [crm.default_currency]);

    return (
        <>
            {/* Leads Tab */}
            <TabsContent value="leads" className="space-y-4">
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <UserPlus className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('crmHub.newLead')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="grid gap-3 md:grid-cols-5">
                        <Input
                            className="md:col-span-2"
                            value={leadTitle}
                            onChange={(e) => setLeadTitle(e.target.value)}
                            placeholder={t('crmHub.leadTitleLabel')}
                        />
                        <Input
                            value={leadSource}
                            onChange={(e) => setLeadSource(e.target.value)}
                            placeholder={t('crmHub.leadSourceLabel')}
                        />
                        <Input
                            type="number"
                            min={0}
                            value={leadValueCents}
                            onChange={(e) => setLeadValueCents(e.target.value)}
                            placeholder={t('crmHub.expectedValueCentsLabel')}
                        />
                        <Select value={leadAccountId} onValueChange={setLeadAccountId}>
                            <SelectTrigger>
                                <SelectValue placeholder={t('crmHub.accountLabel')} />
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
                        <div className="md:col-span-5">
                            <Button
                                type="button"
                                disabled={busy || !leadTitle.trim()}
                                onClick={() =>
                                    void runMutation(
                                        '/crm/leads',
                                        'POST',
                                        {
                                            title: leadTitle.trim(),
                                            source: leadSource.trim() || 'inbound',
                                            expected_value_cents: Number(leadValueCents) || 0,
                                            customer_account_id:
                                                leadAccountId !== 'none' ? Number(leadAccountId) : null,
                                            currency_code: crm.default_currency || 'USD',
                                        },
                                        t('crmHub.leadCreatedToast'),
                                        () => {
                                            setLeadTitle('');
                                            setLeadValueCents('0');
                                        },
                                    )
                                }
                            >
                                <Plus className="h-4 w-4" />
                                <span>{t('crmHub.newLead')}</span>
                            </Button>
                        </div>
                    </CardContent>
                </Card>

                <Card>
                    <CardContent className="space-y-2 pt-6">
                        {crm.leads.length === 0 ? (
                            <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                {t('crmHub.emptyLeads')}
                            </p>
                        ) : (
                            crm.leads.map((lead) => (
                                <div
                                    key={lead.id}
                                    className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2.5 text-sm"
                                >
                                    <div className="space-y-0.5">
                                        <div className="font-medium text-[var(--text-primary)]">{lead.title}</div>
                                        <div className="text-xs text-[var(--text-muted)]">
                                            {lead.source} · {fmtMoney(lead.expected_value_cents, lead.currency_code)}
                                        </div>
                                    </div>
                                    <div className="flex items-center gap-2">
                                        <Badge variant={lead.converted_deal_id ? 'success' : 'outline'}>
                                            {lead.status}
                                        </Badge>
                                        {!lead.converted_deal_id && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() =>
                                                    void runMutation(
                                                        `/crm/leads/${lead.id}/convert`,
                                                        'POST',
                                                        {},
                                                        t('crmHub.leadConvertedToast'),
                                                    )
                                                }
                                            >
                                                <ArrowRight className="h-3.5 w-3.5" />
                                                <span>{t('crmHub.convertToDeal')}</span>
                                            </Button>
                                        )}
                                    </div>
                                </div>
                            ))
                        )}
                    </CardContent>
                </Card>
            </TabsContent>

            {/* Accounts & Contacts Tab */}
            <TabsContent value="accounts" className="grid gap-6 lg:grid-cols-2">
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Building2 className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('crmHub.newAccount')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="grid gap-2 sm:grid-cols-2">
                            <Input
                                value={accName}
                                onChange={(e) => setAccName(e.target.value)}
                                placeholder={t('crmHub.accountNameLabel')}
                            />
                            <Input
                                value={accDomain}
                                onChange={(e) => setAccDomain(e.target.value)}
                                placeholder={t('crmHub.accountDomainLabel')}
                            />
                            <Select value={accTier} onValueChange={setAccTier}>
                                <SelectTrigger>
                                    <SelectValue placeholder={t('crmHub.accountTierLabel')} />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="enterprise">enterprise</SelectItem>
                                    <SelectItem value="growth">growth</SelectItem>
                                    <SelectItem value="starter">starter</SelectItem>
                                    <SelectItem value="prospect">prospect</SelectItem>
                                </SelectContent>
                            </Select>
                            <Input
                                type="number"
                                min={0}
                                value={accArrCents}
                                onChange={(e) => setAccArrCents(e.target.value)}
                                placeholder={t('crmHub.accountArrCentsLabel')}
                            />
                        </div>
                        <Button
                            type="button"
                            size="sm"
                            disabled={busy || !accName.trim()}
                            onClick={() =>
                                void runMutation(
                                    '/customer-accounts',
                                    'POST',
                                    {
                                        name: accName.trim(),
                                        domain: accDomain.trim() || null,
                                        tier: accTier,
                                        arr_cents: Number(accArrCents) || 0,
                                        currency_code: crm.default_currency || 'USD',
                                    },
                                    t('crmHub.accountCreatedToast'),
                                    () => {
                                        setAccName('');
                                        setAccDomain('');
                                        setAccArrCents('0');
                                    },
                                )
                            }
                        >
                            <Plus className="h-4 w-4" />
                            <span>{t('crmHub.newAccount')}</span>
                        </Button>

                        <div className="space-y-2 pt-2">
                            {crm.accounts.length === 0 ? (
                                <p className="text-sm text-[var(--text-muted)]">{t('crmHub.emptyAccounts')}</p>
                            ) : (
                                crm.accounts.map((acc) => (
                                    <div
                                        key={acc.id}
                                        className="flex items-center justify-between rounded border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                    >
                                        <div>
                                            <div className="font-medium text-[var(--text-primary)]">{acc.name}</div>
                                            {acc.domain && (
                                                <div className="text-xs text-[var(--text-muted)]">{acc.domain}</div>
                                            )}
                                        </div>
                                        <div className="flex items-center gap-2">
                                            {acc.tier && <Badge variant="outline">{acc.tier}</Badge>}
                                            {typeof acc.arr_cents === 'number' && (
                                                <Badge variant="default">
                                                    {fmtMoney(acc.arr_cents, acc.currency_code || crm.default_currency)}
                                                </Badge>
                                            )}
                                        </div>
                                    </div>
                                ))
                            )}
                        </div>
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Users className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('crmHub.newContact')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="grid gap-2 sm:grid-cols-2">
                            <Input
                                value={contactFirstName}
                                onChange={(e) => setContactFirstName(e.target.value)}
                                placeholder={t('crmHub.firstNameLabel')}
                            />
                            <Input
                                value={contactLastName}
                                onChange={(e) => setContactLastName(e.target.value)}
                                placeholder={t('crmHub.lastNameLabel')}
                            />
                            <Input
                                type="email"
                                value={contactEmail}
                                onChange={(e) => setContactEmail(e.target.value)}
                                placeholder={t('crmHub.emailLabel')}
                            />
                            <Input
                                value={contactPhone}
                                onChange={(e) => setContactPhone(e.target.value)}
                                placeholder={t('crmHub.phoneLabel')}
                            />
                            <Input
                                value={contactJobTitle}
                                onChange={(e) => setContactJobTitle(e.target.value)}
                                placeholder={t('crmHub.jobTitleLabel')}
                            />
                            <Select value={contactAccountId} onValueChange={setContactAccountId}>
                                <SelectTrigger>
                                    <SelectValue placeholder={t('crmHub.accountLabel')} />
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
                        </div>
                        <Button
                            type="button"
                            size="sm"
                            disabled={busy || !contactFirstName.trim()}
                            onClick={() =>
                                void runMutation(
                                    '/crm/contacts',
                                    'POST',
                                    {
                                        customer_account_id:
                                            contactAccountId !== 'none' ? Number(contactAccountId) : null,
                                        first_name: contactFirstName.trim(),
                                        last_name: contactLastName.trim() || null,
                                        email: contactEmail.trim() || null,
                                        phone: contactPhone.trim() || null,
                                        job_title: contactJobTitle.trim() || null,
                                    },
                                    t('crmHub.contactCreatedToast'),
                                    () => {
                                        setContactFirstName('');
                                        setContactLastName('');
                                        setContactEmail('');
                                        setContactPhone('');
                                        setContactJobTitle('');
                                    },
                                )
                            }
                        >
                            <Plus className="h-4 w-4" />
                            <span>{t('crmHub.newContact')}</span>
                        </Button>

                        <div className="space-y-2 pt-2">
                            {crm.contacts.length === 0 ? (
                                <p className="text-sm text-[var(--text-muted)]">{t('crmHub.emptyContacts')}</p>
                            ) : (
                                crm.contacts.map((c) => (
                                    <div
                                        key={c.id}
                                        className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                    >
                                        <div>
                                            <div className="font-medium text-[var(--text-primary)]">
                                                {c.first_name} {c.last_name ?? ''}
                                            </div>
                                            <div className="text-xs text-[var(--text-muted)]">
                                                {[c.job_title, c.email, c.phone].filter(Boolean).join(' · ')}
                                            </div>
                                        </div>
                                    </div>
                                ))
                            )}
                        </div>
                    </CardContent>
                </Card>
            </TabsContent>

            {/* Products Tab */}
            <TabsContent value="products" className="space-y-4">
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Package className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('crmHub.newProduct')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="grid gap-3 md:grid-cols-5">
                        <Input
                            value={prodName}
                            onChange={(e) => setProdName(e.target.value)}
                            placeholder={t('crmHub.productNameLabel')}
                        />
                        <Input
                            value={prodSku}
                            onChange={(e) => setProdSku(e.target.value)}
                            placeholder={t('crmHub.skuLabel')}
                        />
                        <Input
                            type="number"
                            min={0}
                            value={prodPriceCents}
                            onChange={(e) => setProdPriceCents(e.target.value)}
                            placeholder={t('crmHub.unitPriceCentsLabel')}
                        />
                        <Select value={prodCycle} onValueChange={setProdCycle}>
                            <SelectTrigger>
                                <SelectValue placeholder={t('crmHub.billingCycleLabel')} />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="one_time">one_time</SelectItem>
                                <SelectItem value="monthly">monthly</SelectItem>
                                <SelectItem value="annual">annual</SelectItem>
                            </SelectContent>
                        </Select>
                        <Select value={prodBlueprintId} onValueChange={setProdBlueprintId}>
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
                        <div className="md:col-span-5">
                            <Button
                                type="button"
                                disabled={busy || !prodName.trim()}
                                onClick={() =>
                                    void runMutation(
                                        '/crm/products',
                                        'POST',
                                        {
                                            name: prodName.trim(),
                                            sku: prodSku.trim() || null,
                                            unit_price_cents: Number(prodPriceCents) || 0,
                                            currency_code: crm.default_currency || 'USD',
                                            billing_cycle: prodCycle,
                                            blueprint_id: prodBlueprintId !== 'none' ? Number(prodBlueprintId) : null,
                                        },
                                        t('crmHub.productCreatedToast'),
                                        () => {
                                            setProdName('');
                                            setProdSku('');
                                            setProdPriceCents('0');
                                        },
                                    )
                                }
                            >
                                <Plus className="h-4 w-4" />
                                <span>{t('crmHub.newProduct')}</span>
                            </Button>
                        </div>
                    </CardContent>
                </Card>

                <Card>
                    <CardContent className="space-y-2 pt-6">
                        {crm.products.length === 0 ? (
                            <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                {t('crmHub.emptyProducts')}
                            </p>
                        ) : (
                            crm.products.map((prod) => (
                                <div
                                    key={prod.id}
                                    className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                >
                                    <div>
                                        <div className="font-medium text-[var(--text-primary)]">{prod.name}</div>
                                        {prod.sku && (
                                            <div className="font-mono text-xs text-[var(--text-muted)]">{prod.sku}</div>
                                        )}
                                    </div>
                                    <div className="flex items-center gap-2">
                                        <Badge variant="outline">{prod.billing_cycle}</Badge>
                                        <Badge variant="default">
                                            {fmtMoney(prod.unit_price_cents, prod.currency_code)}
                                        </Badge>
                                    </div>
                                </div>
                            ))
                        )}
                    </CardContent>
                </Card>
            </TabsContent>

            {/* Settings Tab */}
            <TabsContent value="settings">
                <Card className="max-w-lg">
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Settings className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('crmHub.tabSettings')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="space-y-1.5">
                            <Label>{t('crmHub.currencyLabel')}</Label>
                            <Input
                                value={currency}
                                onChange={(e) => setCurrency(e.target.value.toUpperCase())}
                                maxLength={8}
                                disabled={busy || crm.is_admin === false}
                            />
                        </div>
                        {crm.is_admin === false ? (
                            <p className="text-xs text-[var(--text-muted)]">{t('crmHub.adminOnlyNotice')}</p>
                        ) : (
                            <div className="flex flex-wrap items-center gap-2">
                                <Button
                                    type="button"
                                    disabled={busy || !currency.trim()}
                                    onClick={() =>
                                        void runMutation(
                                            '/crm/settings',
                                            'PATCH',
                                            {
                                                is_enabled: true,
                                                default_currency: currency.trim() || 'USD',
                                            },
                                            t('crmHub.settingsSavedToast'),
                                        )
                                    }
                                >
                                    {t('common.save')}
                                </Button>
                                <Button
                                    type="button"
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() =>
                                        void runMutation(
                                            '/crm/settings',
                                            'PATCH',
                                            {
                                                is_enabled: false,
                                                default_currency: currency.trim() || 'USD',
                                            },
                                            t('crmHub.settingsSavedToast'),
                                        )
                                    }
                                >
                                    {t('crmHub.disableCrmButton')}
                                </Button>
                            </div>
                        )}
                    </CardContent>
                </Card>
            </TabsContent>
        </>
    );
}
