import { router } from '@inertiajs/react';
import { Download, FileText, Paperclip, Trash2, Upload } from 'lucide-react';
import { useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import type { AttachmentDto } from '@/types/issue';

function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function AttachmentLightbox({
    issueId,
    attachments,
    canEdit,
    onUpdated,
}: {
    issueId: number;
    attachments: AttachmentDto[];
    canEdit: boolean;
    onUpdated?: () => void;
}) {
    const { t } = useTranslation();
    const inputRef = useRef<HTMLInputElement>(null);
    const [uploading, setUploading] = useState(false);
    const [active, setActive] = useState<AttachmentDto | null>(null);

    const uploadFile = (file: File) => {
        setUploading(true);
        router.post(
            `/issues/${issueId}/attachments`,
            { file },
            {
                forceFormData: true,
                preserveState: true,
                preserveScroll: true,
                onSuccess: onUpdated,
                onFinish: () => setUploading(false),
            },
        );
    };

    const handleFileChange = (e: React.ChangeEvent<HTMLInputElement>) => {
        const file = e.target.files?.[0];
        if (file) uploadFile(file);
        e.target.value = '';
    };

    const deleteAttachment = (id: number) => {
        router.delete(`/attachments/${id}`, { preserveState: true, preserveScroll: true, onSuccess: onUpdated });
    };

    return (
        <div className="space-y-2.5">
            <div className="flex items-center justify-between">
                <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    <Paperclip className="h-3.5 w-3.5" />
                    <span>
                        {t('issues.attachments')} ({attachments.length})
                    </span>
                </h3>
                {canEdit && (
                    <div>
                        <input ref={inputRef} type="file" className="hidden" onChange={handleFileChange} />
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            disabled={uploading}
                            onClick={() => inputRef.current?.click()}
                            data-testid="upload-attachment-btn"
                            className="h-7 gap-1 text-xs"
                        >
                            <Upload className="h-3.5 w-3.5" />
                            <span>{uploading ? t('common.loading') : t('issues.uploadFile')}</span>
                        </Button>
                    </div>
                )}
            </div>

            {attachments.length > 0 && (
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

            <Dialog open={Boolean(active)} onOpenChange={(o) => !o && setActive(null)}>
                <DialogContent className="max-w-3xl" data-testid="attachment-lightbox">
                    {active && (
                        <>
                            <DialogHeader>
                                <DialogTitle className="flex items-center justify-between gap-3 pr-6">
                                    <span className="truncate text-sm">{active.filename}</span>
                                    <Button asChild size="sm" variant="outline" className="h-7 gap-1 text-xs shrink-0">
                                        <a href={active.download_url}>
                                            <Download className="h-3.5 w-3.5" />
                                            <span>{t('common.download')}</span>
                                        </a>
                                    </Button>
                                </DialogTitle>
                            </DialogHeader>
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
                        </>
                    )}
                </DialogContent>
            </Dialog>
        </div>
    );
}
