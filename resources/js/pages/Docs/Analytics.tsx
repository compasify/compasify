import { Head, Link, router } from '@inertiajs/react';
import {
    AlertTriangle,
    Archive,
    ArrowLeft,
    BadgeCheck,
    BarChart2,
    Clock,
    Eye,
    Layers,
    SearchX,
    Users,
} from 'lucide-react';
import { lazy, Suspense, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Skeleton } from '@/components/ui/skeleton';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { docsProjectName, docsRequest, docsSpaceUrl } from '@/lib/docsApi';
import type { DocsAnalyticsPayload } from '@/types/docs';
import { DocPageIcon } from '@/components/icons/DocsIcons';

const LazyAnalyticsCharts = lazy(() => import('@/components/docs/LazyAnalyticsCharts'));
const ALL_SPACES = '__all__';

function KpiCard({
    icon,
    label,
    value,
    testId,
}: {
    icon: React.ReactNode;
    label: string;
    value: string | number;
    testId: string;
}) {
    return (
        <Card data-testid={testId}>
            <CardContent className="flex items-center gap-3 p-4">
                <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                    {icon}
                </div>
                <div className="min-w-0">
                    <p className="truncate text-xs font-medium text-[var(--text-muted)]">{label}</p>
                    <p className="text-xl font-bold text-[var(--text-primary)]">{value}</p>
                </div>
            </CardContent>
        </Card>
    );
}

