import { router } from '@inertiajs/react';
import { AlertCircle, BadgeCheck, BookMarked, FileText, GitCompareArrows, Loader2, Send, Sparkles } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Skeleton } from '@/components/ui/skeleton';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { docsRequest, isUntitled } from '@/lib/docsApi';
import type { PageVersionSummary } from '@/types/docs';

export interface DocsAiCitation {
    page_id: number;
    title: string;
    heading_anchor: string | null;
    heading_path: string;
    url: string;
    verification_status: string;
    verified_at?: string | null;
    snippet: string;
}

export interface DocsAiAskResponse {
    answer: string;
    citations: DocsAiCitation[];
    grounded: boolean;
    model?: string | null;
    hits_count: number;
}

export interface DocsAiSummarizeResponse {
    page_id: number;
    title: string;
    summary: string;
    bullets: string[];
    action_items: string[];
    model: string;
}

export interface DocsAiSummarizeDiffResponse {
    page_id: number;
    from_version_number: number;
    to_version_number: number;
    summary: string;
    highlights: string[];
    added_count: number;
    removed_count: number;
    modified_count: number;
    model: string;
}

export interface DocsAiContextPackResponse {
    project_id: number;
    source_ref: string;
    category: string;
    summary: string;
    created: boolean;
}

export interface DocsAiAssistantDrawerProps {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    aiEnabled?: boolean;
    spaceId?: number | null;
    projectId?: number | null;
    page?: {
        id: number;
        title: string;
        project_id?: number | null;
        url?: string;
    } | null;
    versions?: PageVersionSummary[];
    canCreateMemory?: boolean;
}

