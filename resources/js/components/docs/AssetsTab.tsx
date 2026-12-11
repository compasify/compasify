import { Copy, Download, FileIcon, Film, Trash2, Upload } from 'lucide-react';
import { useRef, useState } from 'react';
import { toast } from 'sonner';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { docsRequest, docsUpload, formatBytes } from '@/lib/docsApi';
import type { PageAssetDto } from '@/types/docs';

export function AssetsTab({
    pageId,
    assets,
    canEdit,
    onAssetsChange,
}: {
    pageId: number;
    assets: PageAssetDto[];
    canEdit: boolean;
    onAssetsChange: (assets: PageAssetDto[]) => void;
}) {
    const { t } = useTranslation();
    const inputRef = useRef<HTMLInputElement>(null);
    const [uploading, setUploading] = useState(false);
    const [pendingDelete, setPendingDelete] = useState<PageAssetDto | null>(null);

    const copyUrl = async (asset: PageAssetDto) => {
        try {
            await navigator.clipboard.writeText(new URL(asset.url, window.location.origin).toString());
            toast.success(t('docs.assets.urlCopied'));
        } catch {
            toast.error(t('docs.errors.generic'));
        }
    };

    const upload = async (files: File[]) => {
        setUploading(true);
        let next = assets;
        for (const file of files) {
            if (file.size > 16 * 1024 * 1024) {
                toast.error(t('docs.assets.tooLarge'));
                continue;
            }
            const res = await docsUpload<PageAssetDto>(`/docs/${pageId}/assets`, file);
            if (res.ok && res.data) next = [res.data, ...next];
            else toast.error(res.message ?? t('docs.assets.uploadFailed'));
        }
        setUploading(false);
        onAssetsChange(next);
    };

    const confirmDelete = async () => {
        if (!pendingDelete) return;
        const target = pendingDelete;
        setPendingDelete(null);
        const res = await docsRequest('DELETE', `/docs/${pageId}/assets/${target.id}`);
        if (res.ok) {
            onAssetsChange(assets.filter((a) => a.id !== target.id));
            toast.success(t('docs.assets.deleted'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    return (
        <div className="space-y-3" data-testid="doc-assets-tab">
            {canEdit && (
                <>
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="w-full"
                        disabled={uploading}
                        onClick={() => inputRef.current?.click()}
                    >
                        <Upload className="h-3.5 w-3.5" />
                        {uploading ? t('docs.assets.uploading') : t('docs.assets.upload')}
                    </Button>
                    <input
                        ref={inputRef}
                        type="file"
                        multiple
                        className="hidden"
                        onChange={(e) => {
                            const files = Array.from(e.target.files ?? []);
                            e.target.value = '';
                            if (files.length > 0) void upload(files);
                        }}
                    />
                </>
            )}
            {assets.length === 0 ? (
                <p className="py-6 text-center text-xs text-[var(--text-muted)]">{t('docs.assets.empty')}</p>
            ) : (
                <ul className="grid grid-cols-2 gap-2">
                    {assets.map((asset) => (
                        <li
                            key={asset.id}
                            className="group overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]"
                            data-testid={`doc-asset-${asset.id}`}
                        >
                            <div className="flex h-20 items-center justify-center bg-[var(--bg-subtle)]">
                                {asset.kind === 'image' ? (
                                    <img
                                        src={asset.url}
                                        alt={asset.filename}
                                        loading="lazy"
                                        className="h-full w-full object-cover"
                                    />
                                ) : asset.kind === 'video' ? (
                                    <Film className="h-6 w-6 text-[var(--text-muted)]" />
                                ) : (
                                    <FileIcon className="h-6 w-6 text-[var(--text-muted)]" />
                                )}
                            </div>
                            <div className="space-y-1 p-1.5">
                                <p
                                    className="truncate text-[11px] font-medium text-[var(--text-primary)]"
                                    title={asset.filename}
                                >
                                    {asset.filename}
                                </p>
                                <div className="flex items-center justify-between">
                                    <span className="text-[10px] text-[var(--text-muted)]">
                                        {formatBytes(asset.size_bytes)}
                                    </span>
                                    <div className="flex items-center">
                                        <Tooltip>
                                            <TooltipTrigger asChild>
                                                <button
                                                    type="button"
                                                    aria-label={t('docs.assets.copyUrl')}
                                                    onClick={() => void copyUrl(asset)}
                                                    className="flex h-6 w-6 cursor-pointer items-center justify-center rounded text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                                >
                                                    <Copy className="h-3 w-3" />
                                                </button>
                                            </TooltipTrigger>
                                            <TooltipContent>{t('docs.assets.copyUrl')}</TooltipContent>
                                        </Tooltip>
                                        <Tooltip>
                                            <TooltipTrigger asChild>
                                                <a
                                                    href={asset.download_url}
                                                    aria-label={t('docs.assets.download')}
                                                    className="flex h-6 w-6 items-center justify-center rounded text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                                >
                                                    <Download className="h-3 w-3" />
                                                </a>
                                            </TooltipTrigger>
                                            <TooltipContent>{t('docs.assets.download')}</TooltipContent>
                                        </Tooltip>
                                        {canEdit && (
                                            <Tooltip>
                                                <TooltipTrigger asChild>
                                                    <button
                                                        type="button"
                                                        aria-label={t('common.delete')}
                                                        onClick={() => setPendingDelete(asset)}
                                                        data-testid={`doc-asset-delete-${asset.id}`}
                                                        className="flex h-6 w-6 cursor-pointer items-center justify-center rounded text-[var(--danger-fg)] hover:bg-[var(--bg-hover)]"
                                                    >
                                                        <Trash2 className="h-3 w-3" />
                                                    </button>
                                                </TooltipTrigger>
                                                <TooltipContent>{t('common.delete')}</TooltipContent>
                                            </Tooltip>
                                        )}
                                    </div>
                                </div>
                            </div>
                        </li>
                    ))}
                </ul>
            )}

            <AlertDialog open={pendingDelete !== null} onOpenChange={(o) => !o && setPendingDelete(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.assets.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('docs.assets.deleteDesc', { name: pendingDelete?.filename ?? '' })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void confirmDelete()}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}
