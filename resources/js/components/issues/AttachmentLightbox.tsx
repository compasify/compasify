import { router } from '@inertiajs/react';
import {
    ChevronDown,
    ChevronRight,
    CornerDownLeft,
    Download,
    FileText,
    Globe,
    MapPin,
    Paperclip,
    Plus,
    Trash2,
    Upload,
    X,
} from 'lucide-react';
import { lazy, Suspense, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import type { ProofingAnnotation } from '@/components/proofing/ProofingLightbox';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { uploadFile } from './uploadFile';
import type { AttachmentDto } from '@/types/issue';

const ProofingLightbox = lazy(() =>
    import('@/components/proofing/ProofingLightbox').then((m) => ({ default: m.ProofingLightbox })),
);

function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function isHttpUrl(raw: string): boolean {
    const trimmed = raw.trim();
    if (!trimmed) return false;
    try {
        const parsed = new URL(trimmed);
        return (parsed.protocol === 'http:' || parsed.protocol === 'https:') && Boolean(parsed.hostname);
    } catch {
        return false;
    }
}

export function AttachmentLightbox({
    issueId,
    attachments,
    canEdit,
    canLink = false,
    maxUploadBytes,
    defaultAdding = null,
    defaultAddingNonce = 0,
    onUpdated,
    onWebLinkAdded,
}: {
    issueId: number;
    attachments: AttachmentDto[];
    canEdit: boolean;
    canLink?: boolean;
    maxUploadBytes?: number;
    defaultAdding?: 'file' | 'link' | null;
    defaultAddingNonce?: number;
    onUpdated?: () => void;
    onWebLinkAdded?: () => void;
}) {
    const { t } = useTranslation();
    const rootRef = useRef<HTMLDivElement>(null);
    const inputRef = useRef<HTMLInputElement>(null);
    const [uploading, setUploading] = useState(false);
    const [isDragging, setIsDragging] = useState(false);
    const [expanded, setExpanded] = useState(true);
    const [panelOpen, setPanelOpen] = useState(Boolean(defaultAdding));
    const [activeTab, setActiveTab] = useState<'file' | 'link'>(defaultAdding === 'link' ? 'link' : 'file');
    const [linkUrl, setLinkUrl] = useState('');
    const [linkTitle, setLinkTitle] = useState('');
    const [linkError, setLinkError] = useState('');
    const [submittingLink, setSubmittingLink] = useState(false);
    const [active, setActive] = useState<AttachmentDto | null>(null);
    const [proofingMode, setProofingMode] = useState(false);
    const [proofingAnnotations, setProofingAnnotations] = useState<ProofingAnnotation[]>([]);

    useEffect(() => {
        setExpanded(true);
        setPanelOpen(false);
    }, [issueId]);

    useEffect(() => {
        if (defaultAdding) {
            setLinkError('');
            setExpanded(true);
            setActiveTab(defaultAdding === 'link' && canLink ? 'link' : 'file');
            setPanelOpen(true);
        }
    }, [defaultAdding, defaultAddingNonce, issueId, canLink]);

    useEffect(() => {
        if (!active || !proofingMode) return;
        let cancelled = false;
        void fetch(`/attachments/${active.id}/proofing`, { headers: { Accept: 'application/json' } })
            .then((res) => (res.ok ? res.json() : null))
            .then((data) => {
                if (!cancelled && data && Array.isArray(data.annotations)) {
                    setProofingAnnotations(data.annotations);
                }
            })
            .catch(() => {});
        return () => {
            cancelled = true;
        };
    }, [active, proofingMode]);

    const uploadFiles = async (files: FileList | File[]) => {
        const list = Array.from(files);
        if (list.length === 0) return;
        setUploading(true);
        setPanelOpen(false);
        let uploaded = 0;
        for (const file of list) {
            const result = await uploadFile({
                url: `/issues/${issueId}/attachments`,
                field: 'file',
                file,
                maxBytes: maxUploadBytes,
                t,
            });
            if (result.ok) uploaded += 1;
            else toast.error(t('issues.uploadFailed', { name: file.name, reason: result.reason }));
        }
        setUploading(false);
        if (uploaded === 0) return;
        if (onUpdated) onUpdated();
        else router.reload({ only: ['attachments', 'activities'] });
    };

    const uploadRef = useRef(uploadFiles);
    uploadRef.current = uploadFiles;

    useEffect(() => {
        if (!canEdit) return;
        const handlePaste = (event: ClipboardEvent) => {
            const files = event.clipboardData?.files;
            // Copying cells or text can also carry a picture of it; that paste belongs to the focused field.
            if (event.defaultPrevented || !files?.length || event.clipboardData?.getData('text/plain')) return;
            const dialogs = document.querySelectorAll('[role="dialog"][data-state="open"]');
            const topDialog = dialogs[dialogs.length - 1];
            if (topDialog && !topDialog.contains(rootRef.current)) return;
            event.preventDefault();
            void uploadRef.current(files);
        };
        document.addEventListener('paste', handlePaste);
        return () => document.removeEventListener('paste', handlePaste);
    }, [canEdit]);

    const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
        if (e.target.files && e.target.files.length > 0) {
            void uploadFiles(e.target.files);
        }
        e.target.value = '';
    };

    const handleDrop = (e: React.DragEvent<HTMLDivElement>) => {
        e.preventDefault();
        e.stopPropagation();
        setIsDragging(false);
        if (!canEdit) return;
        if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
            setExpanded(true);
            void uploadFiles(e.dataTransfer.files);
        }
    };

    const submitWebLink = (e: React.FormEvent) => {
        e.preventDefault();
        const trimmedUrl = linkUrl.trim();
        if (!isHttpUrl(trimmedUrl)) {
            setLinkError(t('issues.webLinkInvalidUrl'));
            return;
        }
        setLinkError('');
        setSubmittingLink(true);
        router.post(
            `/issues/${issueId}/web-links`,
            { url: trimmedUrl, title: linkTitle.trim() || undefined },
            {
                preserveState: true,
                preserveScroll: true,
                onSuccess: () => {
                    setLinkUrl('');
                    setLinkTitle('');
                    setLinkError('');
                    setPanelOpen(false);
                    onWebLinkAdded?.();
                    onUpdated?.();
                },
                onError: (errors) => {
                    setLinkError(Object.values(errors).join(' ') || t('issues.webLinkFailed'));
                },
                onFinish: () => setSubmittingLink(false),
            },
        );
    };

    const deleteAttachment = (id: number) => {
        router.delete(`/attachments/${id}`, { preserveState: true, preserveScroll: true, onSuccess: onUpdated });
    };

    const canAddAnything = canEdit || canLink;

    return (
        <TooltipProvider>
            <div
                ref={rootRef}
                className={`space-y-2.5 rounded-md transition-colors ${
                    isDragging
                        ? 'bg-[var(--accent-subtle)]/40 ring-2 ring-dashed ring-[var(--accent-primary)] p-2 -m-2'
                        : ''
                }`}
                onDragOver={(e) => {
                    if (!canEdit) return;
                    e.preventDefault();
                    if (!isDragging) setIsDragging(true);
                }}
                onDragLeave={(e) => {
                    if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                        setIsDragging(false);
                    }
                }}
                onDrop={handleDrop}
            >
                <div className="flex items-center justify-between gap-2">
                    <button
                        type="button"
                        data-testid="attachments-toggle-btn"
                        aria-expanded={expanded}
                        onClick={() => setExpanded((prev) => !prev)}
                        className="inline-flex cursor-pointer items-center gap-1.5 rounded py-0.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)]"
                    >
                        <Paperclip className="h-3.5 w-3.5" />
                        <span>
                            {t('issues.attachments')} ({attachments.length})
                        </span>
                        {expanded ? (
                            <ChevronDown className="size-3.5 print:hidden" />
                        ) : (
                            <ChevronRight className="size-3.5 print:hidden" />
                        )}
                    </button>
                    {canAddAnything && (
                        <div className="flex items-center gap-1 print:hidden">
                            <input ref={inputRef} type="file" multiple className="hidden" onChange={handleFileChange} />
                            <Popover
                                open={panelOpen}
                                onOpenChange={(open) => {
                                    setLinkError('');
                                    if (open) {
                                        setExpanded(true);
                                        if (!canEdit && canLink) {
                                            setActiveTab('link');
                                        } else if (canEdit && !canLink) {
                                            setActiveTab('file');
                                        }
                                    }
                                    setPanelOpen(open);
                                }}
                            >
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <PopoverTrigger asChild>
                                            <Button
                                                type="button"
                                                variant={panelOpen ? 'secondary' : 'ghost'}
                                                size="icon"
                                                data-testid="add-attachment-toggle"
                                                aria-label={t('issues.addAttachment')}
                                                aria-expanded={panelOpen}
                                                className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                            >
                                                {panelOpen ? (
                                                    <X className="h-3.5 w-3.5" />
                                                ) : (
                                                    <Plus className="h-3.5 w-3.5" />
                                                )}
                                            </Button>
                                        </PopoverTrigger>
                                    </TooltipTrigger>
                                    <TooltipContent>{t('issues.addAttachment')}</TooltipContent>
                                </Tooltip>

                                <PopoverContent
                                    align="end"
                                    sideOffset={6}
                                    data-testid="attachment-add-panel"
                                    className="w-[380px] max-w-[calc(100vw-2rem)] space-y-3 p-3"
                                >
                                    {canEdit && canLink && (
                                        <div
                                            role="tablist"
                                            className="grid grid-cols-2 rounded-md bg-[var(--bg-subtle)] p-0.5 text-xs"
                                        >
                                            <button
                                                type="button"
                                                role="tab"
                                                aria-selected={activeTab === 'file'}
                                                data-testid="attachment-tab-upload"
                                                onClick={() => setActiveTab('file')}
                                                className={`cursor-pointer rounded px-2.5 py-1.5 font-medium transition-colors ${
                                                    activeTab === 'file'
                                                        ? 'bg-[var(--bg-canvas)] text-[var(--text-primary)] shadow-xs'
                                                        : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                                                }`}
                                            >
                                                {t('issues.attachmentTabs.uploadFiles')}
                                            </button>
                                            <button
                                                type="button"
                                                role="tab"
                                                aria-selected={activeTab === 'link'}
                                                data-testid="attachment-tab-link"
                                                onClick={() => {
                                                    setLinkError('');
                                                    setActiveTab('link');
                                                }}
                                                className={`cursor-pointer rounded px-2.5 py-1.5 font-medium transition-colors ${
                                                    activeTab === 'link'
                                                        ? 'bg-[var(--bg-canvas)] text-[var(--text-primary)] shadow-xs'
                                                        : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                                                }`}
                                            >
                                                {t('issues.attachmentTabs.addLink')}
                                            </button>
                                        </div>
                                    )}

                                    {activeTab === 'file' && canEdit ? (
                                        <div
                                            data-testid="attachment-dropzone"
                                            onDragOver={(e) => {
                                                e.preventDefault();
                                                if (!isDragging) setIsDragging(true);
                                            }}
                                            onDrop={handleDrop}
                                            className={`flex flex-col items-center justify-center gap-2 rounded-md border border-dashed px-4 py-6 text-center transition-colors ${
                                                isDragging
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                                                    : 'border-[var(--border-default)] bg-[var(--bg-surface)]/60'
                                            }`}
                                        >
                                            <Button
                                                type="button"
                                                variant="outline"
                                                size="sm"
                                                disabled={uploading}
                                                onClick={() => inputRef.current?.click()}
                                                data-testid="upload-attachment-btn"
                                                className="h-8 gap-1.5 text-xs"
                                            >
                                                <Upload className="h-3.5 w-3.5" />
                                                <span>{uploading ? t('common.loading') : t('issues.uploadFile')}</span>
                                            </Button>
                                            <p className="text-xs text-[var(--text-muted)]">
                                                {isDragging
                                                    ? t('issues.attachmentDropActive')
                                                    : t('issues.attachmentDragHint')}
                                            </p>
                                        </div>
                                    ) : (
                                        canLink && (
                                            <form
                                                onSubmit={submitWebLink}
                                                className="space-y-2.5"
                                                data-testid="attachment-add-link-form"
                                            >
                                                <div className="relative flex items-center">
                                                    <Globe className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                    <Input
                                                        type="url"
                                                        value={linkUrl}
                                                        onChange={(e) => {
                                                            setLinkUrl(e.target.value);
                                                            if (linkError) setLinkError('');
                                                        }}
                                                        placeholder={t('issues.attachmentLinkPlaceholder')}
                                                        aria-label={t('issues.webLinkUrlLabel')}
                                                        data-testid="attachment-web-link-url-input"
                                                        className="h-9 pr-9 pl-8 text-xs"
                                                        autoFocus
                                                        required
                                                    />
                                                    <button
                                                        type="submit"
                                                        disabled={!linkUrl.trim() || submittingLink}
                                                        aria-label={t('common.add')}
                                                        data-testid="attachment-web-link-submit-btn"
                                                        className="absolute right-1.5 inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded bg-[var(--bg-subtle)] text-[var(--text-secondary)] transition-colors hover:bg-[var(--accent-subtle)] hover:text-[var(--accent-fg)] disabled:cursor-not-allowed disabled:opacity-40"
                                                    >
                                                        <CornerDownLeft className="h-3.5 w-3.5" />
                                                    </button>
                                                </div>
                                                <div className="space-y-1">
                                                    <Label
                                                        htmlFor={`attachment-link-title-${issueId}`}
                                                        className="text-[11px] font-medium text-[var(--text-muted)]"
                                                    >
                                                        {t('issues.attachmentDisplayNameLabel')}
                                                    </Label>
                                                    <Input
                                                        id={`attachment-link-title-${issueId}`}
                                                        value={linkTitle}
                                                        onChange={(e) => setLinkTitle(e.target.value)}
                                                        placeholder={t('issues.webLinkTitlePlaceholder')}
                                                        data-testid="attachment-web-link-title-input"
                                                        className="h-8 text-xs"
                                                        maxLength={255}
                                                    />
                                                </div>
                                                {linkError && (
                                                    <p role="alert" className="text-[11px] text-[var(--danger-fg)]">
                                                        {linkError}
                                                    </p>
                                                )}
                                            </form>
                                        )
                                    )}
                                </PopoverContent>
                            </Popover>
                        </div>
                    )}
                </div>

                {expanded && attachments.length > 0 && (
                    <div className="grid gap-2.5 sm:grid-cols-3">
                        {attachments.map((att) => {
                            const isImage = att.mime_type.startsWith('image/');
                            return (
                                <div
                                    key={att.id}
                                    data-testid={`attachment-card-${att.id}`}
                                    className="group relative overflow-hidden rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)]"
                                >
                                    <button
                                        type="button"
                                        onClick={() => setActive(att)}
                                        className="flex h-24 w-full items-center justify-center overflow-hidden bg-[var(--bg-subtle)] cursor-pointer"
                                    >
                                        {isImage ? (
                                            <img
                                                src={att.url}
                                                alt={att.filename}
                                                className="h-full w-full object-cover transition-transform group-hover:scale-105"
                                            />
                                        ) : (
                                            <FileText className="h-8 w-8 text-[var(--text-muted)]" />
                                        )}
                                    </button>
                                    <div className="flex items-center justify-between gap-1.5 px-2.5 py-1.5 text-xs">
                                        <button
                                            type="button"
                                            onClick={() => setActive(att)}
                                            className="min-w-0 flex-1 text-left cursor-pointer"
                                        >
                                            <p className="truncate font-medium text-[var(--text-primary)]">
                                                {att.filename}
                                            </p>
                                            <p className="text-[10px] text-[var(--text-muted)]">
                                                {formatBytes(att.size_bytes)}
                                            </p>
                                        </button>
                                        {canEdit && (
                                            <button
                                                type="button"
                                                onClick={() => deleteAttachment(att.id)}
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </button>
                                        )}
                                    </div>
                                </div>
                            );
                        })}
                    </div>
                )}

                <Dialog
                    open={Boolean(active)}
                    onOpenChange={(o) => {
                        if (!o) {
                            setActive(null);
                            setProofingMode(false);
                            setProofingAnnotations([]);
                        }
                    }}
                >
                    <DialogContent
                        className={proofingMode ? 'max-w-5xl' : 'max-w-3xl'}
                        data-testid="attachment-lightbox"
                    >
                        {active && (
                            <>
                                <DialogHeader>
                                    <DialogTitle className="flex items-center justify-between gap-3 pr-6">
                                        <span className="truncate text-sm">{active.filename}</span>
                                        <div className="flex items-center gap-2 shrink-0">
                                            {active.mime_type.startsWith('image/') && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant={proofingMode ? 'default' : 'outline'}
                                                    className="h-7 gap-1 text-xs"
                                                    onClick={() => setProofingMode((prev) => !prev)}
                                                >
                                                    <MapPin className="h-3.5 w-3.5" />
                                                    <span>
                                                        {proofingMode
                                                            ? t('proofingHub.previewTab')
                                                            : t('proofingHub.proofingTab')}
                                                    </span>
                                                </Button>
                                            )}
                                            <Button asChild size="sm" variant="outline" className="h-7 gap-1 text-xs">
                                                <a href={active.download_url}>
                                                    <Download className="h-3.5 w-3.5" />
                                                    <span>{t('common.download')}</span>
                                                </a>
                                            </Button>
                                        </div>
                                    </DialogTitle>
                                </DialogHeader>
                                {proofingMode && active.mime_type.startsWith('image/') ? (
                                    <Suspense
                                        fallback={
                                            <div className="py-12 text-center text-xs text-[var(--text-muted)]">
                                                {t('common.loading')}
                                            </div>
                                        }
                                    >
                                        <ProofingLightbox
                                            attachmentId={active.id}
                                            assetUrl={active.url}
                                            filename={active.filename}
                                            annotations={proofingAnnotations}
                                        />
                                    </Suspense>
                                ) : (
                                    <div className="flex max-h-[70vh] items-center justify-center overflow-auto rounded-md bg-[var(--bg-subtle)] p-2">
                                        {active.mime_type.startsWith('image/') ? (
                                            <img
                                                src={active.url}
                                                alt={active.filename}
                                                className="max-h-[65vh] object-contain"
                                            />
                                        ) : active.mime_type === 'application/pdf' ? (
                                            <iframe
                                                src={active.url}
                                                title={active.filename}
                                                className="h-[65vh] w-full rounded"
                                            />
                                        ) : (
                                            <div className="py-12 text-center space-y-3">
                                                <FileText className="mx-auto h-12 w-12 text-[var(--text-muted)]" />
                                                <p className="text-sm text-[var(--text-secondary)]">
                                                    {active.filename} ({formatBytes(active.size_bytes)})
                                                </p>
                                                <Button asChild size="sm">
                                                    <a href={active.download_url}>{t('common.download')}</a>
                                                </Button>
                                            </div>
                                        )}
                                    </div>
                                )}
                            </>
                        )}
                    </DialogContent>
                </Dialog>
            </div>
        </TooltipProvider>
    );
}