export function DocsAiAssistantDrawer({
    open,
    onOpenChange,
    aiEnabled = true,
    spaceId = null,
    projectId = null,
    page = null,
    versions = [],
    canCreateMemory = false,
}: DocsAiAssistantDrawerProps) {
    const { t } = useTranslation();
    const [tab, setTab] = useState<'ask' | 'summarize' | 'memory'>('ask');
    const [disabledByServer, setDisabledByServer] = useState(!aiEnabled);

    useEffect(() => {
        setDisabledByServer(!aiEnabled);
    }, [aiEnabled]);

    // Ask AI state
    const [query, setQuery] = useState('');
    const [scopeCurrentSpace, setScopeCurrentSpace] = useState(Boolean(spaceId));
    const [askLoading, setAskLoading] = useState(false);
    const [askResult, setAskResult] = useState<DocsAiAskResponse | null>(null);
    const [askError, setAskError] = useState<string | null>(null);

    // Summarize page & diff state
    const [summarizeLoading, setSummarizeLoading] = useState(false);
    const [summaryResult, setSummaryResult] = useState<DocsAiSummarizeResponse | null>(null);
    const [summaryError, setSummaryError] = useState<string | null>(null);

    const sortedVersions = useMemo(() => [...versions].sort((a, b) => b.version_number - a.version_number), [versions]);
    const [fromVersionId, setFromVersionId] = useState<string>(() =>
        sortedVersions.length >= 2 ? String(sortedVersions[1].id) : '',
    );
    const [toVersionId, setToVersionId] = useState<string>(() =>
        sortedVersions.length >= 1 ? String(sortedVersions[0].id) : '',
    );
    const [diffLoading, setDiffLoading] = useState(false);
    const [diffResult, setDiffResult] = useState<DocsAiSummarizeDiffResponse | null>(null);
    const [diffError, setDiffError] = useState<string | null>(null);

    useEffect(() => {
        if (sortedVersions.length >= 2 && (!fromVersionId || !toVersionId)) {
            setToVersionId(String(sortedVersions[0].id));
            setFromVersionId(String(sortedVersions[1].id));
        }
    }, [sortedVersions, fromVersionId, toVersionId]);

    // Context pack -> Project Memory state
    const effectiveProjectId = page?.project_id ?? projectId ?? null;
    const [memoryCategory, setMemoryCategory] = useState<'domain_facts' | 'runbook' | 'architecture' | 'conventions'>(
        'domain_facts',
    );
    const [memoryLoading, setMemoryLoading] = useState(false);
    const [memoryResult, setMemoryResult] = useState<DocsAiContextPackResponse | null>(null);
    const [memoryError, setMemoryError] = useState<string | null>(null);

    const handleCitationClick = (citation: DocsAiCitation) => {
        const anchor = citation.heading_anchor?.trim();
        if (page && citation.page_id === page.id && anchor && typeof document !== 'undefined') {
            const el = document.getElementById(anchor);
            if (el) {
                el.scrollIntoView({ behavior: 'smooth', block: 'start' });
                return;
            }
        }
        const targetUrl = anchor ? `${citation.url}#${encodeURIComponent(anchor)}` : citation.url;
        onOpenChange(false);
        router.visit(targetUrl);
    };

    const handleAskSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        const trimmed = query.trim();
        if (!trimmed || askLoading) return;
        setAskLoading(true);
        setAskError(null);

        const res = await docsRequest<DocsAiAskResponse>('POST', '/docs/ai/ask', {
            query: trimmed,
            space_id: scopeCurrentSpace ? spaceId : null,
            project_id: scopeCurrentSpace ? projectId : null,
        });
        setAskLoading(false);

        if (res.status === 503) {
            setDisabledByServer(true);
            return;
        }
        if (!res.ok || !res.data) {
            setAskError(res.message ?? t('docs.ai.requestFailed'));
            return;
        }
        setAskResult(res.data);
    };

    const handleSummarizePage = async () => {
        if (!page || summarizeLoading) return;
        setSummarizeLoading(true);
        setSummaryError(null);
        const res = await docsRequest<DocsAiSummarizeResponse>('POST', `/docs/${page.id}/ai/summarize`, {});
        setSummarizeLoading(false);

        if (res.status === 503) {
            setDisabledByServer(true);
            return;
        }
        if (!res.ok || !res.data) {
            setSummaryError(res.message ?? t('docs.ai.requestFailed'));
            return;
        }
        setSummaryResult(res.data);
    };

    const handleSummarizeDiff = async () => {
        if (!page || !fromVersionId || !toVersionId || diffLoading) return;
        setDiffLoading(true);
        setDiffError(null);
        const res = await docsRequest<DocsAiSummarizeDiffResponse>('POST', `/docs/${page.id}/ai/summarize-diff`, {
            from_version: Number(fromVersionId),
            to_version: Number(toVersionId),
        });
        setDiffLoading(false);

        if (res.status === 503) {
            setDisabledByServer(true);
            return;
        }
        if (!res.ok || !res.data) {
            setDiffError(res.message ?? t('docs.ai.requestFailed'));
            return;
        }
        setDiffResult(res.data);
    };

    const handleContextPack = async () => {
        if (!page || !effectiveProjectId || memoryLoading) return;
        setMemoryLoading(true);
        setMemoryError(null);
        const res = await docsRequest<DocsAiContextPackResponse>('POST', `/docs/${page.id}/ai/context-pack`, {
            project_id: effectiveProjectId,
            category: memoryCategory,
        });
        setMemoryLoading(false);

        if (res.status === 503) {
            setDisabledByServer(true);
            return;
        }
        if (!res.ok || !res.data) {
            setMemoryError(res.message ?? t('docs.ai.requestFailed'));
            return;
        }
        setMemoryResult(res.data);
        toast.success(t('docs.ai.memorySaved'));
    };

    const showMemoryTab = Boolean(page && canCreateMemory && effectiveProjectId);

    return (
        <Sheet open={open} onOpenChange={onOpenChange}>
            <SheetContent
                side="right"
                className="flex w-full max-w-lg flex-col gap-4 overflow-y-auto sm:max-w-xl"
                data-testid="docs-ai-assistant-drawer"
            >
                <SheetHeader>
                    <SheetTitle className="flex items-center gap-2">
                        <Sparkles className="h-4 w-4 text-[var(--accent-fg)]" />
                        <span>{t('docs.ai.title')}</span>
                    </SheetTitle>
                    <SheetDescription>{t('docs.ai.subtitle')}</SheetDescription>
                </SheetHeader>

                {disabledByServer ? (
                    <div
                        className="flex items-start gap-2.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4 text-sm text-[var(--text-secondary)]"
                        data-testid="docs-ai-disabled-notice"
                    >
                        <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                        <div className="space-y-1">
                            <p className="font-medium text-[var(--text-primary)]">{t('docs.ai.disabledTitle')}</p>
                            <p className="text-xs leading-relaxed text-[var(--text-muted)]">
                                {t('docs.ai.disabledDesc')}
                            </p>
                        </div>
                    </div>
                ) : (
                    <Tabs
                        value={tab}
                        onValueChange={(v) => setTab(v as typeof tab)}
                        className="flex min-h-0 flex-1 flex-col gap-4"
                    >
                        <TabsList className="w-full justify-start">
                            <TabsTrigger value="ask" data-testid="docs-ai-tab-ask">
                                <Sparkles className="mr-1.5 h-3.5 w-3.5" />
                                {t('docs.ai.askTab')}
                            </TabsTrigger>
                            {page && (
                                <TabsTrigger value="summarize" data-testid="docs-ai-tab-summarize">
                                    <FileText className="mr-1.5 h-3.5 w-3.5" />
                                    {t('docs.ai.summarizeTab')}
                                </TabsTrigger>
                            )}
                            {showMemoryTab && (
                                <TabsTrigger value="memory" data-testid="docs-ai-tab-memory">
                                    <BookMarked className="mr-1.5 h-3.5 w-3.5" />
                                    {t('docs.ai.memoryTab')}
                                </TabsTrigger>
                            )}
                        </TabsList>

                        <TabsContent value="ask" className="flex flex-1 flex-col gap-4">
                            <form onSubmit={(e) => void handleAskSubmit(e)} className="space-y-3">
                                <div className="flex gap-2">
                                    <Input
                                        value={query}
                                        onChange={(e) => setQuery(e.target.value)}
                                        placeholder={t('docs.ai.askPlaceholder')}
                                        maxLength={2000}
                                        aria-label={t('docs.ai.askPlaceholder')}
                                        data-testid="docs-ai-ask-input"
                                    />
                                    <Button
                                        type="submit"
                                        disabled={askLoading || !query.trim()}
                                        data-testid="docs-ai-ask-submit"
                                    >
                                        {askLoading ? (
                                            <Loader2 className="h-4 w-4 animate-spin" />
                                        ) : (
                                            <Send className="h-4 w-4" />
                                        )}
                                    </Button>
                                </div>
                                {spaceId && (
                                    <div className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
                                        <Label
                                            htmlFor="docs-ai-scope-space"
                                            className="cursor-pointer text-xs text-[var(--text-secondary)]"
                                        >
                                            {t('docs.ai.limitToCurrentSpace')}
                                        </Label>
                                        <Switch
                                            id="docs-ai-scope-space"
                                            checked={scopeCurrentSpace}
                                            onCheckedChange={setScopeCurrentSpace}
                                        />
                                    </div>
                                )}
                            </form>

                            {askLoading && (
                                <div className="space-y-2 rounded-lg border border-[var(--border-default)] p-4">
                                    <Skeleton className="h-4 w-3/4" />
                                    <Skeleton className="h-4 w-full" />
                                    <Skeleton className="h-4 w-5/6" />
                                </div>
                            )}

                            {askError && (
                                <div
                                    className="rounded-lg border border-[var(--danger-fg)]/35 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                                    role="alert"
                                >
                                    {askError}
                                </div>
                            )}

                            {askResult && !askLoading && (
                                <div className="space-y-4" data-testid="docs-ai-ask-result">
                                    <div
                                        className={`rounded-lg border p-4 text-sm leading-relaxed ${
                                            askResult.grounded
                                                ? 'border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-primary)]'
                                                : 'border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] text-[var(--warning-fg)]'
                                        }`}
                                    >
                                        <p className="whitespace-pre-wrap">
                                            {askResult.grounded ? askResult.answer : t('docs.ai.noGroundedResults')}
                                        </p>
                                    </div>

                                    {askResult.citations.length > 0 && (
                                        <div className="space-y-2">
                                            <p className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                {t('docs.ai.citationsTitle')}
                                            </p>
                                            <div className="flex flex-col gap-2">
                                                {askResult.citations.map((c, idx) => {
                                                    const chipLabel = c.heading_anchor
                                                        ? `[${c.title}#${c.heading_anchor}]`
                                                        : `[${c.title}]`;
                                                    return (
                                                        <button
                                                            key={`${c.page_id}-${c.heading_anchor ?? idx}`}
                                                            type="button"
                                                            onClick={() => handleCitationClick(c)}
                                                            data-testid={`docs-ai-citation-${c.page_id}`}
                                                            className="group flex flex-col gap-1.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3 text-left transition-colors hover:border-[var(--accent-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                                                        >
                                                            <div className="flex flex-wrap items-center gap-1.5">
                                                                <span className="rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-medium text-[var(--accent-fg)]">
                                                                    {chipLabel}
                                                                </span>
                                                                {c.verification_status === 'verified' && (
                                                                    <Badge
                                                                        variant="outline"
                                                                        className="gap-1 border-[var(--status-done-fg)]/40 bg-[var(--status-done-bg)] text-[10px] text-[var(--status-done-fg)]"
                                                                        data-testid={`docs-ai-verified-badge-${c.page_id}`}
                                                                    >
                                                                        <BadgeCheck className="h-3 w-3" />
                                                                        {t('docs.ai.verifiedOfficial')}
                                                                    </Badge>
                                                                )}
                                                            </div>
                                                            {c.heading_path && (
                                                                <span className="text-[11px] font-medium text-[var(--text-secondary)]">
                                                                    {c.heading_path}
                                                                </span>
                                                            )}
                                                            <p className="line-clamp-2 text-xs text-[var(--text-muted)]">
                                                                {c.snippet}
                                                            </p>
                                                        </button>
                                                    );
                                                })}
                                            </div>
                                        </div>
                                    )}
                                </div>
                            )}
                        </TabsContent>

                        {page && (
                            <TabsContent value="summarize" className="space-y-5">
                                <section className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4">
                                    <div className="flex items-center justify-between gap-2">
                                        <div>
                                            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                                {t('docs.ai.summarizePageTitle')}
                                            </h3>
                                            <p className="text-xs text-[var(--text-muted)]">
                                                {isUntitled(page.title) ? t('docs.untitled') : page.title}
                                            </p>
                                        </div>
                                        <Button
                                            type="button"
                                            size="sm"
                                            disabled={summarizeLoading}
                                            onClick={() => void handleSummarizePage()}
                                            data-testid="docs-ai-summarize-btn"
                                        >
                                            {summarizeLoading && (
                                                <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />
                                            )}
                                            {t('docs.ai.summarizeButton')}
                                        </Button>
                                    </div>

                                    {summaryError && (
                                        <p className="text-xs text-[var(--danger-fg)]" role="alert">
                                            {summaryError}
                                        </p>
                                    )}

                                    {summaryResult && (
                                        <div className="space-y-3 pt-1 text-xs" data-testid="docs-ai-summarize-result">
                                            <p className="leading-relaxed text-[var(--text-primary)]">
                                                {summaryResult.summary}
                                            </p>
                                            {summaryResult.bullets.length > 0 && (
                                                <div className="space-y-1">
                                                    <p className="font-semibold text-[var(--text-secondary)]">
                                                        {t('docs.ai.keyPoints')}
                                                    </p>
                                                    <ul className="list-disc space-y-1 pl-4 text-[var(--text-secondary)]">
                                                        {summaryResult.bullets.map((b, i) => (
                                                            <li key={i}>{b}</li>
                                                        ))}
                                                    </ul>
                                                </div>
                                            )}
                                            {summaryResult.action_items.length > 0 && (
                                                <div className="space-y-1">
                                                    <p className="font-semibold text-[var(--text-secondary)]">
                                                        {t('docs.ai.actionItems')}
                                                    </p>
                                                    <ul className="list-disc space-y-1 pl-4 text-[var(--text-secondary)]">
                                                        {summaryResult.action_items.map((a, i) => (
                                                            <li key={i}>{a}</li>
                                                        ))}
                                                    </ul>
                                                </div>
                                            )}
                                        </div>
                                    )}
                                </section>

                                {sortedVersions.length >= 2 && (
                                    <section className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4">
                                        <div className="flex items-center gap-2">
                                            <GitCompareArrows className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                                {t('docs.ai.summarizeDiffTitle')}
                                            </h3>
                                        </div>
                                        <div className="grid grid-cols-2 gap-2">
                                            <div className="space-y-1">
                                                <Label className="text-[11px]">{t('docs.versions.fromVersion')}</Label>
                                                <Select value={fromVersionId} onValueChange={setFromVersionId}>
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {sortedVersions.map((v) => (
                                                            <SelectItem key={v.id} value={String(v.id)}>
                                                                v{v.version_number}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            </div>
                                            <div className="space-y-1">
                                                <Label className="text-[11px]">{t('docs.versions.toVersion')}</Label>
                                                <Select value={toVersionId} onValueChange={setToVersionId}>
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {sortedVersions.map((v) => (
                                                            <SelectItem key={v.id} value={String(v.id)}>
                                                                v{v.version_number}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            </div>
                                        </div>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            disabled={diffLoading || !fromVersionId || !toVersionId}
                                            onClick={() => void handleSummarizeDiff()}
                                            data-testid="docs-ai-summarize-diff-btn"
                                        >
                                            {diffLoading && <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />}
                                            {t('docs.ai.summarizeDiffButton')}
                                        </Button>

                                        {diffError && (
                                            <p className="text-xs text-[var(--danger-fg)]" role="alert">
                                                {diffError}
                                            </p>
                                        )}

                                        {diffResult && (
                                            <div className="space-y-2 pt-1 text-xs" data-testid="docs-ai-diff-result">
                                                <div className="flex flex-wrap gap-2 text-[11px] text-[var(--text-muted)]">
                                                    <span>+{diffResult.added_count}</span>
                                                    <span>-{diffResult.removed_count}</span>
                                                    <span>~{diffResult.modified_count}</span>
                                                </div>
                                                <p className="leading-relaxed text-[var(--text-primary)]">
                                                    {diffResult.summary}
                                                </p>
                                                {diffResult.highlights.length > 0 && (
                                                    <ul className="list-disc space-y-1 pl-4 text-[var(--text-secondary)]">
                                                        {diffResult.highlights.map((h, i) => (
                                                            <li key={i}>{h}</li>
                                                        ))}
                                                    </ul>
                                                )}
                                            </div>
                                        )}
                                    </section>
                                )}
                            </TabsContent>
                        )}

                        {showMemoryTab && (
                            <TabsContent value="memory" className="space-y-4">
                                <div className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4">
                                    <div>
                                        <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                                            {t('docs.ai.contextPackTitle')}
                                        </h3>
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('docs.ai.contextPackDesc')}
                                        </p>
                                    </div>
                                    <div className="space-y-1.5">
                                        <Label className="text-xs">{t('docs.ai.memoryCategory')}</Label>
                                        <Select
                                            value={memoryCategory}
                                            onValueChange={(v) => setMemoryCategory(v as typeof memoryCategory)}
                                        >
                                            <SelectTrigger
                                                className="h-9 text-xs"
                                                data-testid="docs-ai-memory-category"
                                            >
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="domain_facts">domain_facts</SelectItem>
                                                <SelectItem value="runbook">runbook</SelectItem>
                                                <SelectItem value="architecture">architecture</SelectItem>
                                                <SelectItem value="conventions">conventions</SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>
                                    <Button
                                        type="button"
                                        size="sm"
                                        disabled={memoryLoading}
                                        onClick={() => void handleContextPack()}
                                        data-testid="docs-ai-add-memory-btn"
                                    >
                                        {memoryLoading && <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />}
                                        {t('docs.ai.addToMemory')}
                                    </Button>

                                    {memoryError && (
                                        <p className="text-xs text-[var(--danger-fg)]" role="alert">
                                            {memoryError}
                                        </p>
                                    )}

                                    {memoryResult && (
                                        <div
                                            className="space-y-2 rounded-md border border-[var(--status-done-fg)]/30 bg-[var(--status-done-bg)] p-3 text-xs"
                                            data-testid="docs-ai-memory-result"
                                        >
                                            <p className="font-medium text-[var(--status-done-fg)]">
                                                {t('docs.ai.memorySaved')} ({memoryResult.source_ref})
                                            </p>
                                            <p className="whitespace-pre-wrap text-[var(--text-primary)]">
                                                {memoryResult.summary}
                                            </p>
                                        </div>
                                    )}
                                </div>
                            </TabsContent>
                        )}
                    </Tabs>
                )}
            </SheetContent>
        </Sheet>
    );
}
