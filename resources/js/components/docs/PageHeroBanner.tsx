import { Link } from '@inertiajs/react';
import {
    AArrowDown,
    AlignCenter,
    AlignLeft,
    BadgeCheck,
    Check,
    ChevronDown,
    ChevronRight,
    CircleDashed,
    Clock,
    ImageIcon,
    LoaderCircle,
    MoveHorizontal,
    MoveVertical,
    Search,
    ShieldCheck,
    Smile,
    Trash2,
    TrendingUp,
    Upload,
    X,
} from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { PROJECT_BACKGROUND_PHOTOS } from '@/components/shell/projectViews';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { docsUpload, isUntitled } from '@/lib/docsApi';
import type { PageAssetDto, PageBannerStatus, PageCoverWidth, PageTitleAlign, PageWidthMode } from '@/types/docs';
import { getInitials } from '@/lib/utils';

const MAX_COVER_BYTES = 10 * 1024 * 1024;

const EMOJI_CHOICES = [
    '📄',
    '📘',
    '📗',
    '📕',
    '📙',
    '📓',
    '📝',
    '📌',
    '📎',
    '📊',
    '📈',
    '🗂️',
    '🗒️',
    '📋',
    '🧭',
    '🧪',
    '🧩',
    '🛠️',
    '⚙️',
    '🔧',
    '🚀',
    '🎯',
    '🏁',
    '🧠',
    '💡',
    '🔥',
    '⭐',
    '✅',
    '⚠️',
    '🚨',
    '🐞',
    '🔒',
    '🌐',
    '🏗️',
    '🎨',
    '📣',
    '🤝',
    '👥',
    '🗓️',
    '🧾',
];

const COVER_COLORS = ['#0C66E4', '#1F845A', '#E2B203', '#C9372C', '#6E5DC6', '#2898BD', '#AE4787', '#626F86'];

const COVER_GRADIENTS: ReadonlyArray<{ token: string; css: string }> = [
    { token: 'grad:indigo', css: 'linear-gradient(135deg, #0C66E4 0%, #6E5DC6 100%)' },
    { token: 'grad:teal', css: 'linear-gradient(135deg, #1F845A 0%, #2898BD 100%)' },
    { token: 'grad:rose', css: 'linear-gradient(135deg, #AE4787 0%, #C9372C 100%)' },
    { token: 'grad:amber', css: 'linear-gradient(135deg, #E2B203 0%, #F8E6A0 100%)' },
];

function coverStyle(coverColor: string): React.CSSProperties {
    const preset = COVER_GRADIENTS.find((g) => g.token === coverColor);
    if (preset) return { backgroundImage: preset.css };
    if (coverColor.includes('gradient')) return { backgroundImage: coverColor };
    return { backgroundColor: coverColor };
}

function bannerStatusClasses(color: PageBannerStatus['color']): { badge: string; dot: string } {
    switch (color) {
        case 'yellow':
            return { badge: 'bg-[var(--warning-bg)] text-[var(--warning-fg)]', dot: 'bg-[var(--warning-fg)]' };
        case 'blue':
            return { badge: 'bg-[var(--info-bg)] text-[var(--info-fg)]', dot: 'bg-[var(--info-fg)]' };
        case 'green':
            return {
                badge: 'bg-[var(--status-done-bg)] text-[var(--status-done-fg)]',
                dot: 'bg-[var(--status-done-fg)]',
            };
        case 'red':
            return { badge: 'bg-[var(--danger-bg)] text-[var(--danger-fg)]', dot: 'bg-[var(--danger-fg)]' };
        case 'purple':
            return { badge: 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]', dot: 'bg-[var(--accent-fg)]' };
        default:
            return { badge: 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]', dot: 'bg-[var(--text-muted)]' };
    }
}

