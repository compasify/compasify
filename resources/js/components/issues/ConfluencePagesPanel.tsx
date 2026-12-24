import { router } from '@inertiajs/react';
import { BookOpen, ChevronDown, ChevronRight, ExternalLink, Eye, Link2, Plus, Search, Trash2 } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type {
    ConfluenceInstanceDto,
    ConfluencePagePreviewDto,
    IssueConfluenceLinkDto,
    WikiPageSummaryDto,
} from '@/types/enterprise-integrations';

export function ConfluencePagesPanel({
    issueId,
    issueKey,
    issueSummary,
    projectId,
    links = [],
    instances = [],
    canEdit = false,
    borderless = false,
    dragHandle,
    onUpdated,
}: {
    issueId: number;
    issueKey: string;
    issueSummary: string;
    projectId: number;
    links?: IssueConfluenceLinkDto[];
    instances?: ConfluenceInstanceDto[];
    canEdit?: boolean;
    borderless?: boolean;
    dragHandle?: ReactNode;
    onUpdated?: () => void;
}) {
    const { t } = useTranslation();

    const [expanded, setExpanded] = useState(true);
    const [linkModalOpen, setLinkModalOpen] = useState(false);
    const [createModalOpen, setCreateModalOpen] = useState(false);
    const [instanceId, setInstanceId] = useState(instances[0]?.id ? String(instances[0].id) : '');

    // Search & Link
    const [query, setQuery] = useState('');
    const [searching, setSearching] = useState(false);
    const [results, setResults] = useState<WikiPageSummaryDto[]>([]);
    const [linkingId, setLinkingId] = useState<string | null>(null);

    // Create page
    const [spaceKey, setSpaceKey] = useState('');
    const [pageTitle, setPageTitle] = useState(`${issueKey}: ${issueSummary}`);
    const [parentId, setParentId] = useState('');
    const [contentMarkdown, setContentMarkdown] = useState(`## ${issueKey}\n\n${issueSummary}\n`);
    const [creating, setCreating] = useState(false);
    const [createError, setCreateError] = useState<string | null>(null);
    const [linkError, setLinkError] = useState<string | null>(null);

    // Preview
    const [previewLoading, setPreviewLoading] = useState(false);
    const [previewData, setPreviewData] = useState<ConfluencePagePreviewDto | null>(null);

    const activeInstanceId = instanceId || (instances[0]?.id ? String(instances[0].id) : '');

    const showInertiaError = (errors: Record<string, string | undefined>) => {
        const first = Object.values(errors)[0];
        const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
        toast.error(msg);
        return msg;
    };

    const searchPages = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!activeInstanceId || !query.trim()) return;
        setSearching(true);
        setLinkError(null);
        try {
            const url = `/projects/${projectId}/confluence/search?instance_id=${encodeURIComponent(activeInstanceId)}&q=${encodeURIComponent(query.trim())}`;
            const res = await fetch(url, { headers: { Accept: 'application/json' } });
            const data = (await res.json().catch(() => null)) as
                | { pages?: WikiPageSummaryDto[]; message?: string }
                | WikiPageSummaryDto[]
                | null;
            if (res.ok && data) {
                setResults(Array.isArray(data) ? data : (data.pages ?? []));
            } else {
                const msg = data && !Array.isArray(data) && data.message ? data.message : t('errors.serverErrorTitle');
                setLinkError(msg);
                toast.error(msg);
            }
        } catch {
            const msg = t('errors.serverErrorTitle');
            setLinkError(msg);
            toast.error(msg);
        } finally {
            setSearching(false);
        }
    };

    const linkPage = (page: WikiPageSummaryDto) => {
        if (!activeInstanceId) return;
        setLinkingId(page.id);
        setLinkError(null);
        router.post(
            `/issues/${issueId}/confluence-links`,
            {
                confluence_instance_id: Number(activeInstanceId),
                page_id: page.id,
                space_key: page.space_key,
                title: page.title,
                page_url: page.url,
                excerpt: page.excerpt ?? null,
            },
            {
                preserveState: true,
                preserveScroll: true,
                onFinish: () => setLinkingId(null),
                onSuccess: () => {
                    setLinkModalOpen(false);
                    onUpdated?.();
                },
                onError: (errors) => {
                    setLinkError(showInertiaError(errors));
                },
            },
        );
    };

    const createPage = (e: React.FormEvent) => {
        e.preventDefault();
        if (!activeInstanceId || !spaceKey.trim() || !pageTitle.trim()) return;
        setCreating(true);
        setCreateError(null);
        router.post(
            `/issues/${issueId}/confluence-pages`,
            {
                confluence_instance_id: Number(activeInstanceId),
                space_key: spaceKey.trim(),
                title: pageTitle.trim(),
                parent_id: parentId.trim() || null,
                content_markdown: contentMarkdown,
            },
            {
                preserveState: true,
                preserveScroll: true,
                onFinish: () => setCreating(false),
                onSuccess: () => {
                    setCreateModalOpen(false);
                    onUpdated?.();
                },
                onError: (errors) => {
                    setCreateError(showInertiaError(errors));
                },
            },
        );
    };

    const openPreview = async (link: IssueConfluenceLinkDto) => {
        setPreviewLoading(true);
        try {
            const res = await fetch(`/issues/${issueId}/confluence-links/${link.id}/preview`, {
                headers: { Accept: 'application/json' },
            });
            const data = (await res.json().catch(() => null)) as ConfluencePagePreviewDto | { message?: string } | null;
            if (res.ok && data && 'title' in data) {
                setPreviewData(data);
            } else {
                toast.error(data && 'message' in data && data.message ? data.message : t('errors.serverErrorTitle'));
            }
        } catch {
            toast.error(t('errors.serverErrorTitle'));
        } finally {
            setPreviewLoading(false);
        }
    };

    const unlink = (link: IssueConfluenceLinkDto) => {
        router.delete(`/issues/${issueId}/confluence-links/${link.id}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onUpdated,
            onError: (errors) => {
                showInertiaError(errors);
            },
        });
    };

    if (links.length === 0 && instances.length === 0) {
        return null;
    }

    return (
        <div
            className={borderless ? 'space-y-2.5' : 'border-t border-[var(--border-subtle)] pt-3 space-y-2.5'}
            data-testid="confluence-pages-panel"
        >
            <div className="flex items-center justify-between gap-2">
                <button
                    type="button"
                    data-testid="confluence-pages-toggle-btn"
                    aria-expanded={expanded}
                    onClick={() => setExpanded((prev) => !prev)}
                    className="inline-flex min-w-0 cursor-pointer items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)] transition-colors hover:text-[var(--accent-fg)]"
                >
                    <BookOpen className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    <span className="truncate">{t('enterpriseIntegrations.sidebar.confluence')}</span>
                    {expanded ? (
                        <ChevronDown className="size-3.5 shrink-0 text-[var(--text-muted)] print:hidden" />
                    ) : (
                        <ChevronRight className="size-3.5 shrink-0 text-[var(--text-muted)] print:hidden" />
                    )}
                </button>
                <div className="flex shrink-0 items-center gap-1">
                    {canEdit && instances.length > 0 && (
                        <>
                            <Button
                                type="button"
                                size="icon"
                                variant="ghost"
                                onClick={() => {
                                    setLinkError(null);
                                    setLinkModalOpen(true);
                                }}
                                data-testid="link-confluence-page-btn"
                                title={t('enterpriseIntegrations.confluence.linkPage')}
                                aria-label={t('enterpriseIntegrations.confluence.linkPage')}
                                className="size-6 text-[var(--accent-fg)] pointer-coarse:size-8"
                            >
                                <Link2 className="size-3.5" />
                            </Button>
                            <Button
                                type="button"
                                size="icon"
                                variant="ghost"
                                onClick={() => {
                                    setPageTitle(`${issueKey}: ${issueSummary}`);
                                    setCreateError(null);
                                    setCreateModalOpen(true);
                                }}
                                data-testid="create-confluence-page-btn"
                                title={t('common.create')}
                                aria-label={t('common.create')}
                                className="size-6 text-[var(--accent-fg)] pointer-coarse:size-8"
                            >
                                <Plus className="size-3.5" />
                            </Button>
                        </>
                    )}
                    {dragHandle}
                </div>
            </div>

            {expanded &&
                (links.length === 0 ? (
                    <p className="text-xs text-[var(--text-muted)]">
                        {t('enterpriseIntegrations.confluence.noLinkedPages')}
                    </p>
                ) : (
                    <div className="space-y-1.5 text-xs">
                        {links.map((lnk) => (
                            <div
                                key={lnk.id}
                                className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5"
                                data-testid={`confluence-link-item-${lnk.id}`}
                            >
                                <div className="min-w-0 flex-1">
                                    <a
                                        href={lnk.page_url}
                                        target="_blank"
                                        rel="noreferrer"
                                        className="flex items-center gap-1.5 font-medium text-[var(--text-primary)] hover:underline"
                                    >
                                        <Badge variant="outline" className="shrink-0 font-mono text-[9px]">
                                            {lnk.space_key}
                                        </Badge>
                                        <span className="truncate">{lnk.title}</span>
                                        <ExternalLink className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                                    </a>
                                </div>
                                <div className="flex shrink-0 items-center gap-1">
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant="ghost"
                                        disabled={previewLoading}
                                        onClick={() => void openPreview(lnk)}
                                        title={t('enterpriseIntegrations.confluence.previewPage')}
                                        aria-label={t('enterpriseIntegrations.confluence.previewPage')}
                                        data-testid={`preview-confluence-link-${lnk.id}`}
                                        className="h-6 w-6"
                                    >
                                        <Eye className="h-3 w-3" />
                                    </Button>
                                    {canEdit && (
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            onClick={() => unlink(lnk)}
                                            title={t('enterpriseIntegrations.confluence.unlinkPage')}
                                            aria-label={t('enterpriseIntegrations.confluence.unlinkPage')}
                                            data-testid={`unlink-confluence-link-${lnk.id}`}
                                            className="h-6 w-6 text-[var(--danger-fg)]"
                                        >
                                            <Trash2 className="h-3 w-3" />
                                        </Button>
                                    )}
                                </div>
                            </div>
                        ))}
                    </div>
                ))}

            {/* Search & Link Page Modal */}
            <Dialog open={linkModalOpen} onOpenChange={setLinkModalOpen}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('enterpriseIntegrations.confluence.cqlSearchTitle')}</DialogTitle>
                        <DialogDescription>{t('enterpriseIntegrations.confluence.cqlPlaceholder')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={(e) => void searchPages(e)} className="space-y-3">
                        {linkError && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {linkError}
                            </div>
                        )}
                        {instances.length > 1 && (
                            <Select value={activeInstanceId} onValueChange={setInstanceId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {instances.map((inst) => (
                                        <SelectItem key={inst.id} value={String(inst.id)}>
                                            {inst.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                        <div className="flex gap-2">
                            <Input
                                value={query}
                                onChange={(e) => setQuery(e.target.value)}
                                placeholder={t('enterpriseIntegrations.confluence.cqlPlaceholder')}
                                data-testid="issue-confluence-search-input"
                            />
                            <Button type="submit" disabled={searching}>
                                <Search className="mr-1.5 h-4 w-4" />
                                {t('common.search')}
                            </Button>
                        </div>
                    </form>
                    <div className="max-h-72 overflow-y-auto divide-y divide-[var(--border-subtle)] text-xs">
                        {results.map((pg) => (
                            <div key={pg.id} className="flex items-center justify-between gap-3 py-2">
                                <div className="min-w-0">
                                    <div className="flex items-center gap-1.5">
                                        <Badge variant="outline" className="font-mono text-[10px]">
                                            {pg.space_key}
                                        </Badge>
                                        <span className="truncate font-semibold text-[var(--text-primary)]">
                                            {pg.title}
                                        </span>
                                    </div>
                                    {pg.excerpt && (
                                        <p className="truncate text-[11px] text-[var(--text-muted)]">{pg.excerpt}</p>
                                    )}
                                </div>
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={linkingId === pg.id}
                                    onClick={() => linkPage(pg)}
                                    data-testid={`select-confluence-page-${pg.id}`}
                                >
                                    {t('enterpriseIntegrations.confluence.linkPage')}
                                </Button>
                            </div>
                        ))}
                    </div>
                </DialogContent>
            </Dialog>

            {/* 1-Click Create Page Modal */}
            <Dialog open={createModalOpen} onOpenChange={setCreateModalOpen}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('enterpriseIntegrations.confluence.createPage')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={createPage} className="space-y-3">
                        {createError && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {createError}
                            </div>
                        )}
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.confluence.instanceLabel')}</Label>
                                <Select value={activeInstanceId} onValueChange={setInstanceId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {instances.map((inst) => (
                                            <SelectItem key={inst.id} value={String(inst.id)}>
                                                {inst.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.confluence.spaceKey')}</Label>
                                <Input
                                    value={spaceKey}
                                    onChange={(e) => setSpaceKey(e.target.value)}
                                    placeholder="ENG"
                                    required
                                />
                            </div>
                        </div>
                        <div className="grid gap-3 sm:grid-cols-3">
                            <div className="space-y-1 sm:col-span-2">
                                <Label>{t('enterpriseIntegrations.confluence.pageTitle')}</Label>
                                <Input value={pageTitle} onChange={(e) => setPageTitle(e.target.value)} required />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.confluence.parentPageId')}</Label>
                                <Input value={parentId} onChange={(e) => setParentId(e.target.value)} />
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.pageBodyMarkdown')}</Label>
                            <Textarea
                                rows={5}
                                value={contentMarkdown}
                                onChange={(e) => setContentMarkdown(e.target.value)}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateModalOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={creating} data-testid="submit-create-confluence-page">
                                {creating ? t('common.creating') : t('enterpriseIntegrations.confluence.createPage')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Cached Preview Modal */}
            <Dialog open={Boolean(previewData)} onOpenChange={(o) => !o && setPreviewData(null)}>
                <DialogContent
                    className="max-h-[85dvh] max-w-2xl"
                    header={
                        <DialogHeader>
                            <DialogTitle className="flex flex-wrap items-center gap-2">
                                <span>{previewData?.title}</span>
                                {previewData?.cached && (
                                    <Badge variant="outline" className="text-[10px]">
                                        {t('enterpriseIntegrations.confluence.cachedBadge')}
                                    </Badge>
                                )}
                            </DialogTitle>
                            <DialogDescription className="font-mono text-xs">
                                {previewData?.space_key} · v{previewData?.version}
                            </DialogDescription>
                        </DialogHeader>
                    }
                >
                    {previewData && (
                        <div className="space-y-3 text-sm">
                            <pre className="whitespace-pre-wrap rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-3 font-sans text-xs text-[var(--text-primary)]">
                                {previewData.plain_text || previewData.markdown}
                            </pre>
                            <div className="flex justify-end">
                                <Button variant="outline" size="sm" asChild>
                                    <a href={previewData.url} target="_blank" rel="noreferrer">
                                        <span>{t('integrations.slots.openExternal')}</span>
                                        <ExternalLink className="ml-1.5 h-3.5 w-3.5" />
                                    </a>
                                </Button>
                            </div>
                        </div>
                    )}
                </DialogContent>
            </Dialog>
        </div>
    );
}
