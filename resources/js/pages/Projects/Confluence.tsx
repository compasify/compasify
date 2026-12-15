import { Head, Link, router } from '@inertiajs/react';
import {
    BookOpen,
    Check,
    Copy,
    Download,
    ExternalLink,
    FileArchive,
    FileText,
    FileUp,
    Plus,
    Search,
    Trash2,
} from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { PageImportModal } from '@/components/docs/PageImportModal';
import { TipTapRenderer } from '@/components/editor/TipTapEditor';
import { EmptyState } from '@/components/empty/EmptyState';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { docsRequest } from '@/lib/docsApi';
import type {
    ConfluenceImportBatchDto,
    ConfluenceInstanceDto,
    ConfluenceSpaceMappingDto,
    ImportedDocDraftDto,
    IssueConfluenceLinkDto,
    WikiPageSummaryDto,
} from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';

interface ProjectLinkedPageDto extends IssueConfluenceLinkDto {
    issue_key?: string | null;
    issue_summary?: string | null;
}

export default function ProjectConfluence({
    project,
    canAdminister = false,
    confluenceInstances = [],
    spaceMappings = [],
    linkedPages = [],
    importBatches = [],
    drafts = [],
}: {
    project: Project;
    canAdminister?: boolean;
    confluenceInstances?: ConfluenceInstanceDto[];
    spaceMappings?: ConfluenceSpaceMappingDto[];
    linkedPages?: ProjectLinkedPageDto[];
    importBatches?: ConfluenceImportBatchDto[];
    drafts?: ImportedDocDraftDto[];
}) {
    const { t } = useTranslation();

    const [selectedInstanceId, setSelectedInstanceId] = useState<string>(
        spaceMappings[0]?.confluence_instance_id
            ? String(spaceMappings[0].confluence_instance_id)
            : confluenceInstances[0]?.id
              ? String(confluenceInstances[0].id)
              : '',
    );

    // Space mapping form
    const [mapSpaceKey, setMapSpaceKey] = useState('');
    const [mapSpaceName, setMapSpaceName] = useState('');
    const [mapAutoLink, setMapAutoLink] = useState(true);
    const [savingMapping, setSavingMapping] = useState(false);

    // CQL search
    const [cqlQuery, setCqlQuery] = useState('');
    const [searching, setSearching] = useState(false);
    const [searchResults, setSearchResults] = useState<WikiPageSummaryDto[]>([]);

    // Import dialog
    const [importOpen, setImportOpen] = useState(false);
    const [archiveImportOpen, setArchiveImportOpen] = useState(false);
    const [importInstanceId, setImportInstanceId] = useState(selectedInstanceId);
    const [importSpaceKey, setImportSpaceKey] = useState(spaceMappings[0]?.space_key ?? '');
    const [importing, setImporting] = useState(false);
    const [importError, setImportError] = useState<string | null>(null);

    // Draft viewer dialog
    const [activeDraft, setActiveDraft] = useState<ImportedDocDraftDto | null>(null);
    const [copiedMd, setCopiedMd] = useState(false);

    const showInertiaError = (errors: Record<string, string | undefined>) => {
        const first = Object.values(errors)[0];
        const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
        toast.error(msg);
        return msg;
    };

    const addSpaceMapping = (e: React.FormEvent) => {
        e.preventDefault();
        if (!selectedInstanceId || !mapSpaceKey.trim()) return;
        setSavingMapping(true);
        router.post(
            `/projects/${project.id}/confluence/space-mappings`,
            {
                confluence_instance_id: Number(selectedInstanceId),
                space_key: mapSpaceKey.trim(),
                space_name: mapSpaceName.trim() || null,
                auto_link_enabled: mapAutoLink,
            },
            {
                preserveScroll: true,
                onFinish: () => setSavingMapping(false),
                onSuccess: () => {
                    setMapSpaceKey('');
                    setMapSpaceName('');
                },
                onError: (errors) => {
                    showInertiaError(errors);
                },
            },
        );
    };

    const runCqlSearch = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!selectedInstanceId || !cqlQuery.trim()) return;
        setSearching(true);
        try {
            const url = `/projects/${project.id}/confluence/search?instance_id=${encodeURIComponent(selectedInstanceId)}&q=${encodeURIComponent(cqlQuery.trim())}`;
            const res = await fetch(url, { headers: { Accept: 'application/json' } });
            const data = (await res.json().catch(() => null)) as
                | { pages?: WikiPageSummaryDto[]; message?: string }
                | WikiPageSummaryDto[]
                | null;
            if (res.ok && data) {
                const pages = Array.isArray(data) ? data : (data.pages ?? []);
                setSearchResults(pages);
            } else {
                const msg = data && !Array.isArray(data) && data.message ? data.message : t('errors.serverErrorTitle');
                toast.error(msg);
            }
        } catch {
            toast.error(t('errors.serverErrorTitle'));
        } finally {
            setSearching(false);
        }
    };

    const runImport = (e: React.FormEvent) => {
        e.preventDefault();
        if (!importInstanceId || !importSpaceKey.trim()) return;
        setImporting(true);
        setImportError(null);
        router.post(
            `/projects/${project.id}/confluence/import`,
            {
                confluence_instance_id: Number(importInstanceId),
                space_key: importSpaceKey.trim(),
            },
            {
                preserveScroll: true,
                onFinish: () => setImporting(false),
                onSuccess: () => setImportOpen(false),
                onError: (errors) => {
                    setImportError(showInertiaError(errors));
                },
            },
        );
    };

    const [promotingDraftId, setPromotingDraftId] = useState<number | null>(null);
    const [promotingBatchId, setPromotingBatchId] = useState<number | null>(null);

    const promoteDraft = async (draft: ImportedDocDraftDto) => {
        setPromotingDraftId(draft.id);
        const res = await docsRequest<{ page: { id: number; title: string; url: string }; created: boolean }>(
            'POST',
            `/projects/${project.id}/confluence/drafts/${draft.id}/promote`,
            {},
        );
        setPromotingDraftId(null);
        if (res.ok && res.data) {
            const url = res.data.page.url;
            toast.success(res.data.created ? t('docs.confluence.promoted') : t('docs.confluence.alreadyPromoted'), {
                action: { label: t('docs.confluence.openDoc'), onClick: () => router.visit(url) },
            });
        } else {
            toast.error(res.message ?? t('errors.serverErrorTitle'));
        }
    };

    const promoteBatch = async (batch: ConfluenceImportBatchDto) => {
        setPromotingBatchId(batch.id);
        const res = await docsRequest<{ pages: { id: number; title: string; url: string }[] }>(
            'POST',
            `/projects/${project.id}/confluence/batches/${batch.id}/promote`,
            {},
        );
        setPromotingBatchId(null);
        if (res.ok && res.data) {
            toast.success(t('docs.confluence.batchPromoted', { count: res.data.pages.length }), {
                action: {
                    label: t('docs.confluence.openDocs'),
                    onClick: () => router.visit(`/projects/${project.id}/docs`),
                },
            });
        } else {
            toast.error(res.message ?? t('errors.serverErrorTitle'));
        }
    };

    const copyMarkdown = async (text: string) => {
        try {
            await navigator.clipboard.writeText(text);
            setCopiedMd(true);
            setTimeout(() => setCopiedMd(false), 1800);
        } catch {
            // Clipboard unavailable
        }
    };

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('enterpriseIntegrations.sidebar.confluence')}`} />
            <div className="space-y-6" data-testid="project-confluence-page">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                            <BookOpen className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('enterpriseIntegrations.sidebar.confluence')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-muted)]">
                            {t('enterpriseIntegrations.confluence.spaceMappingsDesc')}
                        </p>
                    </div>
                    {canAdminister && (
                        <div className="flex flex-wrap items-center gap-2">
                            <Button
                                type="button"
                                variant="outline"
                                onClick={() => setArchiveImportOpen(true)}
                                data-testid="open-confluence-archive-import-btn"
                            >
                                <FileArchive className="mr-1.5 h-4 w-4" />
                                {t('docs.import.confluenceArchiveMode')}
                            </Button>
                            <Button
                                type="button"
                                onClick={() => {
                                    setImportInstanceId(
                                        selectedInstanceId ||
                                            (confluenceInstances[0]?.id ? String(confluenceInstances[0].id) : ''),
                                    );
                                    setImportSpaceKey(spaceMappings[0]?.space_key ?? '');
                                    setImportError(null);
                                    setImportOpen(true);
                                }}
                                disabled={confluenceInstances.length === 0}
                                data-testid="open-confluence-import-btn"
                            >
                                <Download className="mr-1.5 h-4 w-4" />
                                {t('enterpriseIntegrations.confluence.importButton')}
                            </Button>
                        </div>
                    )}
                </div>

                {/* Space Mappings */}
                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">
                            {t('enterpriseIntegrations.confluence.spaceMappingsTitle')}
                        </CardTitle>
                        <CardDescription>{t('enterpriseIntegrations.confluence.spaceMappingsDesc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        {canAdminister && confluenceInstances.length > 0 && (
                            <form onSubmit={addSpaceMapping} className="grid gap-3 sm:grid-cols-4">
                                <Select value={selectedInstanceId} onValueChange={setSelectedInstanceId}>
                                    <SelectTrigger>
                                        <SelectValue
                                            placeholder={t('enterpriseIntegrations.confluence.instanceLabel')}
                                        />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {confluenceInstances.map((inst) => (
                                            <SelectItem key={inst.id} value={String(inst.id)}>
                                                {inst.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                                <Input
                                    value={mapSpaceKey}
                                    onChange={(e) => setMapSpaceKey(e.target.value)}
                                    placeholder={t('enterpriseIntegrations.confluence.spaceKey')}
                                    required
                                />
                                <Input
                                    value={mapSpaceName}
                                    onChange={(e) => setMapSpaceName(e.target.value)}
                                    placeholder={t('enterpriseIntegrations.confluence.spaceName')}
                                />
                                <div className="flex items-center justify-between gap-2">
                                    <label className="flex items-center gap-1.5 text-xs">
                                        <Switch checked={mapAutoLink} onCheckedChange={setMapAutoLink} />
                                        <span className="truncate">
                                            {t('enterpriseIntegrations.confluence.autoLinkEnabled')}
                                        </span>
                                    </label>
                                    <Button type="submit" size="sm" disabled={savingMapping}>
                                        <Plus className="mr-1 h-3.5 w-3.5" />
                                        {t('enterpriseIntegrations.confluence.addSpaceMapping')}
                                    </Button>
                                </div>
                            </form>
                        )}

                        {spaceMappings.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('enterpriseIntegrations.confluence.noSpaceMappings')}
                            </p>
                        ) : (
                            <div className="flex flex-wrap gap-2">
                                {spaceMappings.map((m) => (
                                    <div
                                        key={m.id}
                                        className="inline-flex items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                                    >
                                        <span className="font-mono font-semibold text-[var(--accent-fg)]">
                                            {m.space_key}
                                        </span>
                                        {m.space_name && (
                                            <span className="text-[var(--text-secondary)]">{m.space_name}</span>
                                        )}
                                        {canAdminister && (
                                            <button
                                                type="button"
                                                aria-label={t('common.delete')}
                                                onClick={() =>
                                                    router.delete(
                                                        `/projects/${project.id}/confluence/space-mappings/${m.id}`,
                                                        {
                                                            preserveScroll: true,
                                                            onError: (errors) => {
                                                                showInertiaError(errors);
                                                            },
                                                        },
                                                    )
                                                }
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </button>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {/* CQL Search */}
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Search className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('enterpriseIntegrations.confluence.cqlSearchTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        <form onSubmit={(e) => void runCqlSearch(e)} className="flex flex-wrap gap-2">
                            {confluenceInstances.length > 0 && (
                                <Select value={selectedInstanceId} onValueChange={setSelectedInstanceId}>
                                    <SelectTrigger className="w-52">
                                        <SelectValue
                                            placeholder={t('enterpriseIntegrations.confluence.instanceLabel')}
                                        />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {confluenceInstances.map((inst) => (
                                            <SelectItem key={inst.id} value={String(inst.id)}>
                                                {inst.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            )}
                            <Input
                                value={cqlQuery}
                                onChange={(e) => setCqlQuery(e.target.value)}
                                placeholder={t('enterpriseIntegrations.confluence.cqlPlaceholder')}
                                className="flex-1 min-w-[220px]"
                                data-testid="confluence-cql-input"
                            />
                            <Button type="submit" disabled={searching || !selectedInstanceId}>
                                <Search className="mr-1.5 h-4 w-4" />
                                {t('enterpriseIntegrations.confluence.searchPages')}
                            </Button>
                        </form>

                        {searchResults.length > 0 && (
                            <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]">
                                {searchResults.map((pg) => (
                                    <a
                                        key={pg.id}
                                        href={pg.url}
                                        target="_blank"
                                        rel="noreferrer"
                                        className="flex items-center justify-between gap-3 px-3 py-2 text-xs hover:bg-[var(--bg-hover)]"
                                    >
                                        <div className="min-w-0">
                                            <div className="flex items-center gap-2">
                                                <Badge variant="outline" className="font-mono text-[10px]">
                                                    {pg.space_key}
                                                </Badge>
                                                <span className="truncate font-semibold text-[var(--text-primary)]">
                                                    {pg.title}
                                                </span>
                                            </div>
                                            {pg.excerpt && (
                                                <p className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]">
                                                    {pg.excerpt}
                                                </p>
                                            )}
                                        </div>
                                        <ExternalLink className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                    </a>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {/* Linked Issue Pages */}
                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">
                            {t('enterpriseIntegrations.confluence.linkedPagesTitle')} ({linkedPages.length})
                        </CardTitle>
                    </CardHeader>
                    <CardContent>
                        {linkedPages.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('enterpriseIntegrations.confluence.noLinkedPages')}
                            </p>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)]">
                                {linkedPages.map((lp) => (
                                    <div key={lp.id} className="flex items-center justify-between gap-3 py-2 text-xs">
                                        <div className="min-w-0 flex items-center gap-2">
                                            <Badge variant="outline" className="font-mono text-[10px]">
                                                {lp.space_key}
                                            </Badge>
                                            {lp.issue_key && (
                                                <Link
                                                    href={`/browse/${lp.issue_key}`}
                                                    className="font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                                >
                                                    {lp.issue_key}
                                                </Link>
                                            )}
                                            <a
                                                href={lp.page_url}
                                                target="_blank"
                                                rel="noreferrer"
                                                className="truncate font-medium text-[var(--text-primary)] hover:underline"
                                            >
                                                {lp.title}
                                            </a>
                                        </div>
                                        <a
                                            href={lp.page_url}
                                            target="_blank"
                                            rel="noreferrer"
                                            className="text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                        >
                                            <ExternalLink className="h-3.5 w-3.5" />
                                        </a>
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>

                {/* Imported Drafts & Batches */}
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <FileText className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>
                                {t('enterpriseIntegrations.confluence.importedDraftsTitle')} ({drafts.length})
                            </span>
                        </CardTitle>
                        {importBatches.length > 0 && (
                            <CardDescription>
                                {importBatches
                                    .slice(0, 3)
                                    .map(
                                        (b) =>
                                            `${b.space_key}: ${t('enterpriseIntegrations.confluence.pagesImported', { count: b.pages_imported })}`,
                                    )
                                    .join(' · ')}
                            </CardDescription>
                        )}
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {importBatches.length > 0 && (
                            <div className="flex flex-wrap gap-2" data-testid="confluence-batches">
                                {importBatches.map((b) => (
                                    <div
                                        key={b.id}
                                        className="flex items-center gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                                    >
                                        <span className="font-mono font-semibold text-[var(--text-primary)]">
                                            {b.space_key}
                                        </span>
                                        <span className="text-[var(--text-muted)]">
                                            {t('enterpriseIntegrations.confluence.pagesImported', {
                                                count: b.pages_imported,
                                            })}
                                        </span>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            className="h-7 gap-1"
                                            disabled={promotingBatchId === b.id}
                                            onClick={() => void promoteBatch(b)}
                                            data-testid={`promote-batch-btn-${b.id}`}
                                        >
                                            <FileUp className="h-3.5 w-3.5" />
                                            {promotingBatchId === b.id
                                                ? t('docs.confluence.promoting')
                                                : t('docs.confluence.promoteAll')}
                                        </Button>
                                    </div>
                                ))}
                            </div>
                        )}
                        {drafts.length === 0 ? (
                            <EmptyState
                                variant="generic"
                                title={t('enterpriseIntegrations.confluence.importedDraftsTitle')}
                                description={t('enterpriseIntegrations.confluence.noDrafts')}
                            />
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)]">
                                {drafts.map((d) => (
                                    <div
                                        key={d.id}
                                        className="flex flex-wrap items-center justify-between gap-3 py-2.5 text-xs"
                                        data-testid={`imported-draft-row-${d.id}`}
                                    >
                                        <div className="min-w-0">
                                            <p className="truncate font-semibold text-[var(--text-primary)]">
                                                {d.title}
                                            </p>
                                            <p className="truncate font-mono text-[11px] text-[var(--text-muted)]">
                                                #{d.external_page_id} · {d.source_url}
                                            </p>
                                        </div>
                                        <div className="flex items-center gap-2">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                onClick={() => setActiveDraft(d)}
                                                data-testid={`view-draft-btn-${d.id}`}
                                            >
                                                {t('enterpriseIntegrations.confluence.viewDraft')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="gap-1"
                                                disabled={promotingDraftId === d.id}
                                                onClick={() => void promoteDraft(d)}
                                                data-testid={`promote-draft-btn-${d.id}`}
                                            >
                                                <FileUp className="h-3.5 w-3.5" />
                                                {promotingDraftId === d.id
                                                    ? t('docs.confluence.promoting')
                                                    : t('docs.confluence.promote')}
                                            </Button>
                                        </div>
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            </div>

            {/* Importer Dialog */}
            <Dialog open={importOpen} onOpenChange={setImportOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('enterpriseIntegrations.confluence.importTitle')}</DialogTitle>
                        <DialogDescription>
                            {t('enterpriseIntegrations.confluence.spaceMappingsDesc')}
                        </DialogDescription>
                    </DialogHeader>
                    <form onSubmit={runImport} className="space-y-4">
                        {importError && (
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {importError}
                            </div>
                        )}
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.instanceLabel')}</Label>
                            <Select value={importInstanceId} onValueChange={setImportInstanceId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {confluenceInstances.map((inst) => (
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
                                value={importSpaceKey}
                                onChange={(e) => setImportSpaceKey(e.target.value)}
                                placeholder="ENG"
                                required
                                data-testid="import-space-key-input"
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setImportOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={importing} data-testid="submit-confluence-import-btn">
                                {importing
                                    ? t('enterpriseIntegrations.confluence.importRunning')
                                    : t('enterpriseIntegrations.confluence.importButton')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Draft Viewer Dialog */}
            <Dialog open={Boolean(activeDraft)} onOpenChange={(o) => !o && setActiveDraft(null)}>
                <DialogContent
                    className="max-h-[85dvh] max-w-3xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>{activeDraft?.title}</DialogTitle>
                        </DialogHeader>
                    }
                >
                    {activeDraft && (
                        <div className="flex flex-wrap gap-2 pb-4">
                            <Button
                                type="button"
                                size="sm"
                                className="gap-1"
                                disabled={promotingDraftId === activeDraft.id}
                                onClick={() => void promoteDraft(activeDraft)}
                                data-testid="promote-draft-dialog-btn"
                            >
                                <FileUp className="h-3.5 w-3.5" />
                                {promotingDraftId === activeDraft.id
                                    ? t('docs.confluence.promoting')
                                    : t('docs.confluence.promote')}
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => void copyMarkdown(activeDraft.content_markdown)}
                            >
                                {copiedMd ? (
                                    <Check className="mr-1.5 h-3.5 w-3.5 text-[var(--success-fg)]" />
                                ) : (
                                    <Copy className="mr-1.5 h-3.5 w-3.5" />
                                )}
                                {copiedMd ? t('common.copied') : t('agile.releases.copyMarkdown')}
                            </Button>
                        </div>
                    )}
                    {activeDraft && (
                        <Tabs defaultValue="tiptap" className="w-full">
                            <TabsList>
                                <TabsTrigger value="tiptap">
                                    {t('enterpriseIntegrations.confluence.tabTiptap')}
                                </TabsTrigger>
                                <TabsTrigger value="markdown">
                                    {t('enterpriseIntegrations.confluence.tabMarkdown')}
                                </TabsTrigger>
                                <TabsTrigger value="html">{t('enterpriseIntegrations.confluence.tabHtml')}</TabsTrigger>
                                <TabsTrigger value="text">{t('enterpriseIntegrations.confluence.tabText')}</TabsTrigger>
                            </TabsList>
                            <TabsContent
                                value="tiptap"
                                className="rounded-md border border-[var(--border-default)] p-4"
                            >
                                <TipTapRenderer
                                    doc={activeDraft.content_json}
                                    fallbackText={activeDraft.content_stripped}
                                />
                            </TabsContent>
                            <TabsContent value="markdown">
                                <pre className="max-h-96 overflow-auto rounded-md bg-[var(--bg-subtle)] p-3 font-mono text-xs whitespace-pre-wrap">
                                    {activeDraft.content_markdown}
                                </pre>
                            </TabsContent>
                            <TabsContent value="html">
                                <pre className="max-h-96 overflow-auto rounded-md bg-[var(--bg-subtle)] p-3 font-mono text-xs whitespace-pre-wrap">
                                    {activeDraft.content_html}
                                </pre>
                            </TabsContent>
                            <TabsContent value="text">
                                <pre className="max-h-96 overflow-auto rounded-md bg-[var(--bg-subtle)] p-3 text-xs whitespace-pre-wrap">
                                    {activeDraft.content_stripped}
                                </pre>
                            </TabsContent>
                        </Tabs>
                    )}
                </DialogContent>
            </Dialog>
            {/* Offline Space Archive Importer */}
            <PageImportModal
                open={archiveImportOpen}
                onOpenChange={setArchiveImportOpen}
                mode="confluence_archive"
                space={{
                    scope: 'project',
                    project: {
                        id: project.id,
                        key: project.key,
                        name: project.name,
                        avatar_color: project.avatar_color,
                        avatar_url: project.avatar_url,
                    },
                }}
            />
        </ProjectLayout>
    );
}