export default function DocsAnalytics(props: { docs?: DocsAnalyticsPayload } & Partial<DocsAnalyticsPayload>) {
    const payload = props.docs ?? props;
    const {
        space = null,
        spaces = [],
        rangeDays = 30,
        staleDays = 90,
        canManageGovernance = false,
        summary = { total_views: 0, unique_readers: 0, stale_pages_count: 0, zero_result_count: 0 },
        daily = [],
        topPages = [],
        zeroResultQueries = [],
        stalePages = [],
        retentionPolicy = null,
    } = payload;

    const { t, locale } = useTranslation();
    const [staleList, setStaleList] = useState(stalePages);
    const [busyPageId, setBusyPageId] = useState<number | null>(null);

    // Retention policy state
    const [retEnabled, setRetEnabled] = useState(Boolean(retentionPolicy?.is_enabled));
    const [retTrashDays, setRetTrashDays] = useState(
        retentionPolicy?.trash_retention_days ? String(retentionPolicy.trash_retention_days) : '',
    );
    const [retDraftDays, setRetDraftDays] = useState(
        retentionPolicy?.draft_retention_days ? String(retentionPolicy.draft_retention_days) : '',
    );
    const [retArchiveDays, setRetArchiveDays] = useState(
        retentionPolicy?.archive_stale_days ? String(retentionPolicy.archive_stale_days) : '',
    );
    const [savingRetention, setSavingRetention] = useState(false);

    // A search nobody could answer is a page waiting to be written.
    const writePage = async (title: string) => {
        const res = await docsRequest<{ url: string }>('POST', '/docs', {
            space_id: space?.id,
            space_key: space?.key,
            title,
        });
        if (!res.ok || !res.data) {
            toast.error(res.message ?? t('docs.errors.createFailed'));
            return;
        }
        router.visit(`${res.data.url}${res.data.url.includes('?') ? '&' : '?'}edit=1`);
    };

    useEffect(() => {
        setStaleList(stalePages);
    }, [stalePages]);

    useEffect(() => {
        setRetEnabled(Boolean(retentionPolicy?.is_enabled));
        setRetTrashDays(retentionPolicy?.trash_retention_days ? String(retentionPolicy.trash_retention_days) : '');
        setRetDraftDays(retentionPolicy?.draft_retention_days ? String(retentionPolicy.draft_retention_days) : '');
        setRetArchiveDays(retentionPolicy?.archive_stale_days ? String(retentionPolicy.archive_stale_days) : '');
    }, [retentionPolicy]);

    const selectedSpaceKey = space?.key ?? ALL_SPACES;

    const navigateAnalytics = (nextSpaceKey: string, nextDays: number) => {
        const base =
            nextSpaceKey !== ALL_SPACES
                ? `/docs/projects/${encodeURIComponent(nextSpaceKey)}/analytics`
                : '/docs/analytics';
        router.get(base, { days: nextDays }, { preserveScroll: true });
    };

    const handleArchiveStale = async (pageId: number) => {
        setBusyPageId(pageId);
        const res = await docsRequest('POST', `/docs/${pageId}/archive`, {});
        setBusyPageId(null);
        if (res.ok) {
            setStaleList((prev) => prev.filter((p) => p.id !== pageId));
            toast.success(t('docs.header.archivedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleVerifyStale = async (pageId: number) => {
        setBusyPageId(pageId);
        const res = await docsRequest('POST', `/docs/${pageId}/verify`, { ttl_days: 90 });
        setBusyPageId(null);
        if (res.ok) {
            setStaleList((prev) => prev.map((p) => (p.id === pageId ? { ...p, verification_status: 'verified' } : p)));
            toast.success(t('docs.verification.verifiedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleSaveRetention = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!space?.key || savingRetention) return;
        setSavingRetention(true);
        const parseDays = (v: string) => {
            const n = Number(v);
            return v.trim() && Number.isFinite(n) && n > 0 ? Math.floor(n) : null;
        };
        const res = await docsRequest('PUT', `/docs/projects/${encodeURIComponent(space.key)}/retention`, {
            is_enabled: retEnabled,
            trash_retention_days: parseDays(retTrashDays),
            draft_retention_days: parseDays(retDraftDays),
            archive_stale_days: parseDays(retArchiveDays),
        });
        setSavingRetention(false);
        if (res.ok) {
            toast.success(t('docs.retention.savedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    return (
        <AppShell>
            <Head title={t('docs.analytics.title')} />
            <div className="mx-auto w-full max-w-6xl space-y-6 px-4 py-6 sm:px-6" data-testid="docs-analytics-page">
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="space-y-1">
                        <Link
                            href={space ? docsSpaceUrl(space) : '/docs'}
                            className="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                        >
                            <ArrowLeft className="h-3.5 w-3.5" />
                            <span>{t('docs.analytics.backToDocs')}</span>
                        </Link>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                            <BarChart2 className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('docs.analytics.title')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-secondary)]">{t('docs.analytics.subtitle')}</p>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        {spaces.length > 0 && (
                            <Select value={selectedSpaceKey} onValueChange={(v) => navigateAnalytics(v, rangeDays)}>
                                <SelectTrigger className="h-9 w-48 text-xs" data-testid="analytics-space-select">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={ALL_SPACES}>{t('docs.analytics.allSpaces')}</SelectItem>
                                    {spaces.map((s) => (
                                        <SelectItem key={s.id} value={s.key}>
                                            {(s.icon_emoji ?? '📚') + ' ' + docsProjectName(s, t)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        <Select
                            value={String(rangeDays)}
                            onValueChange={(v) => navigateAnalytics(selectedSpaceKey, Number(v))}
                        >
                            <SelectTrigger className="h-9 w-36 text-xs" data-testid="analytics-range-select">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="7">{t('docs.analytics.range7d')}</SelectItem>
                                <SelectItem value="30">{t('docs.analytics.range30d')}</SelectItem>
                                <SelectItem value="90">{t('docs.analytics.range90d')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                </div>

                {/* KPI Strip */}
                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
                    <KpiCard
                        icon={<Eye className="h-5 w-5" />}
                        label={t('docs.analytics.kpiTotalViews')}
                        value={summary.total_views.toLocaleString()}
                        testId="analytics-kpi-views"
                    />
                    <KpiCard
                        icon={<Users className="h-5 w-5" />}
                        label={t('docs.analytics.kpiUniqueReaders')}
                        value={summary.unique_readers.toLocaleString()}
                        testId="analytics-kpi-readers"
                    />
                    <KpiCard
                        icon={<Clock className="h-5 w-5" />}
                        label={t('docs.analytics.kpiStalePages')}
                        value={staleList.length.toLocaleString()}
                        testId="analytics-kpi-stale"
                    />
                    <KpiCard
                        icon={<SearchX className="h-5 w-5" />}
                        label={t('docs.analytics.kpiZeroResults')}
                        value={summary.zero_result_count.toLocaleString()}
                        testId="analytics-kpi-zero-results"
                    />
                </div>

                <Tabs defaultValue="overview" className="w-full">
                    <TabsList>
                        <TabsTrigger value="overview" data-testid="analytics-tab-overview">
                            {t('docs.analytics.tabOverview')}
                        </TabsTrigger>
                        {canManageGovernance && (
                            <TabsTrigger value="zero-results" data-testid="analytics-tab-zero-results">
                                {t('docs.analytics.tabZeroResults')}
                            </TabsTrigger>
                        )}
                        <TabsTrigger value="stale" data-testid="analytics-tab-stale">
                            {t('docs.analytics.tabStale')}
                        </TabsTrigger>
                        {canManageGovernance && (
                            <TabsTrigger value="retention" data-testid="analytics-tab-retention">
                                {t('docs.analytics.tabRetention')}
                            </TabsTrigger>
                        )}
                    </TabsList>

                    <TabsContent value="overview" className="space-y-6">
                        <Card>
                            <CardHeader>
                                <CardTitle>{t('docs.analytics.chartTitle')}</CardTitle>
                            </CardHeader>
                            <CardContent>
                                <Suspense fallback={<Skeleton className="h-64 w-full" />}>
                                    <LazyAnalyticsCharts daily={daily} />
                                </Suspense>
                            </CardContent>
                        </Card>

                        <Card>
                            <CardHeader>
                                <CardTitle>{t('docs.analytics.topPagesTitle')}</CardTitle>
                            </CardHeader>
                            <CardContent>
                                {topPages.length === 0 ? (
                                    <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                                        {t('docs.analytics.noDataChart')}
                                    </p>
                                ) : (
                                    <div className="overflow-x-auto">
                                        <table className="w-full text-left text-xs">
                                            <thead className="border-b border-[var(--border-default)] text-[11px] font-semibold uppercase text-[var(--text-muted)]">
                                                <tr>
                                                    <th className="py-2 pr-3">{t('docs.analytics.colPage')}</th>
                                                    <th className="px-3 py-2 text-right">
                                                        {t('docs.analytics.colViews')}
                                                    </th>
                                                    <th className="px-3 py-2 text-right">
                                                        {t('docs.analytics.colUnique')}
                                                    </th>
                                                    <th className="py-2 pl-3 text-right">
                                                        {t('docs.analytics.colUpdated')}
                                                    </th>
                                                </tr>
                                            </thead>
                                            <tbody className="divide-y divide-[var(--border-subtle)]">
                                                {topPages.map((p) => (
                                                    <tr key={p.id} className="hover:bg-[var(--bg-hover)]/40">
                                                        <td className="py-2.5 pr-3">
                                                            <Link
                                                                href={p.url}
                                                                className="inline-flex items-center gap-2 font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)]"
                                                            >
                                                                <span>
                                                                    {p.icon_emoji ?? <DocPageIcon className="size-4" />}
                                                                </span>
                                                                <span>{p.title || t('docs.untitled')}</span>
                                                                {p.space_key && (
                                                                    <Badge
                                                                        variant="outline"
                                                                        className="font-mono text-[10px]"
                                                                    >
                                                                        {p.space_key}
                                                                    </Badge>
                                                                )}
                                                            </Link>
                                                        </td>
                                                        <td className="px-3 py-2.5 text-right font-semibold">
                                                            {p.views.toLocaleString()}
                                                        </td>
                                                        <td className="px-3 py-2.5 text-right text-[var(--text-secondary)]">
                                                            {p.unique_readers.toLocaleString()}
                                                        </td>
                                                        <td className="py-2.5 pl-3 text-right text-[var(--text-muted)]">
                                                            {new Date(p.updated_at).toLocaleDateString(
                                                                locale === 'vi' ? 'vi-VN' : 'en-US',
                                                            )}
                                                        </td>
                                                    </tr>
                                                ))}
                                            </tbody>
                                        </table>
                                    </div>
                                )}
                            </CardContent>
                        </Card>
                    </TabsContent>

                    {canManageGovernance && (
                        <TabsContent value="zero-results">
                            <Card>
                                <CardHeader>
                                    <CardTitle>{t('docs.analytics.zeroResultsTitle')}</CardTitle>
                                    <CardDescription>{t('docs.analytics.zeroResultsDesc')}</CardDescription>
                                </CardHeader>
                                <CardContent>
                                    {zeroResultQueries.length === 0 ? (
                                        <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                                            {t('docs.analytics.emptyZeroResults')}
                                        </p>
                                    ) : (
                                        <div className="overflow-x-auto">
                                            <table className="w-full text-left text-xs">
                                                <thead className="border-b border-[var(--border-default)] text-[11px] font-semibold uppercase text-[var(--text-muted)]">
                                                    <tr>
                                                        <th className="py-2 pr-3">{t('docs.analytics.colQuery')}</th>
                                                        <th className="px-3 py-2 text-right">
                                                            {t('docs.analytics.colCount')}
                                                        </th>
                                                        <th className="py-2 pl-3 text-right">
                                                            {t('docs.analytics.colLastSearched')}
                                                        </th>
                                                        <th className="py-2 pl-3" />
                                                    </tr>
                                                </thead>
                                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                                    {zeroResultQueries.map((item) => (
                                                        <tr
                                                            key={item.query_text}
                                                            className="hover:bg-[var(--bg-hover)]/40"
                                                        >
                                                            <td className="py-2.5 pr-3 font-mono text-[var(--text-primary)]">
                                                                {item.query_text}
                                                            </td>
                                                            <td className="px-3 py-2.5 text-right font-semibold">
                                                                {item.search_count}
                                                            </td>
                                                            <td className="py-2.5 pl-3 text-right text-[var(--text-muted)]">
                                                                {new Date(item.last_searched_at).toLocaleDateString(
                                                                    locale === 'vi' ? 'vi-VN' : 'en-US',
                                                                )}
                                                            </td>
                                                            <td className="py-2.5 pl-3 text-right">
                                                                <Button
                                                                    type="button"
                                                                    variant="outline"
                                                                    size="sm"
                                                                    className="h-7 px-2 text-xs"
                                                                    data-testid="write-missing-page"
                                                                    onClick={() => void writePage(item.query_text)}
                                                                >
                                                                    {t('docs.analytics.writePage')}
                                                                </Button>
                                                            </td>
                                                        </tr>
                                                    ))}
                                                </tbody>
                                            </table>
                                        </div>
                                    )}
                                </CardContent>
                            </Card>
                        </TabsContent>
                    )}

                    <TabsContent value="stale">
                        <Card>
                            <CardHeader>
                                <CardTitle>{t('docs.analytics.staleTitle', { days: staleDays })}</CardTitle>
                                <CardDescription>{t('docs.analytics.staleDesc')}</CardDescription>
                            </CardHeader>
                            <CardContent>
                                {staleList.length === 0 ? (
                                    <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                                        {t('docs.analytics.emptyStale')}
                                    </p>
                                ) : (
                                    <ul className="divide-y divide-[var(--border-subtle)]">
                                        {staleList.map((p) => (
                                            <li
                                                key={p.id}
                                                className="flex flex-wrap items-center justify-between gap-3 py-3 text-xs"
                                            >
                                                <div className="flex min-w-0 items-center gap-2.5">
                                                    <span className="text-lg leading-none">
                                                        {p.icon_emoji ?? <DocPageIcon className="size-4" />}
                                                    </span>
                                                    <div className="min-w-0 space-y-0.5">
                                                        <div className="flex flex-wrap items-center gap-1.5">
                                                            <Link
                                                                href={p.url}
                                                                className="truncate font-semibold text-[var(--text-primary)] hover:text-[var(--accent-fg)]"
                                                            >
                                                                {p.title || t('docs.untitled')}
                                                            </Link>
                                                            {p.space_key && (
                                                                <Badge
                                                                    variant="outline"
                                                                    className="font-mono text-[10px]"
                                                                >
                                                                    {p.space_key}
                                                                </Badge>
                                                            )}
                                                            <Badge variant="warning" className="text-[10px]">
                                                                <AlertTriangle className="h-2.5 w-2.5" />
                                                                {t('docs.analytics.daysStale', { days: p.days_stale })}
                                                            </Badge>
                                                            {p.verification_status === 'verified' && (
                                                                <Badge variant="success" className="text-[10px]">
                                                                    <BadgeCheck className="h-2.5 w-2.5" />
                                                                    {t('docs.verification.verifiedBadge')}
                                                                </Badge>
                                                            )}
                                                        </div>
                                                        <p className="text-[11px] text-[var(--text-muted)]">
                                                            {t('docs.updatedAt', {
                                                                date: new Date(p.updated_at).toLocaleDateString(
                                                                    locale === 'vi' ? 'vi-VN' : 'en-US',
                                                                ),
                                                            })}
                                                            {p.owner?.name ? ` · ${p.owner.name}` : ''}
                                                        </p>
                                                    </div>
                                                </div>
                                                <div className="flex items-center gap-1.5">
                                                    <Button asChild size="sm" variant="outline" className="h-7 text-xs">
                                                        <Link href={p.url}>{t('docs.analytics.actionOpen')}</Link>
                                                    </Button>
                                                    {canManageGovernance && (
                                                        <>
                                                            <Button
                                                                type="button"
                                                                size="sm"
                                                                variant="outline"
                                                                className="h-7 text-xs"
                                                                disabled={busyPageId === p.id}
                                                                onClick={() => void handleVerifyStale(p.id)}
                                                            >
                                                                <BadgeCheck className="h-3 w-3" />
                                                                {t('docs.analytics.actionVerify')}
                                                            </Button>
                                                            <Button
                                                                type="button"
                                                                size="sm"
                                                                variant="ghost"
                                                                className="h-7 text-xs"
                                                                disabled={busyPageId === p.id}
                                                                onClick={() => void handleArchiveStale(p.id)}
                                                            >
                                                                <Archive className="h-3 w-3" />
                                                                {t('docs.analytics.actionArchive')}
                                                            </Button>
                                                        </>
                                                    )}
                                                </div>
                                            </li>
                                        ))}
                                    </ul>
                                )}
                            </CardContent>
                        </Card>
                    </TabsContent>

                    {canManageGovernance && (
                        <TabsContent value="retention">
                            <Card>
                                <CardHeader>
                                    <CardTitle className="flex items-center gap-2">
                                        <Layers className="h-4 w-4 text-[var(--accent-fg)]" />
                                        <span>{t('docs.retention.title')}</span>
                                    </CardTitle>
                                    <CardDescription>{t('docs.retention.description')}</CardDescription>
                                </CardHeader>
                                <CardContent>
                                    {!space?.key ? (
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('docs.retention.selectSpaceHint')}
                                        </p>
                                    ) : (
                                        <form onSubmit={(e) => void handleSaveRetention(e)} className="space-y-4">
                                            <div className="flex items-center justify-between rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5">
                                                <span className="text-xs font-medium text-[var(--text-primary)]">
                                                    {t('docs.retention.enableLabel')}
                                                </span>
                                                <Switch checked={retEnabled} onCheckedChange={setRetEnabled} />
                                            </div>
                                            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                                                <div className="space-y-1">
                                                    <Label htmlFor="analytics-ret-trash">
                                                        {t('docs.retention.trashDaysLabel')}
                                                    </Label>
                                                    <Input
                                                        id="analytics-ret-trash"
                                                        type="number"
                                                        min={1}
                                                        max={3650}
                                                        disabled={!retEnabled}
                                                        value={retTrashDays}
                                                        placeholder={t('docs.retention.daysPlaceholder')}
                                                        onChange={(e) => setRetTrashDays(e.target.value)}
                                                    />
                                                </div>
                                                <div className="space-y-1">
                                                    <Label htmlFor="analytics-ret-draft">
                                                        {t('docs.retention.draftDaysLabel')}
                                                    </Label>
                                                    <Input
                                                        id="analytics-ret-draft"
                                                        type="number"
                                                        min={1}
                                                        max={3650}
                                                        disabled={!retEnabled}
                                                        value={retDraftDays}
                                                        placeholder={t('docs.retention.daysPlaceholder')}
                                                        onChange={(e) => setRetDraftDays(e.target.value)}
                                                    />
                                                </div>
                                                <div className="space-y-1">
                                                    <Label htmlFor="analytics-ret-archive">
                                                        {t('docs.retention.archiveDaysLabel')}
                                                    </Label>
                                                    <Input
                                                        id="analytics-ret-archive"
                                                        type="number"
                                                        min={1}
                                                        max={3650}
                                                        disabled={!retEnabled}
                                                        value={retArchiveDays}
                                                        placeholder={t('docs.retention.daysPlaceholder')}
                                                        onChange={(e) => setRetArchiveDays(e.target.value)}
                                                    />
                                                </div>
                                            </div>
                                            <div className="flex justify-end">
                                                <Button type="submit" disabled={savingRetention}>
                                                    {t('docs.retention.savePolicy')}
                                                </Button>
                                            </div>
                                        </form>
                                    )}
                                </CardContent>
                            </Card>
                        </TabsContent>
                    )}
                </Tabs>
            </div>
        </AppShell>
    );
}
