import { docsProjectName, isUntitled } from '@/lib/docsApi';
import { Link } from '@inertiajs/react';
import { AlertTriangle, BadgeCheck, Lock } from 'lucide-react';
import { type ReactNode, type RefObject, useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';
import {
    fetchPagePreview,
    getCachedPagePreview,
    type PageLinkPreviewResult,
    parseInternalDocPageId,
} from '@/lib/docsPreviewCache';
import { getInitials } from '@/lib/utils';
import { DocPageIcon } from '@/components/icons/DocsIcons';

const HOVER_INTENT_DELAY_MS = 250;
const HOVER_CLOSE_DELAY_MS = 160;

export function PagePreviewCardContent({
    loading,
    result,
    onNavigate,
}: {
    loading: boolean;
    result: PageLinkPreviewResult | null;
    onNavigate?: () => void;
}) {
    const { t, locale } = useTranslation();

    if (loading && !result) {
        return (
            <div className="space-y-2.5" data-testid="page-link-preview-loading">
                <div className="flex items-center gap-2">
                    <Skeleton className="h-4 w-4 rounded" />
                    <Skeleton className="h-4 w-44" />
                </div>
                <div className="flex items-center gap-1.5">
                    <Skeleton className="h-4 w-20 rounded" />
                    <Skeleton className="h-4 w-16 rounded" />
                </div>
                <Skeleton className="h-3 w-full" />
                <Skeleton className="h-3 w-4/5" />
                <div className="flex items-center gap-2 pt-1">
                    <Skeleton className="h-5 w-5 rounded-full" />
                    <Skeleton className="h-3 w-28" />
                </div>
            </div>
        );
    }

    if (!result || result.status === 'restricted') {
        return (
            <div
                className="flex items-center gap-2 py-1 text-xs text-[var(--text-muted)]"
                data-testid="page-link-preview-restricted"
                data-restricted="true"
            >
                <Lock className="h-3.5 w-3.5 shrink-0" />
                <span>{t('docs.linkPreview.restricted')}</span>
            </div>
        );
    }

    if (result.status === 'error') {
        return (
            <div className="text-xs text-[var(--text-muted)]" data-testid="page-link-preview-error">
                {t('docs.linkPreview.unavailable')}
            </div>
        );
    }

    const page = result.data;
    const formattedDate = page.updated_at
        ? new Date(page.updated_at).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US', {
              month: 'short',
              day: 'numeric',
              year: 'numeric',
          })
        : '';

    return (
        <div className="space-y-2.5" data-testid={`page-link-preview-${page.id}`}>
            <div className="flex items-start gap-2">
                {page.icon_emoji ? (
                    <span className="mt-0.5 text-base leading-none">{page.icon_emoji}</span>
                ) : (
                    <DocPageIcon className="mt-0.5 h-4 w-4 shrink-0" />
                )}
                <Link
                    href={page.url}
                    onClick={onNavigate}
                    className="line-clamp-2 text-sm font-semibold leading-snug text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
                >
                    {isUntitled(page.title) ? t('docs.untitled') : page.title}
                </Link>
            </div>

            <div className="flex flex-wrap items-center gap-1.5">
                {page.space && (
                    <Badge variant="default" className="max-w-[11rem] truncate text-[11px] font-medium">
                        {page.space.icon_emoji && <span className="mr-0.5">{page.space.icon_emoji}</span>}
                        <span className="truncate">{docsProjectName(page.space, t)}</span>
                    </Badge>
                )}
                {page.verification_status === 'verified' && (
                    <Badge variant="success" className="text-[11px]" data-testid="page-preview-verified-badge">
                        <BadgeCheck className="h-3 w-3" />
                        {t('docs.verification.verifiedBadge')}
                    </Badge>
                )}
                {page.verification_status === 'needs_review' && (
                    <Badge variant="warning" className="text-[11px]" data-testid="page-preview-needs-review-badge">
                        <AlertTriangle className="h-3 w-3" />
                        {t('docs.verification.needsReviewBadge')}
                    </Badge>
                )}
            </div>

            {page.excerpt && (
                <p className="line-clamp-3 text-xs leading-relaxed text-[var(--text-secondary)]">{page.excerpt}</p>
            )}

            <div className="flex items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2 text-[11px] text-[var(--text-muted)]">
                <div className="flex min-w-0 items-center gap-1.5">
                    {page.owner ? (
                        <>
                            <Avatar className="h-4 w-4">
                                {page.owner.avatar_url && (
                                    <AvatarImage src={page.owner.avatar_url} alt={page.owner.name} />
                                )}
                                <AvatarFallback className="text-[8px]">{getInitials(page.owner.name)}</AvatarFallback>
                            </Avatar>
                            <span className="truncate">{page.owner.name}</span>
                        </>
                    ) : (
                        <span>{t('docs.linkPreview.unknownOwner')}</span>
                    )}
                </div>
                {formattedDate && <span className="shrink-0">{formattedDate}</span>}
            </div>
        </div>
    );
}

