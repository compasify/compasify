import { router } from '@inertiajs/react';
import { Check, ChevronLeft, ChevronRight, ExternalLink, LoaderCircle, Search } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';
import {
    PROJECT_BACKGROUND_GRADIENTS,
    PROJECT_BACKGROUND_PHOTOS,
    PROJECT_BACKGROUND_SOLID_COLORS,
} from './projectViews';

const PHOTOS_PER_PAGE = 8;

export function SetBackgroundDialog({
    project,
    open,
    onOpenChange,
}: {
    project: Project;
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const { t } = useTranslation();
    const [photoQuery, setPhotoQuery] = useState('');
    const [page, setPage] = useState(0);
    const [savingKey, setSavingKey] = useState<string | null>(null);
    const [uploading, setUploading] = useState(false);
    const [dragging, setDragging] = useState(false);
    const fileInputRef = useRef<HTMLInputElement>(null);

    useEffect(() => {
        if (open) {
            setPhotoQuery('');
            setPage(0);
        }
    }, [open]);

    const filteredPhotos = useMemo(() => {
        const q = photoQuery.trim().toLowerCase();
        if (!q) return PROJECT_BACKGROUND_PHOTOS;
        return PROJECT_BACKGROUND_PHOTOS.filter(
            (photo) => photo.label.toLowerCase().includes(q) || photo.tags.toLowerCase().includes(q),
        );
    }, [photoQuery]);

    const totalPages = Math.max(1, Math.ceil(filteredPhotos.length / PHOTOS_PER_PAGE));
    const clampedPage = Math.min(page, totalPages - 1);
    const pagePhotos = filteredPhotos.slice(
        clampedPage * PHOTOS_PER_PAGE,
        clampedPage * PHOTOS_PER_PAGE + PHOTOS_PER_PAGE,
    );

    const busy = savingKey !== null || uploading;
    const currentBg = project.background?.trim() || null;

    const applyBackground = (background: string | null, keyTag: string) => {
        if (busy) return;
        setSavingKey(keyTag);
        router.patch(
            `/projects/${project.id}/settings`,
            { background },
            {
                preserveScroll: true,
                showProgress: false,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('projects.background.invalidHex'));
                },
                onFinish: () => setSavingKey(null),
            },
        );
    };

    const uploadCustomImage = (file: File | null | undefined) => {
        if (!file || busy) return;
        if (!file.type.startsWith('image/')) {
            toast.error(t('projects.header.uploadImageInvalid'));
            return;
        }
        if (file.size > 5 * 1024 * 1024) {
            toast.error(t('projects.background.uploadImageTooLarge'));
            return;
        }
        setUploading(true);
        router.post(
            `/projects/${project.id}/background`,
            { background: file },
            {
                forceFormData: true,
                preserveScroll: true,
                showProgress: false,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
                onFinish: () => {
                    setUploading(false);
                    if (fileInputRef.current) {
                        fileInputRef.current.value = '';
                    }
                },
            },
        );
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                className="flex max-h-[85dvh] max-w-[368px] flex-col gap-0 overflow-hidden p-0"
                data-testid="project-background-dialog"
            >
                <DialogHeader className="shrink-0 px-4 pt-4 pb-2 pr-10">
                    <DialogTitle className="text-[15px] font-semibold text-[var(--text-primary)]">
                        {t('projects.background.title')}
                    </DialogTitle>
                    <DialogDescription className="sr-only">{t('projects.background.desc')}</DialogDescription>
                </DialogHeader>

                <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-4 pb-4">
                    {/* Photos by Unsplash */}
                    <section className="space-y-2.5">
                        <div className="flex items-center gap-1 text-xs text-[var(--text-secondary)]">
                            <span>{t('projects.background.photosBy')}</span>
                            <a
                                href="https://unsplash.com"
                                target="_blank"
                                rel="noopener noreferrer"
                                className="inline-flex items-center gap-0.5 font-medium text-[var(--accent-fg)] underline underline-offset-2"
                            >
                                <span>Unsplash</span>
                                <ExternalLink className="size-3" />
                            </a>
                        </div>

                        <div className="relative">
                            <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                            <input
                                type="search"
                                value={photoQuery}
                                onChange={(e) => {
                                    setPhotoQuery(e.target.value);
                                    setPage(0);
                                }}
                                placeholder={t('projects.background.searchPhotos')}
                                data-testid="project-bg-photo-search"
                                className="h-9 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] pr-3 pl-8 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] transition-colors focus:border-[var(--focus-ring)] focus:ring-1 focus:ring-[var(--focus-ring)] focus:outline-none"
                            />
                        </div>

                        {pagePhotos.length === 0 ? (
                            <p className="py-6 text-center text-xs text-[var(--text-muted)]">{t('common.noResults')}</p>
                        ) : (
                            <div className="grid grid-cols-4 gap-2">
                                {pagePhotos.map((photo) => {
                                    const bgValue = `photo:${photo.id}`;
                                    const selected = currentBg?.toLowerCase() === bgValue;
                                    const isSavingThis = savingKey === bgValue;
                                    return (
                                        <button
                                            key={photo.id}
                                            type="button"
                                            disabled={busy}
                                            onClick={() => applyBackground(bgValue, bgValue)}
                                            aria-label={photo.label}
                                            aria-pressed={selected}
                                            data-testid={`project-bg-photo-${photo.id}`}
                                            style={{ background: photo.fallbackBg }}
                                            className={`group relative aspect-[4/3] w-full cursor-pointer overflow-hidden rounded-md transition-transform hover:scale-[1.03] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] disabled:cursor-wait ${
                                                selected
                                                    ? 'ring-2 ring-[var(--accent-primary)] ring-offset-2 ring-offset-[var(--bg-elevated)]'
                                                    : 'border border-black/10'
                                            }`}
                                        >
                                            <img
                                                src={photo.thumb}
                                                alt={photo.label}
                                                loading="lazy"
                                                className="h-full w-full object-cover"
                                            />
                                            {isSavingThis ? (
                                                <span className="absolute inset-0 flex items-center justify-center bg-black/40 text-white">
                                                    <LoaderCircle className="size-3.5 animate-spin" />
                                                </span>
                                            ) : selected ? (
                                                <span className="absolute inset-0 flex items-center justify-center bg-black/20 text-white">
                                                    <Check className="size-4 drop-shadow" />
                                                </span>
                                            ) : null}
                                        </button>
                                    );
                                })}
                            </div>
                        )}

                        <div className="flex items-center justify-between pt-0.5 text-xs">
                            <button
                                type="button"
                                disabled={clampedPage <= 0}
                                onClick={() => setPage((p) => Math.max(0, p - 1))}
                                data-testid="project-bg-photos-prev"
                                className="inline-flex cursor-pointer items-center gap-1 rounded px-1.5 py-1 font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:cursor-default disabled:opacity-40 disabled:hover:bg-transparent"
                            >
                                <ChevronLeft className="size-3.5" />
                                <span>{t('projects.background.previous')}</span>
                            </button>
                            <button
                                type="button"
                                disabled={clampedPage >= totalPages - 1}
                                onClick={() => setPage((p) => Math.min(totalPages - 1, p + 1))}
                                data-testid="project-bg-photos-next"
                                className="inline-flex cursor-pointer items-center gap-1 rounded px-1.5 py-1 font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:cursor-default disabled:opacity-40 disabled:hover:bg-transparent"
                            >
                                <span>{t('projects.background.next')}</span>
                                <ChevronRight className="size-3.5" />
                            </button>
                        </div>

                        <p className="text-[11px] leading-snug text-[var(--text-muted)]">
                            {t('projects.background.unsplashNotice')}
                        </p>
                    </section>

                    {/* Solid colors */}
                    <section className="space-y-2">
                        <h3 className="text-xs font-semibold text-[var(--text-secondary)]">
                            {t('projects.background.solidColors')}
                        </h3>
                        <div className="flex flex-wrap items-center gap-2">
                            {PROJECT_BACKGROUND_SOLID_COLORS.map((swatch) => {
                                const selected = currentBg?.toUpperCase() === swatch.hex.toUpperCase();
                                const isSavingThis = savingKey === swatch.hex;
                                return (
                                    <button
                                        key={swatch.hex}
                                        type="button"
                                        disabled={busy}
                                        onClick={() => applyBackground(swatch.hex, swatch.hex)}
                                        aria-label={swatch.label}
                                        aria-pressed={selected}
                                        data-testid={`project-bg-solid-${swatch.hex.slice(1)}`}
                                        style={{ backgroundColor: swatch.hex }}
                                        className={`relative inline-flex size-9 cursor-pointer items-center justify-center rounded-md border border-black/10 transition-transform hover:scale-105 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] disabled:cursor-wait ${
                                            selected
                                                ? 'ring-2 ring-[var(--accent-primary)] ring-offset-2 ring-offset-[var(--bg-elevated)]'
                                                : ''
                                        }`}
                                    >
                                        {isSavingThis ? (
                                            <LoaderCircle className="size-3.5 animate-spin text-[#172B4D]" />
                                        ) : selected ? (
                                            <Check className="size-4 text-[#172B4D]" />
                                        ) : null}
                                    </button>
                                );
                            })}
                        </div>
                    </section>

                    {/* Gradients */}
                    <section className="space-y-2">
                        <h3 className="text-xs font-semibold text-[var(--text-secondary)]">
                            {t('projects.background.gradients')}
                        </h3>
                        <div className="flex flex-wrap items-center gap-2">
                            {PROJECT_BACKGROUND_GRADIENTS.map((preset) => {
                                const selected = currentBg?.toLowerCase() === preset.key;
                                const isSavingThis = savingKey === preset.key;
                                return (
                                    <button
                                        key={preset.key}
                                        type="button"
                                        disabled={busy}
                                        onClick={() => applyBackground(preset.key, preset.key)}
                                        aria-label={t(preset.labelKey)}
                                        aria-pressed={selected}
                                        data-testid={`project-bg-preset-${preset.key}`}
                                        style={{ background: preset.swatch }}
                                        className={`relative inline-flex size-9 cursor-pointer items-center justify-center rounded-md border border-black/5 transition-transform hover:scale-105 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] disabled:cursor-wait ${
                                            selected
                                                ? 'ring-2 ring-[var(--accent-primary)] ring-offset-2 ring-offset-[var(--bg-elevated)]'
                                                : ''
                                        }`}
                                    >
                                        {isSavingThis ? (
                                            <LoaderCircle className="size-3.5 animate-spin text-white drop-shadow" />
                                        ) : selected ? (
                                            <Check className="size-4 text-white drop-shadow" />
                                        ) : null}
                                    </button>
                                );
                            })}
                        </div>
                    </section>

                    {/* Custom images */}
                    <section className="space-y-2">
                        <h3 className="text-xs font-semibold text-[var(--text-secondary)]">
                            {t('projects.background.customImages')}
                        </h3>
                        <p className="text-[11px] leading-snug text-[var(--text-muted)]">
                            {t('projects.background.customImageHint')}
                        </p>
                        <input
                            ref={fileInputRef}
                            type="file"
                            accept="image/png,image/jpeg,image/webp,image/gif"
                            className="hidden"
                            data-testid="project-bg-file-input"
                            onChange={(e) => uploadCustomImage(e.target.files?.[0])}
                        />
                        <div
                            role="button"
                            tabIndex={0}
                            data-testid="project-bg-dropzone"
                            onClick={() => !busy && fileInputRef.current?.click()}
                            onKeyDown={(e) => {
                                if ((e.key === 'Enter' || e.key === ' ') && !busy) {
                                    e.preventDefault();
                                    fileInputRef.current?.click();
                                }
                            }}
                            onDragOver={(e) => {
                                e.preventDefault();
                                if (!busy) setDragging(true);
                            }}
                            onDragLeave={(e) => {
                                e.preventDefault();
                                setDragging(false);
                            }}
                            onDrop={(e) => {
                                e.preventDefault();
                                setDragging(false);
                                if (!busy) uploadCustomImage(e.dataTransfer.files?.[0]);
                            }}
                            className={`flex cursor-pointer flex-col items-center justify-center rounded-lg border border-dashed px-3 py-4 text-center transition-colors ${
                                dragging
                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                                    : 'border-[var(--border-strong)] bg-[var(--bg-surface)]/40 hover:border-[var(--accent-primary)] hover:bg-[var(--bg-hover)]/40'
                            }`}
                        >
                            {uploading ? (
                                <span className="inline-flex items-center gap-2 text-xs font-medium text-[var(--text-secondary)]">
                                    <LoaderCircle className="size-3.5 animate-spin text-[var(--accent-primary)]" />
                                    {t('projects.header.uploadImageUploading')}
                                </span>
                            ) : (
                                <>
                                    <span className="text-xs font-medium text-[var(--accent-fg)] underline underline-offset-2">
                                        {t('projects.header.uploadImageLink')}
                                    </span>
                                    <span className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                                        {t('projects.header.uploadImageHint')}
                                    </span>
                                </>
                            )}
                        </div>
                    </section>
                </div>

                {/* Sticky footer: Remove background */}
                <div className="shrink-0 border-t border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-4 py-2.5">
                    <button
                        type="button"
                        disabled={!currentBg || busy}
                        onClick={() => applyBackground(null, 'none')}
                        data-testid="project-bg-preset-none"
                        className="flex h-8 w-full cursor-pointer items-center justify-center gap-1.5 rounded-md text-[13px] font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:cursor-default disabled:text-[var(--text-muted)]/60 disabled:hover:bg-transparent"
                    >
                        {savingKey === 'none' && <LoaderCircle className="size-3.5 animate-spin" />}
                        <span>{t('projects.background.removeBackground')}</span>
                    </button>
                </div>
            </DialogContent>
        </Dialog>
    );
}
