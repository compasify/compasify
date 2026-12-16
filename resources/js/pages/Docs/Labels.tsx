import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, BadgeCheck, FileText, Search, Tag } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { Badge } from '@/components/ui/badge';
import { Card } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { docsRequest } from '@/lib/docsApi';
import type { CqlSearchHit, DocsLabelDirectoryItem, DocsLabelsPayload, PageLabelDto } from '@/types/docs';

const ALL_SPACES = '__all__';

export default function DocsLabels(props: { docs?: DocsLabelsPayload } & Partial<DocsLabelsPayload>) {
    const payload = props.docs ?? props;
    const labels = useMemo(() => payload.labels ?? [], [payload.labels]);
    const spaces = payload.spaces ?? [];
    const { t, locale } = useTranslation();

    const [filterQuery, setFilterQuery] = useState('');
    const [spaceKey, setSpaceKey] = useState<string>(payload.spaceKey ?? ALL_SPACES);
    const [selectedLabel, setSelectedLabel] = useState<PageLabelDto | null>(payload.selectedLabel ?? null);
    const [pages, setPages] = useState<CqlSearchHit[]>(payload.pages ?? []);
    const [loadingPages, setLoadingPages] = useState(false);

    useEffect(() => {
        setSpaceKey(payload.spaceKey ?? ALL_SPACES);
    }, [payload.spaceKey]);

    useEffect(() => {
        if (payload.pages) setPages(payload.pages);
    }, [payload.pages]);

    const visibleLabels = useMemo(() => {
        const q = filterQuery.trim().toLowerCase();
        if (!q) return labels;
        return labels.filter((l) => l.name.toLowerCase().includes(q));
    }, [filterQuery, labels]);

    const selectLabel = async (label: DocsLabelDirectoryItem) => {
        setSelectedLabel(label);
        setLoadingPages(true);
        const query = spaceKey !== ALL_SPACES ? `?space=${encodeURIComponent(spaceKey)}` : '';
        const res = await docsRequest<{ pages?: CqlSearchHit[]; items?: CqlSearchHit[] }>(
            'GET',
            `/docs/labels/${label.id}${query}`,
        );
        setLoadingPages(false);
        if (res.ok && res.data) {
            setPages(res.data.pages ?? res.data.items ?? []);
        } else {
            setPages([]);
        }
    };

    const handleSpaceChange = (nextSpace: string) => {
        setSpaceKey(nextSpace);
        const params: Record<string, string> = {};
        if (nextSpace !== ALL_SPACES) {
            params.space = nextSpace;
        }
        router.get('/docs/labels', params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
        if (selectedLabel) {
            const labelItem = labels.find((l) => l.id === selectedLabel.id);
            if (labelItem) {
                setLoadingPages(true);
                const query = nextSpace !== ALL_SPACES ? `?space=${encodeURIComponent(nextSpace)}` : '';
                void docsRequest<{ pages?: CqlSearchHit[]; items?: CqlSearchHit[] }>(
                    'GET',
                    `/docs/labels/${labelItem.id}${query}`,
                ).then((res) => {
                    setLoadingPages(false);
                    if (res.ok && res.data) setPages(res.data.pages ?? res.data.items ?? []);
                });
            }
        }
    };

    return (
        <AppShell>
            <Head title={t('docs.labelsDir.title')} />
            <div className="mx-auto w-full max-w-5xl space-y-6 px-4 py-6 sm:px-6" data-testid="docs-labels-page">
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="space-y-1">
                        <Link
                            href="/docs"
                            className="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                        >
                            <ArrowLeft className="h-3.5 w-3.5" />
                            <span>{t('docs.labelsDir.backToDocs')}</span>
                        </Link>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                            <Tag className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('docs.labelsDir.title')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-secondary)]">{t('docs.labelsDir.subtitle')}</p>
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        {spaces.length > 0 && (
                            <Select value={spaceKey} onValueChange={handleSpaceChange}>
                                <SelectTrigger className="h-9 w-44 text-xs" data-testid="labels-space-filter">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={ALL_SPACES}>{t('docs.labelsDir.allSpaces')}</SelectItem>
                                    {spaces.map((s) => (
                                        <SelectItem key={s.id} value={s.key}>
                                            {s.key} · {s.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        <div className="relative">
                            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                            <Input
                                value={filterQuery}
                                onChange={(e) => setFilterQuery(e.target.value)}
                                placeholder={t('docs.labelsDir.searchPlaceholder')}
                                className="h-9 w-56 pl-8 text-xs"
                                data-testid="labels-search-input"
                            />
                        </div>
                    </div>
                </div>

                {visibleLabels.length === 0 ? (
                    <EmptyState
                        variant="issues"
                        title={t('docs.labelsDir.emptyTitle')}
                        description={t('docs.labelsDir.emptyDesc')}
                    />
                ) : (
                    <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
                        <Card className="p-4 lg:col-span-1">
                            <div className="flex flex-wrap gap-2" data-testid="labels-directory-list">
                                {visibleLabels.map((label) => {
                                    const active = selectedLabel?.id === label.id;
                                    return (
                                        <button
                                            key={label.id}
                                            type="button"
                                            onClick={() => void selectLabel(label)}
                                            data-testid={`label-dir-item-${label.id}`}
                                            className={`inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-3 py-1 text-xs font-medium transition-colors ${
                                                active
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                                            }`}
                                        >
                                            <span
                                                className="h-2 w-2 rounded-full"
                                                style={{ backgroundColor: label.color ?? 'var(--text-muted)' }}
                                            />
                                            <span>{label.name}</span>
                                            <span className="rounded-full bg-[var(--bg-subtle)] px-1.5 py-0.2 text-[10px] text-[var(--text-muted)]">
                                                {label.page_count}
                                            </span>
                                        </button>
                                    );
                                })}
                            </div>
                        </Card>

                        <Card className="p-4 lg:col-span-2" data-testid="labels-pages-panel">
                            {!selectedLabel ? (
                                <p className="py-12 text-center text-sm text-[var(--text-muted)]">
                                    {t('docs.labelsDir.selectPrompt')}
                                </p>
                            ) : loadingPages ? (
                                <p className="py-12 text-center text-sm text-[var(--text-muted)]">
                                    {t('common.loading')}
                                </p>
                            ) : (
                                <div className="space-y-3">
                                    <div className="flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
                                        <div className="flex items-center gap-2">
                                            <span
                                                className="h-3 w-3 rounded-full"
                                                style={{ backgroundColor: selectedLabel.color ?? 'var(--text-muted)' }}
                                            />
                                            <h2 className="text-base font-semibold text-[var(--text-primary)]">
                                                {selectedLabel.name}
                                            </h2>
                                        </div>
                                        <span className="text-xs text-[var(--text-muted)]">
                                            {t('docs.labelsDir.pagesCount', { count: pages.length })}
                                        </span>
                                    </div>

                                    {pages.length === 0 ? (
                                        <p className="py-8 text-center text-xs text-[var(--text-muted)]">
                                            {t('docs.labelsDir.noPagesForLabel')}
                                        </p>
                                    ) : (
                                        <ul className="divide-y divide-[var(--border-subtle)]">
                                            {pages.map((p) => (
                                                <li key={p.id} className="py-2.5">
                                                    <Link
                                                        href={p.url}
                                                        className="group flex items-center justify-between gap-3 rounded-md p-1.5 hover:bg-[var(--bg-hover)]"
                                                    >
                                                        <div className="flex min-w-0 items-center gap-2.5">
                                                            <span className="text-lg leading-none">
                                                                {p.icon_emoji ?? (
                                                                    <FileText className="h-4 w-4 text-[var(--text-muted)]" />
                                                                )}
                                                            </span>
                                                            <div className="min-w-0">
                                                                <div className="flex flex-wrap items-center gap-1.5">
                                                                    <span className="truncate text-sm font-medium text-[var(--text-primary)] group-hover:text-[var(--accent-fg)]">
                                                                        {p.title || t('docs.untitled')}
                                                                    </span>
                                                                    {p.space_key && (
                                                                        <Badge
                                                                            variant="outline"
                                                                            className="font-mono text-[10px]"
                                                                        >
                                                                            {p.space_key}
                                                                        </Badge>
                                                                    )}
                                                                    {p.verification_status === 'verified' && (
                                                                        <BadgeCheck className="h-3.5 w-3.5 text-[var(--status-done-fg)]" />
                                                                    )}
                                                                </div>
                                                                {p.updated_at && (
                                                                    <p className="text-[11px] text-[var(--text-muted)]">
                                                                        {t('docs.updatedAt', {
                                                                            date: new Date(
                                                                                p.updated_at,
                                                                            ).toLocaleDateString(
                                                                                locale === 'vi' ? 'vi-VN' : 'en-US',
                                                                            ),
                                                                        })}
                                                                    </p>
                                                                )}
                                                            </div>
                                                        </div>
                                                    </Link>
                                                </li>
                                            ))}
                                        </ul>
                                    )}
                                </div>
                            )}
                        </Card>
                    </div>
                )}
            </div>
        </AppShell>
    );
}