export function PageBannerTitle({
    pageId,
    title,
    iconEmoji,
    coverColor,
    coverImageUrl = null,
    coverWidth = 'full',
    coverPosition = 50,
    editable,
    contentWidthClass,
    titleAlign = 'left',
    pageWidth = 'max',
    bannerStatus = null,
    compactDensity = false,
    owner = null,
    updatedAt,
    readingTimeSeconds = 0,
    analyticsUrl = null,
    onTitleChange,
    onIconChange,
    onCoverChange,
    onCoverImageChange,
    onCoverWidthChange,
    onCoverPositionChange,
    onAssetUploaded,
    onTitleAlignChange,
    onPageWidthChange,
    onBannerStatusChange,
    onCompactDensityChange,
    onStartApproval,
    onOpenInfo,
    onOpenHistory,
}: {
    pageId?: number;
    title: string;
    iconEmoji: string | null;
    coverColor: string | null;
    coverImageUrl?: string | null;
    coverWidth?: PageCoverWidth;
    coverPosition?: number;
    editable: boolean;
    contentWidthClass?: string;
    titleAlign?: PageTitleAlign;
    pageWidth?: PageWidthMode;
    bannerStatus?: PageBannerStatus | null;
    compactDensity?: boolean;
    owner?: { name: string; avatar_url?: string | null } | null;
    updatedAt?: string;
    readingTimeSeconds?: number;
    analyticsUrl?: string | null;
    onTitleChange: (title: string) => void;
    onIconChange: (emoji: string | null) => void;
    onCoverChange: (color: string | null) => void;
    onCoverImageChange?: (url: string | null) => void;
    onCoverWidthChange?: (width: PageCoverWidth) => void;
    onCoverPositionChange?: (position: number) => void;
    onAssetUploaded?: (asset: PageAssetDto) => void;
    onTitleAlignChange?: (align: PageTitleAlign) => void;
    onPageWidthChange?: (width: PageWidthMode) => void;
    onBannerStatusChange?: (status: PageBannerStatus | null) => void;
    onCompactDensityChange?: (compact: boolean) => void;
    onStartApproval?: () => void;
    onOpenInfo?: () => void;
    onOpenHistory?: () => void;
}) {
    const { t, locale } = useTranslation();
    const textareaRef = useRef<HTMLTextAreaElement>(null);
    const dragRef = useRef<{ startY: number; startPos: number } | null>(null);
    const [emojiOpen, setEmojiOpen] = useState(false);
    const [coverOpen, setCoverOpen] = useState(false);
    const [alignOpen, setAlignOpen] = useState(false);
    const [statusOpen, setStatusOpen] = useState(false);
    const [widthOpen, setWidthOpen] = useState(false);
    const [statusQuery, setStatusQuery] = useState('');
    const [repositioning, setRepositioning] = useState(false);
    const [draftPosition, setDraftPosition] = useState(coverPosition);

    const anyControlOpen = emojiOpen || coverOpen || alignOpen || statusOpen || widthOpen;
    const isCentered = titleAlign === 'center';

    const resolvedPhoto = useMemo(() => {
        if (!coverColor?.startsWith('photo:')) return null;
        const id = coverColor.slice(6);
        return PROJECT_BACKGROUND_PHOTOS.find((p) => p.id === id) ?? null;
    }, [coverColor]);

    const imageSrc = coverImageUrl || resolvedPhoto?.full || null;
    const hasCover = Boolean(coverImageUrl || coverColor);
    const isImageCover = Boolean(imageSrc);
    const effectivePosition = repositioning ? draftPosition : coverPosition;

    useEffect(() => {
        if (!repositioning) {
            setDraftPosition(coverPosition);
        }
    }, [coverPosition, repositioning]);

    // A page nobody has named starts with the cursor in its title.
    const untitled = isUntitled(title);
    const focusTitleOnOpen = useRef(untitled && editable);
    useEffect(() => {
        if (focusTitleOnOpen.current && editable) textareaRef.current?.focus();
    }, [editable]);

    useEffect(() => {
        const el = textareaRef.current;
        if (!el) return;
        el.style.height = 'auto';
        el.style.height = `${el.scrollHeight}px`;
    }, [title, pageWidth, titleAlign]);

    const presetStatuses = useMemo<PageBannerStatus[]>(
        () => [
            { label: t('docs.banner.statusRoughDraft'), color: 'yellow' },
            { label: t('docs.banner.statusInProgress'), color: 'blue' },
            { label: t('docs.banner.statusReadyForReview'), color: 'green' },
            { label: t('docs.banner.statusVerified'), color: 'blue' },
        ],
        [t],
    );

    const filteredStatuses = useMemo(() => {
        const q = statusQuery.trim().toLowerCase();
        if (!q) return presetStatuses;
        return presetStatuses.filter((s) => s.label.toLowerCase().includes(q));
    }, [presetStatuses, statusQuery]);

    const emojiPicker = (
        <PopoverContent align="start" className="w-72 p-2">
            <div className="grid grid-cols-8 gap-1">
                {EMOJI_CHOICES.map((emoji) => (
                    <button
                        key={emoji}
                        type="button"
                        onClick={() => {
                            onIconChange(emoji);
                            setEmojiOpen(false);
                        }}
                        className="flex h-8 w-8 cursor-pointer items-center justify-center rounded text-lg hover:bg-[var(--bg-hover)]"
                    >
                        {emoji}
                    </button>
                ))}
            </div>
            {iconEmoji && (
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="mt-2 w-full"
                    onClick={() => {
                        onIconChange(null);
                        setEmojiOpen(false);
                    }}
                >
                    <X className="h-3.5 w-3.5" />
                    {t('docs.banner.removeIcon')}
                </Button>
            )}
        </PopoverContent>
    );

    const headerImagePicker = (
        <HeaderImagePopover
            pageId={pageId}
            coverColor={coverColor}
            coverImageUrl={coverImageUrl}
            coverWidth={coverWidth}
            hasCover={hasCover}
            isImageCover={isImageCover}
            onPickColor={(c) => {
                onCoverChange(c);
                setCoverOpen(false);
            }}
            onUploadCover={(url) => {
                onCoverImageChange?.(url);
                setCoverOpen(false);
            }}
            onAssetUploaded={onAssetUploaded}
            onCoverWidthChange={onCoverWidthChange}
            onStartReposition={
                onCoverPositionChange
                    ? () => {
                          setDraftPosition(coverPosition);
                          setCoverOpen(false);
                          setRepositioning(true);
                      }
                    : undefined
            }
            onRemove={() => {
                setRepositioning(false);
                onCoverChange(null);
                setCoverOpen(false);
            }}
        />
    );

    const statusPopoverContent = (
        <PopoverContent align="start" className="w-64 space-y-2 p-3" data-testid="page-status-popover">
            <p className="text-xs font-semibold text-[var(--text-primary)]">{t('docs.banner.status')}</p>
            <div className="relative">
                <Search className="pointer-events-none absolute top-1/2 left-2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                <Input
                    value={statusQuery}
                    onChange={(e) => setStatusQuery(e.target.value)}
                    placeholder={t('docs.banner.statusPlaceholder')}
                    className="h-8 pl-7 text-xs"
                    onKeyDown={(e) => {
                        if (e.key === 'Enter' && statusQuery.trim()) {
                            e.preventDefault();
                            onBannerStatusChange?.({ label: statusQuery.trim(), color: 'neutral' });
                            setStatusQuery('');
                            setStatusOpen(false);
                        }
                    }}
                />
            </div>
            <div className="space-y-0.5">
                {filteredStatuses.map((preset) => {
                    const classes = bannerStatusClasses(preset.color);
                    const isVerifiedPreset = preset.label === t('docs.banner.statusVerified');
                    return (
                        <button
                            key={preset.label}
                            type="button"
                            onClick={() => {
                                onBannerStatusChange?.(preset);
                                setStatusQuery('');
                                setStatusOpen(false);
                            }}
                            className="flex w-full cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                        >
                            {isVerifiedPreset ? (
                                <BadgeCheck className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                            ) : (
                                <span className={`h-2.5 w-2.5 shrink-0 rounded-full ${classes.dot}`} />
                            )}
                            <span className="flex-1 truncate">{preset.label}</span>
                            {bannerStatus?.label === preset.label && (
                                <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                            )}
                        </button>
                    );
                })}
                {statusQuery.trim() &&
                    !presetStatuses.some((s) => s.label.toLowerCase() === statusQuery.trim().toLowerCase()) && (
                        <button
                            type="button"
                            onClick={() => {
                                onBannerStatusChange?.({ label: statusQuery.trim(), color: 'neutral' });
                                setStatusQuery('');
                                setStatusOpen(false);
                            }}
                            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs text-[var(--accent-fg)] hover:bg-[var(--bg-hover)]"
                        >
                            <CircleDashed className="h-3.5 w-3.5 shrink-0" />
                            <span className="truncate">&ldquo;{statusQuery.trim()}&rdquo;</span>
                        </button>
                    )}
            </div>
            {(bannerStatus || onStartApproval) && (
                <div className="space-y-0.5 border-t border-[var(--border-subtle)] pt-2">
                    {bannerStatus && (
                        <button
                            type="button"
                            onClick={() => {
                                onBannerStatusChange?.(null);
                                setStatusOpen(false);
                            }}
                            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                        >
                            <X className="h-3.5 w-3.5 shrink-0" />
                            <span>{t('docs.banner.removeStatus')}</span>
                        </button>
                    )}
                    {onStartApproval && (
                        <button
                            type="button"
                            onClick={() => {
                                setStatusOpen(false);
                                onStartApproval();
                            }}
                            className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                        >
                            <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                            <span className="flex-1">{t('docs.banner.startApproval')}</span>
                            <ChevronRight className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                        </button>
                    )}
                </div>
            )}
        </PopoverContent>
    );

    const readMinutes = readingTimeSeconds > 0 ? Math.max(1, Math.round(readingTimeSeconds / 60)) : 0;
    const formattedUpdated = updatedAt
        ? new Date(updatedAt).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US', { dateStyle: 'medium' })
        : '';

    const coverBox = (
        <div
            className={`group/cover relative mb-2 overflow-hidden print:hidden ${
                coverWidth === 'fixed' ? 'h-40 rounded-xl sm:h-48' : 'h-40 w-full sm:h-52'
            } ${repositioning ? 'cursor-grab active:cursor-grabbing' : ''}`}
            style={
                resolvedPhoto
                    ? { background: resolvedPhoto.fallbackBg }
                    : coverColor && !coverImageUrl
                      ? coverStyle(coverColor)
                      : undefined
            }
            data-testid="page-cover"
            data-cover-width={coverWidth}
            onPointerDown={
                repositioning && isImageCover
                    ? (e) => {
                          if ((e.target as HTMLElement).closest('button')) return;
                          e.currentTarget.setPointerCapture(e.pointerId);
                          dragRef.current = { startY: e.clientY, startPos: draftPosition };
                      }
                    : undefined
            }
            onPointerMove={
                repositioning && isImageCover
                    ? (e) => {
                          const drag = dragRef.current;
                          if (!drag) return;
                          const rect = e.currentTarget.getBoundingClientRect();
                          const deltaPct = ((e.clientY - drag.startY) / Math.max(1, rect.height)) * 100;
                          setDraftPosition(Math.round(Math.max(0, Math.min(100, drag.startPos - deltaPct))));
                      }
                    : undefined
            }
            onPointerUp={
                repositioning
                    ? () => {
                          dragRef.current = null;
                      }
                    : undefined
            }
            onPointerCancel={
                repositioning
                    ? () => {
                          dragRef.current = null;
                      }
                    : undefined
            }
        >
            {imageSrc && (
                <img
                    src={imageSrc}
                    alt=""
                    draggable={false}
                    className="h-full w-full select-none object-cover"
                    style={{ objectPosition: `50% ${effectivePosition}%` }}
                />
            )}

            {repositioning && (
                <>
                    <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                        <span className="rounded-md bg-black/60 px-3 py-1 text-xs font-medium text-white backdrop-blur-xs">
                            {t('docs.banner.dragToReposition')}
                        </span>
                    </div>
                    <div className="absolute top-3 right-3 flex gap-1.5">
                        <Button
                            type="button"
                            size="sm"
                            data-testid="cover-reposition-apply"
                            className="h-7 bg-white text-xs text-slate-900 hover:bg-white/90"
                            onClick={() => {
                                onCoverPositionChange?.(draftPosition);
                                setRepositioning(false);
                            }}
                        >
                            {t('docs.banner.applyPosition')}
                        </Button>
                        <Button
                            type="button"
                            size="sm"
                            variant="secondary"
                            data-testid="cover-reposition-cancel"
                            className="h-7 bg-black/60 text-xs text-white hover:bg-black/75"
                            onClick={() => {
                                setDraftPosition(coverPosition);
                                setRepositioning(false);
                            }}
                        >
                            {t('common.cancel')}
                        </Button>
                    </div>
                </>
            )}

            {editable && !repositioning && (
                <div
                    className={`absolute inset-0 flex items-center justify-center transition-opacity ${
                        coverOpen
                            ? 'opacity-100'
                            : 'opacity-0 group-hover/cover:opacity-100 group-hover/banner:opacity-100 focus-within:opacity-100'
                    }`}
                >
                    <Popover open={coverOpen} onOpenChange={setCoverOpen}>
                        <PopoverTrigger asChild>
                            <Button
                                type="button"
                                size="sm"
                                data-testid="page-update-cover"
                                className="h-8 gap-1.5 border border-white/25 bg-black/60 px-3 text-xs font-medium text-white backdrop-blur-xs hover:bg-black/75"
                            >
                                <ImageIcon className="h-3.5 w-3.5" />
                                <span>{t('docs.banner.updateHeaderImage')}</span>
                            </Button>
                        </PopoverTrigger>
                        {headerImagePicker}
                    </Popover>
                </div>
            )}
        </div>
    );

    const renderEmojiNode = (sizeClass: string) =>
        iconEmoji ? (
            editable ? (
                <Popover open={emojiOpen} onOpenChange={setEmojiOpen}>
                    <PopoverTrigger asChild>
                        <button
                            type="button"
                            aria-label={t('docs.banner.changeIcon')}
                            data-testid="page-icon-button"
                            className={`cursor-pointer hover:bg-[var(--bg-hover)] ${sizeClass}`}
                        >
                            {iconEmoji}
                        </button>
                    </PopoverTrigger>
                    {emojiPicker}
                </Popover>
            ) : (
                <span className={sizeClass}>{iconEmoji}</span>
            )
        ) : null;

    return (
        <div className="group/banner" data-testid="page-banner">
            {hasCover ? (
                coverWidth === 'fixed' ? (
                    <div className={`${contentWidthClass ?? 'mx-auto max-w-5xl px-4 sm:px-8'} pt-4`}>{coverBox}</div>
                ) : (
                    coverBox
                )
            ) : (
                <div className="h-4" />
            )}

            <div
                className={`${contentWidthClass ?? ''} ${hasCover && iconEmoji ? '-mt-12' : ''} ${
                    isCentered ? 'text-center' : 'text-left'
                }`}
            >
                {hasCover &&
                    renderEmojiNode(
                        'relative z-10 mb-1 inline-flex items-center justify-center rounded-xl p-1 text-6xl leading-none',
                    )}

                {editable && (
                    <div
                        className={`mt-1 flex min-h-7 flex-wrap items-center gap-0.5 transition-opacity print:hidden ${
                            isCentered ? 'justify-center' : 'justify-start'
                        } ${
                            anyControlOpen
                                ? 'opacity-100'
                                : 'opacity-0 group-hover/banner:opacity-100 focus-within:opacity-100'
                        }`}
                        role="toolbar"
                        aria-label={t('docs.banner.titleLabel')}
                        data-testid="page-banner-hover-bar"
                    >
                        {onTitleAlignChange && (
                            <Popover open={alignOpen} onOpenChange={setAlignOpen}>
                                <PopoverTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        aria-label={t('docs.banner.alignTitle')}
                                        data-testid="page-align-trigger"
                                        className="h-7 gap-0.5 px-1.5 text-xs text-[var(--text-secondary)]"
                                    >
                                        {isCentered ? (
                                            <AlignCenter className="h-3.5 w-3.5" />
                                        ) : (
                                            <AlignLeft className="h-3.5 w-3.5" />
                                        )}
                                        <ChevronDown className="h-3 w-3 text-[var(--text-muted)]" />
                                    </Button>
                                </PopoverTrigger>
                                <PopoverContent align="start" className="flex w-auto gap-1 p-1">
                                    <Button
                                        type="button"
                                        variant={!isCentered ? 'secondary' : 'ghost'}
                                        size="icon"
                                        className="h-7 w-7"
                                        aria-label={t('docs.banner.alignLeft')}
                                        onClick={() => {
                                            onTitleAlignChange('left');
                                            setAlignOpen(false);
                                        }}
                                    >
                                        <AlignLeft className="h-3.5 w-3.5" />
                                    </Button>
                                    <Button
                                        type="button"
                                        variant={isCentered ? 'secondary' : 'ghost'}
                                        size="icon"
                                        className="h-7 w-7"
                                        aria-label={t('docs.banner.alignCenter')}
                                        onClick={() => {
                                            onTitleAlignChange('center');
                                            setAlignOpen(false);
                                        }}
                                    >
                                        <AlignCenter className="h-3.5 w-3.5" />
                                    </Button>
                                </PopoverContent>
                            </Popover>
                        )}

                        {!iconEmoji ? (
                            <Popover open={emojiOpen} onOpenChange={setEmojiOpen}>
                                <PopoverTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="h-7 gap-1 px-2 text-xs text-[var(--text-secondary)]"
                                        data-testid="page-add-icon"
                                    >
                                        <Smile className="h-3.5 w-3.5" />
                                        <span>{t('docs.banner.emoji')}</span>
                                    </Button>
                                </PopoverTrigger>
                                {emojiPicker}
                            </Popover>
                        ) : (
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                onClick={() => onIconChange(null)}
                                data-testid="page-remove-icon"
                                className="h-7 gap-1 px-2 text-xs text-[var(--text-secondary)]"
                            >
                                <X className="h-3.5 w-3.5" />
                                <span>{t('docs.banner.removeIcon')}</span>
                            </Button>
                        )}

                        {onBannerStatusChange && (
                            <Popover open={statusOpen} onOpenChange={setStatusOpen}>
                                <PopoverTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="h-7 gap-1 px-2 text-xs text-[var(--text-secondary)]"
                                        data-testid="page-add-status"
                                    >
                                        <CircleDashed className="h-3.5 w-3.5" />
                                        <span>{t('docs.banner.status')}</span>
                                    </Button>
                                </PopoverTrigger>
                                {statusPopoverContent}
                            </Popover>
                        )}

                        {!hasCover && (
                            <Popover open={coverOpen} onOpenChange={setCoverOpen}>
                                <PopoverTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="h-7 gap-1 px-2 text-xs text-[var(--text-secondary)]"
                                        data-testid="page-add-cover"
                                    >
                                        <ImageIcon className="h-3.5 w-3.5" />
                                        <span>{t('docs.banner.headerImage')}</span>
                                    </Button>
                                </PopoverTrigger>
                                {headerImagePicker}
                            </Popover>
                        )}

                        {onCompactDensityChange && (
                            <Tooltip>
                                <TooltipTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        aria-label={
                                            compactDensity
                                                ? t('docs.banner.defaultDensity')
                                                : t('docs.banner.compactDensity')
                                        }
                                        aria-pressed={compactDensity}
                                        data-testid="page-compact-density-toggle"
                                        onClick={() => onCompactDensityChange(!compactDensity)}
                                        className={`h-7 w-7 ${
                                            compactDensity
                                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'text-[var(--text-secondary)]'
                                        }`}
                                    >
                                        <AArrowDown className="h-3.5 w-3.5" />
                                    </Button>
                                </TooltipTrigger>
                                <TooltipContent>
                                    {compactDensity ? t('docs.banner.defaultDensity') : t('docs.banner.compactDensity')}
                                </TooltipContent>
                            </Tooltip>
                        )}

                        {onPageWidthChange && (
                            <DropdownMenu open={widthOpen} onOpenChange={setWidthOpen}>
                                <DropdownMenuTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        aria-label={t('docs.banner.pageWidth')}
                                        data-testid="page-width-menu"
                                        className="h-7 gap-0.5 px-1.5 text-xs text-[var(--text-secondary)]"
                                    >
                                        <MoveHorizontal className="h-3.5 w-3.5" />
                                        <ChevronDown className="h-3 w-3 text-[var(--text-muted)]" />
                                    </Button>
                                </DropdownMenuTrigger>
                                <DropdownMenuContent align="start" className="w-36">
                                    {(
                                        [
                                            ['narrow', t('docs.banner.widthNarrow')],
                                            ['wide', t('docs.banner.widthWide')],
                                            ['max', t('docs.banner.widthMax')],
                                        ] as const
                                    ).map(([mode, label]) => (
                                        <DropdownMenuItem
                                            key={mode}
                                            onSelect={() => onPageWidthChange(mode)}
                                            data-testid={`page-width-${mode}`}
                                        >
                                            <span className="flex-1">{label}</span>
                                            {pageWidth === mode && (
                                                <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                            )}
                                        </DropdownMenuItem>
                                    ))}
                                </DropdownMenuContent>
                            </DropdownMenu>
                        )}
                    </div>
                )}

                <div className={`mt-1 flex items-start gap-2.5 ${isCentered ? 'justify-center' : 'justify-start'}`}>
                    {!hasCover &&
                        renderEmojiNode(
                            'mt-0.5 inline-flex shrink-0 items-center justify-center rounded-lg p-1 text-3xl leading-none sm:text-4xl',
                        )}
                    <textarea
                        ref={textareaRef}
                        value={untitled ? '' : title}
                        rows={1}
                        readOnly={!editable}
                        onChange={(e) => onTitleChange(e.target.value.replace(/\n/g, ' '))}
                        onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                                e.preventDefault();
                                const editorEl = document.querySelector<HTMLElement>(
                                    '[data-testid="doc-editor-content"]',
                                );
                                editorEl?.focus();
                            }
                        }}
                        placeholder={t('docs.untitled')}
                        aria-label={t('docs.banner.titleLabel')}
                        data-testid="page-title-input"
                        maxLength={500}
                        className={`min-w-0 flex-1 resize-none overflow-hidden bg-transparent text-3xl font-bold leading-tight text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)] sm:text-4xl ${
                            isCentered ? 'text-center' : 'text-left'
                        }`}
                    />
                </div>

                {(owner || bannerStatus || analyticsUrl || readMinutes > 0 || formattedUpdated) && (
                    <div
                        className={`mt-2 flex min-h-7 flex-wrap items-center gap-x-3 gap-y-1 text-xs text-[var(--text-muted)] ${
                            isCentered ? 'justify-center' : 'justify-start'
                        }`}
                        data-testid="page-byline"
                    >
                        {owner && (
                            <button
                                type="button"
                                onClick={onOpenInfo}
                                className="inline-flex cursor-pointer items-center gap-1.5 rounded px-1 py-0.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                data-testid="page-byline-author"
                            >
                                <Avatar className="h-5 w-5">
                                    {owner.avatar_url && <AvatarImage src={owner.avatar_url} alt={owner.name} />}
                                    <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] font-semibold text-white">
                                        {getInitials(owner.name)}
                                    </AvatarFallback>
                                </Avatar>
                                <span className="font-medium">{owner.name}</span>
                            </button>
                        )}
                        {bannerStatus &&
                            (editable && onBannerStatusChange ? (
                                <Popover open={statusOpen} onOpenChange={setStatusOpen}>
                                    <PopoverTrigger asChild>
                                        <button
                                            type="button"
                                            data-testid="page-banner-status-pill"
                                            className={`inline-flex cursor-pointer items-center gap-1.5 rounded-full px-2 py-0.5 text-[11px] font-medium ${bannerStatusClasses(bannerStatus.color).badge}`}
                                        >
                                            {bannerStatus.label === t('docs.banner.statusVerified') ? (
                                                <BadgeCheck className="h-3 w-3 shrink-0" />
                                            ) : (
                                                <span
                                                    className={`h-1.5 w-1.5 shrink-0 rounded-full ${bannerStatusClasses(bannerStatus.color).dot}`}
                                                />
                                            )}
                                            <span>{bannerStatus.label}</span>
                                        </button>
                                    </PopoverTrigger>
                                    {statusPopoverContent}
                                </Popover>
                            ) : (
                                <span
                                    data-testid="page-banner-status-pill"
                                    className={`inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 text-[11px] font-medium ${bannerStatusClasses(bannerStatus.color).badge}`}
                                >
                                    {bannerStatus.label === t('docs.banner.statusVerified') ? (
                                        <BadgeCheck className="h-3 w-3 shrink-0" />
                                    ) : (
                                        <span
                                            className={`h-1.5 w-1.5 shrink-0 rounded-full ${bannerStatusClasses(bannerStatus.color).dot}`}
                                        />
                                    )}
                                    <span>{bannerStatus.label}</span>
                                </span>
                            ))}
                        {analyticsUrl && (
                            <Link
                                href={analyticsUrl}
                                className="inline-flex items-center gap-1 rounded px-1 py-0.5 hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                data-testid="page-byline-analytics"
                            >
                                <TrendingUp className="h-3.5 w-3.5 shrink-0" />
                                <span>{t('docs.banner.seeViews')}</span>
                            </Link>
                        )}
                        {formattedUpdated && (
                            <button
                                type="button"
                                onClick={onOpenHistory}
                                className="inline-flex cursor-pointer items-center gap-1 rounded px-1 py-0.5 hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                                data-testid="page-byline-updated"
                            >
                                <Clock className="h-3.5 w-3.5 shrink-0" />
                                <span>{formattedUpdated}</span>
                            </button>
                        )}
                        {readMinutes > 0 && (
                            <span className="inline-flex items-center px-1 py-0.5" data-testid="page-byline-reading">
                                {t('docs.banner.readingTime', { minutes: readMinutes })}
                            </span>
                        )}
                    </div>
                )}
            </div>
        </div>
    );
}