export function PageLinkPreviewPopover({
    pageId,
    children,
    disabled = false,
}: {
    pageId: number | null;
    children: ReactNode;
    disabled?: boolean;
}) {
    const [open, setOpen] = useState(false);
    const [loading, setLoading] = useState(false);
    const [result, setResult] = useState<PageLinkPreviewResult | null>(() =>
        pageId ? getCachedPagePreview(pageId) : null,
    );

    const openTimerRef = useRef<number | null>(null);
    const closeTimerRef = useRef<number | null>(null);

    const clearTimers = useCallback(() => {
        if (openTimerRef.current !== null) {
            window.clearTimeout(openTimerRef.current);
            openTimerRef.current = null;
        }
        if (closeTimerRef.current !== null) {
            window.clearTimeout(closeTimerRef.current);
            closeTimerRef.current = null;
        }
    }, []);

    useEffect(() => {
        setResult(pageId ? getCachedPagePreview(pageId) : null);
        return () => clearTimers();
    }, [pageId, clearTimers]);

    const loadPreview = useCallback(async () => {
        if (!pageId || pageId <= 0) return;
        const cached = getCachedPagePreview(pageId);
        if (cached) {
            setResult(cached);
            setLoading(false);
            return;
        }
        setLoading(true);
        const res = await fetchPagePreview(pageId);
        setResult(res);
        setLoading(false);
    }, [pageId]);

    const scheduleOpen = useCallback(() => {
        if (disabled || !pageId || pageId <= 0) return;
        if (closeTimerRef.current !== null) {
            window.clearTimeout(closeTimerRef.current);
            closeTimerRef.current = null;
        }
        if (open) return;
        if (openTimerRef.current !== null) {
            window.clearTimeout(openTimerRef.current);
        }
        openTimerRef.current = window.setTimeout(() => {
            openTimerRef.current = null;
            setOpen(true);
            void loadPreview();
        }, HOVER_INTENT_DELAY_MS);
    }, [disabled, pageId, open, loadPreview]);

    const scheduleClose = useCallback(() => {
        if (openTimerRef.current !== null) {
            window.clearTimeout(openTimerRef.current);
            openTimerRef.current = null;
        }
        if (closeTimerRef.current !== null) {
            window.clearTimeout(closeTimerRef.current);
        }
        closeTimerRef.current = window.setTimeout(() => {
            closeTimerRef.current = null;
            setOpen(false);
        }, HOVER_CLOSE_DELAY_MS);
    }, []);

    if (disabled || !pageId || pageId <= 0) {
        return <>{children}</>;
    }

    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                if (!next) {
                    clearTimers();
                    setOpen(false);
                }
            }}
        >
            <PopoverTrigger asChild>
                <span
                    className="inline-flex max-w-full align-middle"
                    onMouseEnter={scheduleOpen}
                    onMouseLeave={scheduleClose}
                    onFocus={scheduleOpen}
                    onBlur={scheduleClose}
                >
                    {children}
                </span>
            </PopoverTrigger>
            <PopoverContent
                align="start"
                side="bottom"
                sideOffset={6}
                className="w-80 p-3.5"
                onOpenAutoFocus={(e) => e.preventDefault()}
                onCloseAutoFocus={(e) => e.preventDefault()}
                onMouseEnter={() => {
                    if (closeTimerRef.current !== null) {
                        window.clearTimeout(closeTimerRef.current);
                        closeTimerRef.current = null;
                    }
                }}
                onMouseLeave={scheduleClose}
            >
                <PagePreviewCardContent loading={loading} result={result} onNavigate={() => setOpen(false)} />
            </PopoverContent>
        </Popover>
    );
}

type ActiveAnchorPreview = {
    pageId: number;
    top: number;
    left: number;
};

