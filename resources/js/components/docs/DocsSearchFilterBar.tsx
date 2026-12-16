import { Link } from '@inertiajs/react';
import { Code2, FileText, Filter, Search, Sparkles, X } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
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
    onSearchExecuted,
}: {
    spaces?: PageSpaceDto[];
    labels?: PageLabelDto[];
    defaultSpaceKey?: string | null;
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

    const runSearch = async (e?: React.FormEvent) => {
        if (e) e.preventDefault();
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
        <div
            className="space-y-3 rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 shadow-2xs"
            data-testid="docs-search-filter-bar"
        >
            <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    <Sparkles className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                    {t('docs.searchFilter.title')}
                </span>
                <div
                    role="group"
                    aria-label={t('docs.searchFilter.title')}
                    className="inline-flex rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-0.5"
                >
                    <button
                        type="button"
                        onClick={() => {
                            setMode('structured');
                            setCqlError(null);
                        }}
                        data-testid="search-mode-structured"
                        className={`inline-flex cursor-pointer items-center gap-1 rounded px-2.5 py-1 text-xs font-medium ${
                            mode === 'structured'
                                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                        }`}
                    >
                        <Filter className="h-3 w-3" />
                        {t('docs.searchFilter.modeStructured')}
                    </button>
                    <button
                        type="button"
                        onClick={() => {
                            setMode('cql');
                            setCqlError(null);
                        }}
                        data-testid="search-mode-cql"
                        className={`inline-flex cursor-pointer items-center gap-1 rounded px-2.5 py-1 text-xs font-medium ${
                            mode === 'cql'
                                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                        }`}
                    >
                        <Code2 className="h-3 w-3" />
                        {t('docs.searchFilter.modeCql')}
                    </button>
                </div>
            </div>

            <form onSubmit={(e) => void runSearch(e)} className="space-y-3">
                <div className="flex flex-wrap items-center gap-2">
                    <div className="relative min-w-[220px] flex-1">
                        <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
                        {mode === 'cql' ? (
                            <Input
                                value={cql}
                                onChange={(e) => setCql(e.target.value)}
                                placeholder={t('docs.searchFilter.cqlPlaceholder')}
                                className="pl-9 font-mono text-xs"
                                data-testid="docs-cql-input"
                            />
                        ) : (
                            <Input
                                value={q}
                                onChange={(e) => setQ(e.target.value)}
                                placeholder={t('docs.searchFilter.placeholder')}
                                className="pl-9 text-sm"
                                data-testid="docs-structured-search-input"
                            />
                        )}
                    </div>
                    <Button type="submit" disabled={searching} data-testid="docs-search-submit">
                        {t('docs.searchFilter.runSearch')}
                    </Button>
                    {(results !== null || q || cqlError) && (
                        <Button type="button" variant="ghost" onClick={handleClear} data-testid="docs-search-clear">
                            <X className="h-4 w-4" />
                            {t('docs.searchFilter.clearFilters')}
                        </Button>
                    )}
                </div>

                {mode === 'structured' ? (
                    <div className="flex flex-wrap items-center gap-2">
                        {spaces.length > 0 && (
                            <Select value={spaceKey} onValueChange={setSpaceKey}>
                                <SelectTrigger className="h-8 w-36 text-xs" data-testid="filter-space-select">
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
                        {labels.length > 0 && (
                            <Select value={labelName} onValueChange={setLabelName}>
                                <SelectTrigger className="h-8 w-36 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={ANY}>{t('docs.searchFilter.labelAll')}</SelectItem>
                                    {labels.map((l) => (
                                        <SelectItem key={l.id} value={l.name}>
                                            {l.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        <Select value={authorFilter} onValueChange={setAuthorFilter}>
                            <SelectTrigger className="h-8 w-32 text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value={ANY}>{t('docs.searchFilter.authorAll')}</SelectItem>
                                <SelectItem value="me">{t('docs.searchFilter.authorMe')}</SelectItem>
                            </SelectContent>
                        </Select>
                        <Select value={updatedFilter} onValueChange={setUpdatedFilter}>
                            <SelectTrigger className="h-8 w-36 text-xs">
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
                        <Select value={statusFilter} onValueChange={setStatusFilter}>
                            <SelectTrigger className="h-8 w-36 text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value={ANY}>{t('docs.searchFilter.statusAny')}</SelectItem>
                                <SelectItem value="draft">{t('docs.approvals.statusDraft')}</SelectItem>
                                <SelectItem value="in_review">{t('docs.approvals.statusInReview')}</SelectItem>
                                <SelectItem value="approved">{t('docs.approvals.statusApproved')}</SelectItem>
                                <SelectItem value="changes_requested">
                                    {t('docs.approvals.statusChangesRequested')}
                                </SelectItem>
                            </SelectContent>
                        </Select>
                        <Select value={verifiedFilter} onValueChange={setVerifiedFilter}>
                            <SelectTrigger className="h-8 w-36 text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value={ANY}>{t('docs.searchFilter.verifiedAny')}</SelectItem>
                                <SelectItem value="verified">{t('docs.verification.verifiedBadge')}</SelectItem>
                                <SelectItem value="needs_review">{t('docs.verification.needsReviewBadge')}</SelectItem>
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
                    </div>
                ) : (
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
                                                    {hit.title || t('docs.untitled')}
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
