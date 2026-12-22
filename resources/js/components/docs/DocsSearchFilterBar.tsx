import { Link } from '@inertiajs/react';
import { BadgeCheck, Code2, FileText, Search, SlidersHorizontal, User, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { docsRequest, isUntitled } from '@/lib/docsApi';
import type { CqlSearchHit, PageLabelDto, PageSearchResponse, PageSpaceDto } from '@/types/docs';

const ANY = '__any__';

const CQL_SNIPPETS = [
    'space = ENG',
    'label IN ("rfc")',
    'creator = @me',
    'updated >= -30d',
    'text ~ ""',
    'verified = verified',
];

export function DocsSearchFilterBar({
    spaces = [],
    labels = [],
    defaultSpaceKey,
    autoFocus = false,
    onSearchExecuted,
}: {
    spaces?: PageSpaceDto[];
    labels?: PageLabelDto[];
    defaultSpaceKey?: string | null;
    autoFocus?: boolean;
    onSearchExecuted?: (hits: CqlSearchHit[] | null) => void;
}) {
    const { t, locale } = useTranslation();
    const [mode, setMode] = useState<'structured' | 'cql'>('structured');
    const [q, setQ] = useState('');
    const [cql, setCql] = useState(defaultSpaceKey ? `space = ${defaultSpaceKey} AND ` : '');
    const [spaceKey, setSpaceKey] = useState<string>(defaultSpaceKey ?? ANY);
    const [labelName, setLabelName] = useState<string>(ANY);
    const [authorFilter, setAuthorFilter] = useState<string>(ANY);
    const [updatedFilter, setUpdatedFilter] = useState<string>(ANY);
    const [statusFilter, setStatusFilter] = useState<string>(ANY);
    const [verifiedFilter, setVerifiedFilter] = useState<string>(ANY);
    const [accessFilter, setAccessFilter] = useState<string>(ANY);

    const [searching, setSearching] = useState(false);
    const [results, setResults] = useState<CqlSearchHit[] | null>(null);
    const [cqlError, setCqlError] = useState<{ message: string; position?: number | null } | null>(null);

    const [advanced, setAdvanced] = useState(false);
    const [knownLabels, setKnownLabels] = useState(labels);
    const searchNumber = useRef(0);

    const filtering =
        q.trim() !== '' ||
        [labelName, authorFilter, updatedFilter, statusFilter, verifiedFilter, accessFilter].some((v) => v !== ANY) ||
        spaceKey !== (defaultSpaceKey ?? ANY);

    const runSearch = async (e?: React.FormEvent) => {
        if (e) e.preventDefault();
        const number = ++searchNumber.current;
        setSearching(true);
        setCqlError(null);

        const params = new URLSearchParams();
        if (mode === 'cql') {
            if (cql.trim()) params.set('cql', cql.trim());
        } else {
            if (q.trim()) params.set('q', q.trim());
            if (spaceKey !== ANY) params.set('space', spaceKey);
            if (labelName !== ANY) params.set('label', labelName);
            if (authorFilter === 'me') params.set('author', '@me');
            if (updatedFilter !== ANY) params.set('updated_after', updatedFilter);
            if (statusFilter !== ANY) params.set('status', statusFilter);
            if (verifiedFilter !== ANY) params.set('verified', verifiedFilter);
            if (accessFilter !== ANY) params.set('access', accessFilter);
        }

        const res = await docsRequest<PageSearchResponse | CqlSearchHit[]>(
            'GET',
            `/docs/page-search?${params.toString()}`,
        );
        // A slower, older answer must not replace the one for what is typed now.
        if (number !== searchNumber.current) return;
        setSearching(false);

        if (res.status === 422 && res.data && !Array.isArray(res.data)) {
            setCqlError(
                res.data.cql_error ?? {
                    message: res.message ?? t('docs.searchFilter.cqlInvalidTitle'),
                },
            );
            setResults([]);
            return;
        }
        if (res.ok && res.data) {
            const hits = Array.isArray(res.data) ? res.data : (res.data.items ?? []);
            setResults(hits);
            onSearchExecuted?.(hits);
        }
    };

    // Plain search answers as you type; CQL waits for Enter because half a query is an error.
    const runSearchRef = useRef(runSearch);
    runSearchRef.current = runSearch;
    useEffect(() => {
        if (mode !== 'structured') return;
        if (!filtering) {
            searchNumber.current += 1;
            setSearching(false);
            setResults(null);
            return;
        }
        const timer = setTimeout(() => void runSearchRef.current(), 250);
        return () => clearTimeout(timer);
    }, [
        mode,
        filtering,
        q,
        spaceKey,
        labelName,
        authorFilter,
        updatedFilter,
        statusFilter,
        verifiedFilter,
        accessFilter,
    ]);

    useEffect(() => {
        if (labels.length > 0) return;
        void docsRequest<{ labels: PageLabelDto[] }>('GET', '/docs/labels').then((res) => {
            if (res.ok && res.data?.labels) setKnownLabels(res.data.labels);
        });
    }, [labels.length]);

    const chip = (active: boolean) =>
        `h-8 w-auto gap-1.5 rounded-full px-3 text-xs max-sm:h-11 ${
            active ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : ''
        }`;
    const toggleChip = (active: boolean) =>
        `inline-flex cursor-pointer items-center gap-1.5 rounded-full border ${chip(active)} ${
            active ? '' : 'border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
        }`;

    const handleClear = () => {
        setQ('');
        setCql(defaultSpaceKey ? `space = ${defaultSpaceKey} AND ` : '');
        setSpaceKey(defaultSpaceKey ?? ANY);
        setLabelName(ANY);
        setAuthorFilter(ANY);
        setUpdatedFilter(ANY);
        setStatusFilter(ANY);
        setVerifiedFilter(ANY);
        setAccessFilter(ANY);
        setResults(null);
        setCqlError(null);
        onSearchExecuted?.(null);
    };

    const appendSnippet = (snippet: string) => {
        setCql((prev) => {
            const trimmed = prev.trim();
            if (!trimmed) return snippet;
            if (trimmed.toUpperCase().endsWith('AND') || trimmed.toUpperCase().endsWith('OR')) {
                return `${trimmed} ${snippet}`;
            }
            return `${trimmed} AND ${snippet}`;
        });
    };

    const matchSourceLabel = (src?: CqlSearchHit['match_source']) => {
        if (src === 'title') return t('docs.searchFilter.matchTitle');
        if (src === 'comment') return t('docs.searchFilter.matchComment');
        if (src === 'attachment') return t('docs.searchFilter.matchAttachment');
        if (src === 'body') return t('docs.searchFilter.matchBody');
        return null;
    };

    return (
        <div className="space-y-2.5" data-testid="docs-search-filter-bar">
            <form onSubmit={(e) => void runSearch(e)} className="space-y-2.5">
                <div className="relative">
                    <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
                    {mode === 'cql' ? (
                        <Input
                            value={cql}
                            onChange={(e) => setCql(e.target.value)}
                            placeholder={t('docs.searchFilter.cqlPlaceholder')}
                            className="h-11 pl-9 font-mono text-xs"
                            data-testid="docs-cql-input"
                        />
                    ) : (
                        <Input
                            value={q}
                            autoFocus={autoFocus}
                            onChange={(e) => setQ(e.target.value)}
                            placeholder={t('docs.searchFilter.placeholder')}
                            aria-label={t('docs.searchFilter.placeholder')}
                            className="h-11 pl-9 text-sm"
                            data-testid="docs-structured-search-input"
                        />
                    )}
                </div>

                <div className="flex flex-wrap items-center gap-2">
                    {mode === 'structured' && (
                        <>
                            <button
                                type="button"
                                aria-pressed={authorFilter === 'me'}
                                onClick={() => setAuthorFilter(authorFilter === 'me' ? ANY : 'me')}
                                className={toggleChip(authorFilter === 'me')}
                                data-testid="filter-author-me"
                            >
                                <User className="h-3.5 w-3.5" />
                                {t('docs.searchFilter.authorMe')}
                            </button>
                            <Select value={updatedFilter} onValueChange={setUpdatedFilter}>
                                <SelectTrigger className={chip(updatedFilter !== ANY)}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={ANY}>{t('docs.searchFilter.updatedAny')}</SelectItem>
                                    <SelectItem value="-24h">{t('docs.searchFilter.updated24h')}</SelectItem>
                                    <SelectItem value="-7d">{t('docs.searchFilter.updated7d')}</SelectItem>
                                    <SelectItem value="-30d">{t('docs.searchFilter.updated30d')}</SelectItem>
                                    <SelectItem value="-90d">{t('docs.searchFilter.updated90d')}</SelectItem>
                                </SelectContent>
                            </Select>
                            {knownLabels.length > 0 && (
                                <Select value={labelName} onValueChange={setLabelName}>
                                    <SelectTrigger className={chip(labelName !== ANY)}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value={ANY}>{t('docs.searchFilter.labelAll')}</SelectItem>
                                        {knownLabels.map((l) => (
                                            <SelectItem key={l.id} value={l.name}>
                                                {l.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            )}
                            <button
                                type="button"
                                aria-pressed={verifiedFilter === 'verified'}
                                onClick={() => setVerifiedFilter(verifiedFilter === 'verified' ? ANY : 'verified')}
                                className={toggleChip(verifiedFilter === 'verified')}
                                data-testid="filter-verified"
                            >
                                <BadgeCheck className="h-3.5 w-3.5" />
                                {t('docs.verification.verifiedBadge')}
                            </button>
                        </>
                    )}
                    <button
                        type="button"
                        aria-expanded={advanced}
                        onClick={() => {
                            setAdvanced(!advanced);
                            setMode('structured');
                            setCqlError(null);
                        }}
                        className={toggleChip(advanced)}
                        data-testid="search-advanced-toggle"
                    >
                        <SlidersHorizontal className="h-3.5 w-3.5" />
                        {t('docs.searchFilter.advanced')}
                    </button>
                    {(filtering || results !== null || cqlError) && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={handleClear}
                            data-testid="docs-search-clear"
                        >
                            <X className="h-4 w-4" />
                            {t('docs.searchFilter.clearFilters')}
                        </Button>
                    )}
                    {searching && <span className="text-xs text-[var(--text-muted)]">{t('common.loading')}</span>}
                </div>

                {advanced && (
                    <div className="space-y-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5">
                        <div className="flex flex-wrap items-center gap-2">
                            {mode === 'structured' && (
                                <>
                                    {spaces.length > 0 && (
                                        <Select value={spaceKey} onValueChange={setSpaceKey}>
                                            <SelectTrigger
                                                className="h-8 w-36 text-xs"
                                                data-testid="filter-space-select"
                                            >
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value={ANY}>{t('docs.searchFilter.spaceAll')}</SelectItem>
                                                {spaces.map((s) => (
                                                    <SelectItem key={s.id} value={s.key}>
                                                        {s.key} · {s.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    )}
                                    <Select value={statusFilter} onValueChange={setStatusFilter}>
                                        <SelectTrigger className="h-8 w-36 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value={ANY}>{t('docs.searchFilter.statusAny')}</SelectItem>
                                            <SelectItem value="draft">{t('docs.approvals.statusDraft')}</SelectItem>
                                            <SelectItem value="in_review">
                                                {t('docs.approvals.statusInReview')}
                                            </SelectItem>
                                            <SelectItem value="approved">
                                                {t('docs.approvals.statusApproved')}
                                            </SelectItem>
                                            <SelectItem value="changes_requested">
                                                {t('docs.approvals.statusChangesRequested')}
                                            </SelectItem>
                                        </SelectContent>
                                    </Select>
                                    <Select value={accessFilter} onValueChange={setAccessFilter}>
                                        <SelectTrigger className="h-8 w-32 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value={ANY}>{t('docs.searchFilter.accessAny')}</SelectItem>
                                            <SelectItem value="public">{t('docs.access.public')}</SelectItem>
                                            <SelectItem value="private">{t('docs.access.private')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </>
                            )}
                            <button
                                type="button"
                                aria-pressed={mode === 'cql'}
                                onClick={() => {
                                    setMode(mode === 'cql' ? 'structured' : 'cql');
                                    setCqlError(null);
                                }}
                                className={toggleChip(mode === 'cql')}
                                data-testid="search-mode-cql"
                            >
                                <Code2 className="h-3.5 w-3.5" />
                                {t('docs.searchFilter.modeCql')}
                            </button>
                        </div>
                        {mode === 'cql' && (
                            <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                                <span className="text-[var(--text-muted)]">{t('docs.searchFilter.cqlHelpers')}</span>
                                {CQL_SNIPPETS.map((snippet) => (
                                    <button
                                        key={snippet}
                                        type="button"
                                        onClick={() => appendSnippet(snippet)}
                                        className="cursor-pointer rounded border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                    >
                                        {snippet}
                                    </button>
                                ))}
                                <Button type="submit" size="sm" disabled={searching} data-testid="docs-search-submit">
                                    {t('docs.searchFilter.runSearch')}
                                </Button>
                            </div>
                        )}
                    </div>
                )}
            </form>

            {cqlError && (
                <div
                    className="rounded-lg border border-[var(--danger-fg)]/40 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                    data-testid="cql-error-banner"
                    role="alert"
                >
                    <span className="font-semibold">{t('docs.searchFilter.cqlInvalidTitle')}:</span>{' '}
                    <span>{cqlError.message}</span>
                    {typeof cqlError.position === 'number' && (
                        <span className="ml-1 opacity-80">
                            ({t('docs.searchFilter.cqlPosition', { pos: cqlError.position })})
                        </span>
                    )}
                </div>
            )}

            {results !== null && !cqlError && (
                <div
                    className="space-y-2 border-t border-[var(--border-subtle)] pt-3"
                    data-testid="docs-search-results"
                >
                    <p className="text-xs font-medium text-[var(--text-muted)]">
                        {t('docs.searchFilter.resultsCount', { count: results.length })}
                    </p>
                    {results.length === 0 ? (
                        <p className="py-4 text-center text-xs text-[var(--text-muted)]">
                            {t('docs.searchFilter.noResults')}
                        </p>
                    ) : (
                        <ul className="divide-y divide-[var(--border-subtle)]">
                            {results.map((hit) => {
                                const srcLabel = matchSourceLabel(hit.match_source);
                                return (
                                    <li key={hit.id} className="py-2.5">
                                        <Link
                                            href={hit.url}
                                            className="group flex flex-col gap-1 rounded-md p-1.5 hover:bg-[var(--bg-hover)]"
                                        >
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="text-base leading-none">
                                                    {hit.icon_emoji ?? (
                                                        <FileText className="h-4 w-4 text-[var(--text-muted)]" />
                                                    )}
                                                </span>
                                                <span className="font-semibold text-[var(--text-primary)] group-hover:text-[var(--accent-fg)]">
                                                    {isUntitled(hit.title) ? t('docs.untitled') : hit.title}
                                                </span>
                                                {hit.space_key && (
                                                    <Badge variant="outline" className="font-mono text-[10px]">
                                                        {hit.space_key}
                                                    </Badge>
                                                )}
                                                {hit.content_type === 'blog_post' && (
                                                    <Badge variant="primary" className="text-[10px]">
                                                        {t('docs.blog.badge')}
                                                    </Badge>
                                                )}
                                                {hit.verification_status === 'verified' && (
                                                    <Badge variant="success" className="text-[10px]">
                                                        {t('docs.verification.verifiedBadge')}
                                                    </Badge>
                                                )}
                                                {srcLabel && (
                                                    <span className="ml-auto text-[10px] text-[var(--text-muted)]">
                                                        {srcLabel}
                                                    </span>
                                                )}
                                            </div>
                                            {hit.snippet && (
                                                <p className="line-clamp-2 text-xs text-[var(--text-secondary)]">
                                                    {hit.snippet}
                                                </p>
                                            )}
                                            {hit.updated_at && (
                                                <span className="text-[11px] text-[var(--text-muted)]">
                                                    {t('docs.updatedAt', {
                                                        date: new Date(hit.updated_at).toLocaleDateString(
                                                            locale === 'vi' ? 'vi-VN' : 'en-US',
                                                        ),
                                                    })}
                                                </span>
                                            )}
                                        </Link>
                                    </li>
                                );
                            })}
                        </ul>
                    )}
                </div>
            )}
        </div>
    );
}