export function ContainerPageLinkPreview({
    containerRef,
    disabled = false,
}: {
    containerRef: RefObject<HTMLElement | null>;
    disabled?: boolean;
}) {
    const [active, setActive] = useState<ActiveAnchorPreview | null>(null);
    const [loading, setLoading] = useState(false);
    const [result, setResult] = useState<PageLinkPreviewResult | null>(null);
    const openTimerRef = useRef<number | null>(null);
    const closeTimerRef = useRef<number | null>(null);
    const activeAnchorRef = useRef<HTMLAnchorElement | null>(null);

    const clearTimers = useCallback(() => {
        if (openTimerRef.current !== null) {
            window.clearTimeout(openTimerRef.current);
            openTimerRef.current = null;
        }
        if (closeTimerRef.current !== null) {
            window.clearTimeout(closeTimerRef.current);
            closeTimerRef.current = null;
        }
    }, []);

    const closeNow = useCallback(() => {
        clearTimers();
        activeAnchorRef.current = null;
        setActive(null);
    }, [clearTimers]);

    const scheduleClose = useCallback(() => {
        if (openTimerRef.current !== null) {
            window.clearTimeout(openTimerRef.current);
            openTimerRef.current = null;
        }
        if (closeTimerRef.current !== null) {
            window.clearTimeout(closeTimerRef.current);
        }
        closeTimerRef.current = window.setTimeout(() => {
            closeTimerRef.current = null;
            activeAnchorRef.current = null;
            setActive(null);
        }, HOVER_CLOSE_DELAY_MS);
    }, []);

    useEffect(() => {
        if (disabled) {
            closeNow();
            return;
        }
        const el = containerRef.current;
        if (!el) return;

        const handleTargetEnter = (target: EventTarget | null) => {
            if (!(target instanceof Element)) return;
            const anchor = target.closest('a[href]');
            if (!(anchor instanceof HTMLAnchorElement)) return;
            if (anchor.closest('[data-page-embed]')) return;
            const pageId = parseInternalDocPageId(anchor.getAttribute('href'));
            if (!pageId) return;

            if (closeTimerRef.current !== null) {
                window.clearTimeout(closeTimerRef.current);
                closeTimerRef.current = null;
            }
            if (activeAnchorRef.current === anchor && active?.pageId === pageId) {
                return;
            }
            if (openTimerRef.current !== null) {
                window.clearTimeout(openTimerRef.current);
            }

            openTimerRef.current = window.setTimeout(() => {
                openTimerRef.current = null;
                activeAnchorRef.current = anchor;
                const rect = anchor.getBoundingClientRect();
                const cardWidth = 320;
                const left = Math.max(12, Math.min(rect.left, window.innerWidth - cardWidth - 12));
                const top = Math.min(rect.bottom + 6, window.innerHeight - 220);
                setActive({ pageId, top, left });
                const cached = getCachedPagePreview(pageId);
                if (cached) {
                    setResult(cached);
                    setLoading(false);
                } else {
                    setResult(null);
                    setLoading(true);
                    void fetchPagePreview(pageId).then((res) => {
                        setResult(res);
                        setLoading(false);
                    });
                }
            }, HOVER_INTENT_DELAY_MS);
        };

        const handleTargetLeave = (event: MouseEvent | FocusEvent) => {
            const target = event.target;
            if (!(target instanceof Element)) return;
            const anchor = target.closest('a[href]');
            if (!anchor) return;
            const related = event.relatedTarget;
            if (related instanceof Element && anchor.contains(related)) return;
            scheduleClose();
        };

        const onMouseOver = (e: MouseEvent) => handleTargetEnter(e.target);
        const onMouseOut = (e: MouseEvent) => handleTargetLeave(e);
        const onFocusIn = (e: FocusEvent) => handleTargetEnter(e.target);
        const onFocusOut = (e: FocusEvent) => handleTargetLeave(e);

        el.addEventListener('mouseover', onMouseOver);
        el.addEventListener('mouseout', onMouseOut);
        el.addEventListener('focusin', onFocusIn);
        el.addEventListener('focusout', onFocusOut);

        return () => {
            el.removeEventListener('mouseover', onMouseOver);
            el.removeEventListener('mouseout', onMouseOut);
            el.removeEventListener('focusin', onFocusIn);
            el.removeEventListener('focusout', onFocusOut);
            clearTimers();
        };
    }, [containerRef, disabled, active?.pageId, clearTimers, closeNow, scheduleClose]);

    if (!active || typeof document === 'undefined') {
        return null;
    }

    return createPortal(
        <div
            role="dialog"
            aria-label="Page preview"
            style={{ top: active.top, left: active.left }}
            className="fixed z-50 w-80 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3.5 text-[var(--text-primary)] shadow-[var(--shadow-md)] outline-none"
            onMouseEnter={() => {
                if (closeTimerRef.current !== null) {
                    window.clearTimeout(closeTimerRef.current);
                    closeTimerRef.current = null;
                }
            }}
            onMouseLeave={scheduleClose}
        >
            <PagePreviewCardContent loading={loading} result={result} onNavigate={closeNow} />
        </div>,
        document.body,
    );
}