function HeaderImagePopover({
    pageId,
    coverColor,
    coverImageUrl,
    coverWidth,
    hasCover,
    isImageCover,
    onPickColor,
    onUploadCover,
    onAssetUploaded,
    onCoverWidthChange,
    onStartReposition,
    onRemove,
}: {
    pageId?: number;
    coverColor: string | null;
    coverImageUrl: string | null;
    coverWidth: PageCoverWidth;
    hasCover: boolean;
    isImageCover: boolean;
    onPickColor: (color: string) => void;
    onUploadCover: (url: string) => void;
    onAssetUploaded?: (asset: PageAssetDto) => void;
    onCoverWidthChange?: (width: PageCoverWidth) => void;
    onStartReposition?: () => void;
    onRemove: () => void;
}) {
    const { t } = useTranslation();
    const [query, setQuery] = useState('');
    const [uploading, setUploading] = useState(false);
    const fileInputRef = useRef<HTMLInputElement>(null);

    const filteredPhotos = useMemo(() => {
        const q = query.trim().toLowerCase();
        if (!q) return PROJECT_BACKGROUND_PHOTOS;
        return PROJECT_BACKGROUND_PHOTOS.filter(
            (photo) => photo.label.toLowerCase().includes(q) || photo.tags.toLowerCase().includes(q),
        );
    }, [query]);

    const handleFileSelect = async (file: File | null | undefined) => {
        if (!file || !pageId || uploading) return;
        if (!file.type.startsWith('image/')) {
            toast.error(t('projects.header.uploadImageInvalid'));
            return;
        }
        if (file.size > MAX_COVER_BYTES) {
            toast.error(t('docs.assets.tooLarge'));
            return;
        }
        setUploading(true);
        try {
            const res = await docsUpload<PageAssetDto>(`/docs/${pageId}/assets`, file);
            if (!res.ok || !res.data) {
                toast.error(res.message ?? t('docs.assets.uploadFailed'));
                return;
            }
            onAssetUploaded?.(res.data);
            onUploadCover(res.data.url);
        } finally {
            setUploading(false);
            if (fileInputRef.current) {
                fileInputRef.current.value = '';
            }
        }
    };

    return (
        <PopoverContent
            align="center"
            sideOffset={8}
            data-testid="cover-picker-popover"
            className="w-80 space-y-3 rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3.5 shadow-[var(--shadow-lg)]"
        >
            <div>
                <p className="text-sm font-semibold text-[var(--text-primary)]">{t('docs.banner.headerImage')}</p>
                <p className="mt-0.5 text-xs text-[var(--text-muted)]">{t('docs.banner.headerImageHint')}</p>
            </div>

            <div className="flex items-center gap-2">
                <div className="relative flex-1">
                    <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                    <input
                        type="search"
                        value={query}
                        onChange={(e) => setQuery(e.target.value)}
                        placeholder={t('docs.banner.browseUnsplash')}
                        aria-label={t('docs.banner.browseUnsplash')}
                        data-testid="cover-unsplash-search"
                        className="h-9 w-full rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] pr-2.5 pl-8 text-xs text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)] focus:border-[var(--focus-ring)] focus:ring-2 focus:ring-[var(--focus-ring)]/25"
                    />
                </div>
                {pageId && (
                    <>
                        <input
                            ref={fileInputRef}
                            type="file"
                            accept="image/*"
                            className="hidden"
                            onChange={(e) => void handleFileSelect(e.target.files?.[0])}
                        />
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="icon"
                                    disabled={uploading}
                                    aria-label={t('docs.banner.uploadCover')}
                                    data-testid="cover-upload-button"
                                    onClick={() => fileInputRef.current?.click()}
                                    className="h-9 w-9 shrink-0 rounded-lg"
                                >
                                    {uploading ? (
                                        <LoaderCircle className="h-4 w-4 animate-spin" />
                                    ) : (
                                        <Upload className="h-4 w-4" />
                                    )}
                                </Button>
                            </TooltipTrigger>
                            <TooltipContent>{t('docs.banner.uploadCover')}</TooltipContent>
                        </Tooltip>
                    </>
                )}
            </div>

            {filteredPhotos.length === 0 ? (
                <p className="py-4 text-center text-xs text-[var(--text-muted)]">{t('common.noResults')}</p>
            ) : (
                <div className="grid max-h-36 grid-cols-5 gap-1.5 overflow-y-auto pr-0.5 scrollbar-thin">
                    {filteredPhotos.map((photo) => {
                        const token = `photo:${photo.id}`;
                        const selected = !coverImageUrl && coverColor === token;
                        return (
                            <button
                                key={photo.id}
                                type="button"
                                aria-label={photo.label}
                                aria-pressed={selected}
                                data-testid={`cover-photo-${photo.id}`}
                                onClick={() => onPickColor(token)}
                                style={{ background: photo.fallbackBg }}
                                className={`relative aspect-square w-full cursor-pointer overflow-hidden rounded-md transition-transform hover:scale-[1.04] ${
                                    selected
                                        ? 'ring-2 ring-[var(--accent-primary)] ring-offset-1 ring-offset-[var(--bg-elevated)]'
                                        : 'border border-black/10'
                                }`}
                            >
                                <img
                                    src={photo.thumb}
                                    alt={photo.label}
                                    loading="lazy"
                                    className="h-full w-full object-cover"
                                />
                                {selected && (
                                    <span className="absolute right-0.5 bottom-0.5 flex h-4 w-4 items-center justify-center rounded bg-[var(--accent-primary)] text-white shadow-2xs">
                                        <Check className="h-2.5 w-2.5 stroke-[3]" />
                                    </span>
                                )}
                            </button>
                        );
                    })}
                </div>
            )}

            <div className="space-y-1.5">
                <p className="text-[11px] font-medium text-[var(--text-secondary)]">
                    {t('docs.banner.colorsAndGradients')}
                </p>
                <div className="grid grid-cols-4 gap-1.5">
                    {COVER_GRADIENTS.map((gradient) => {
                        const selected = !coverImageUrl && coverColor === gradient.token;
                        return (
                            <button
                                key={gradient.token}
                                type="button"
                                aria-label={gradient.token}
                                aria-pressed={selected}
                                onClick={() => onPickColor(gradient.token)}
                                className={`h-6 cursor-pointer rounded-md border hover:scale-105 ${
                                    selected
                                        ? 'border-[var(--accent-primary)] ring-2 ring-[var(--accent-primary)]/40'
                                        : 'border-[var(--border-subtle)]'
                                }`}
                                style={{ backgroundImage: gradient.css }}
                            />
                        );
                    })}
                </div>
                <div className="grid grid-cols-8 gap-1.5">
                    {COVER_COLORS.map((color) => {
                        const selected = !coverImageUrl && coverColor === color;
                        return (
                            <button
                                key={color}
                                type="button"
                                aria-label={color}
                                aria-pressed={selected}
                                onClick={() => onPickColor(color)}
                                className={`h-6 w-full cursor-pointer rounded-md border hover:scale-110 ${
                                    selected
                                        ? 'border-[var(--accent-primary)] ring-2 ring-[var(--accent-primary)]/40'
                                        : 'border-[var(--border-subtle)]'
                                }`}
                                style={{ backgroundColor: color }}
                            />
                        );
                    })}
                </div>
            </div>

            {hasCover && (onCoverWidthChange || (isImageCover && onStartReposition)) && (
                <div className="space-y-2 border-t border-[var(--border-subtle)] pt-2.5">
                    {onCoverWidthChange && (
                        <Select value={coverWidth} onValueChange={(v) => onCoverWidthChange(v as PageCoverWidth)}>
                            <SelectTrigger className="h-9 w-full text-xs" data-testid="cover-width-select">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="fixed">{t('docs.banner.coverWidthFixed')}</SelectItem>
                                <SelectItem value="full">{t('docs.banner.coverWidthFull')}</SelectItem>
                            </SelectContent>
                        </Select>
                    )}
                    {isImageCover && onStartReposition && (
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            data-testid="cover-reposition-button"
                            onClick={onStartReposition}
                            className="h-9 w-full justify-start gap-2 text-xs font-medium"
                        >
                            <MoveVertical className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                            <span>{t('docs.banner.reposition')}</span>
                        </Button>
                    )}
                </div>
            )}

            {hasCover && (
                <button
                    type="button"
                    data-testid="cover-remove-button"
                    onClick={onRemove}
                    className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs font-medium text-[var(--danger-fg)] transition-colors hover:bg-[var(--danger-bg)]"
                >
                    <Trash2 className="h-3.5 w-3.5 shrink-0" />
                    <span>{t('docs.banner.removeImage')}</span>
                </button>
            )}
        </PopoverContent>
    );
}
