import {
    AppWindow,
    Briefcase,
    Building,
    Calendar,
    FilePen,
    FileText,
    Handshake,
    HardHat,
    HeartHandshake,
    IdCard,
    Image,
    Layers,
    LifeBuoy,
    Lightbulb,
    Lock,
    type LucideIcon,
    Mail,
    Megaphone,
    MessageCircleQuestionMark,
    Monitor,
    PiggyBank,
    Receipt,
    Rocket,
    Scale,
    ScrollText,
    ServerCrash,
    ShieldX,
    ShoppingCart,
    Sparkles,
    Target,
    TrendingUp,
    Truck,
    User,
    UserMinus,
    UserPlus,
    UserRound,
    Users,
    Wallet,
    Wrench,
} from 'lucide-react';
import { usePage } from '@inertiajs/react';
import { useEffect, useId, useState } from 'react';
import { type ProjectSpaceArtworkKey, resolveSpaceArtwork } from './ProjectSpaceArtworks';
import type { SharedPageProps, SystemBrandingProps } from '@/types/auth';
import type { StatusCategory } from '@/types/issue';
import { cn } from '@/lib/utils';

/** Glyphs for issue types provisioned by business and service templates, keyed by their stored icon name. */
const TEMPLATE_TYPE_GLYPHS: Record<string, LucideIcon> = {
    'app-window': AppWindow,
    briefcase: Briefcase,
    building: Building,
    calendar: Calendar,
    'file-pen': FilePen,
    'file-text': FileText,
    handshake: Handshake,
    'hard-hat': HardHat,
    'heart-handshake': HeartHandshake,
    'id-card': IdCard,
    image: Image,
    layers: Layers,
    'life-buoy': LifeBuoy,
    lightbulb: Lightbulb,
    lock: Lock,
    mail: Mail,
    megaphone: Megaphone,
    'message-circle-question-mark': MessageCircleQuestionMark,
    monitor: Monitor,
    'piggy-bank': PiggyBank,
    receipt: Receipt,
    rocket: Rocket,
    scale: Scale,
    'scroll-text': ScrollText,
    'server-crash': ServerCrash,
    'shield-x': ShieldX,
    'shopping-cart': ShoppingCart,
    sparkles: Sparkles,
    target: Target,
    'trending-up': TrendingUp,
    truck: Truck,
    user: User,
    'user-minus': UserMinus,
    'user-plus': UserPlus,
    'user-round': UserRound,
    users: Users,
    wallet: Wallet,
    wrench: Wrench,
};

function useOptionalSystemBranding(): { branding?: SystemBrandingProps; appName?: string } {
    try {
        const page = usePage<SharedPageProps>();
        return {
            branding: page?.props?.systemBranding,
            appName: page?.props?.appName,
        };
    } catch {
        return {};
    }
}

export function CompasifyLogo({
    size = 'md',
    showWordmark = false,
    className,
    appName,
    logoLightUrl,
    logoDarkUrl,
    logoMarkUrl,
}: {
    size?: 'sm' | 'md' | 'lg';
    showWordmark?: boolean;
    className?: string;
    appName?: string;
    logoLightUrl?: string | null;
    logoDarkUrl?: string | null;
    logoMarkUrl?: string | null;
}) {
    const id = useId();
    const { branding, appName: sharedAppName } = useOptionalSystemBranding();
    const resolvedAppName = appName ?? branding?.appName ?? sharedAppName ?? 'Compasify';
    const resolvedLight = logoLightUrl !== undefined ? logoLightUrl : (branding?.logoLightUrl ?? null);
    const resolvedDark = logoDarkUrl !== undefined ? logoDarkUrl : (branding?.logoDarkUrl ?? null);
    const resolvedMark = logoMarkUrl !== undefined ? logoMarkUrl : (branding?.logoMarkUrl ?? null);

    const [imgFailed, setImgFailed] = useState(false);
    useEffect(() => {
        setImgFailed(false);
    }, [resolvedLight, resolvedDark, resolvedMark]);

    const bgId = `compasify-bg-${id}`;
    const lowerId = `compasify-lower-${id}`;
    const foldId = `compasify-fold-${id}`;
    const dim = size === 'sm' ? 'h-7 w-7' : size === 'lg' ? 'h-10 w-10' : 'h-8 w-8';
    const fullLogoHeight =
        size === 'sm' ? 'h-7 max-w-[140px]' : size === 'lg' ? 'h-10 max-w-[220px]' : 'h-8 max-w-[180px]';
    const textClass = size === 'sm' ? 'text-sm' : size === 'lg' ? 'text-xl' : 'text-base';

    if (!imgFailed) {
        if (showWordmark && (resolvedLight || resolvedDark)) {
            const lightSrc = resolvedLight || resolvedDark!;
            const darkSrc = resolvedDark || resolvedLight!;
            return (
                <span className={cn('inline-flex items-center select-none', className)}>
                    <img
                        src={lightSrc}
                        alt={resolvedAppName}
                        className={cn(fullLogoHeight, 'w-auto object-contain dark:hidden')}
                        onError={() => setImgFailed(true)}
                    />
                    <img
                        src={darkSrc}
                        alt={resolvedAppName}
                        className={cn(fullLogoHeight, 'hidden w-auto object-contain dark:block')}
                        onError={() => setImgFailed(true)}
                    />
                </span>
            );
        }

        if (resolvedMark || (!showWordmark && (resolvedLight || resolvedDark))) {
            const markLightSrc = resolvedMark || resolvedLight || resolvedDark!;
            const markDarkSrc = resolvedMark || resolvedDark || resolvedLight!;
            return (
                <span className={cn('inline-flex items-center gap-2.5 select-none', className)}>
                    <img
                        src={markLightSrc}
                        alt={resolvedAppName}
                        className={cn(dim, 'shrink-0 rounded-lg object-contain dark:hidden')}
                        onError={() => setImgFailed(true)}
                    />
                    <img
                        src={markDarkSrc}
                        alt={resolvedAppName}
                        className={cn(dim, 'hidden shrink-0 rounded-lg object-contain dark:block')}
                        onError={() => setImgFailed(true)}
                    />
                    {showWordmark && (
                        <span className={cn('font-bold tracking-tight text-[var(--text-primary)]', textClass)}>
                            {resolvedAppName}
                        </span>
                    )}
                </span>
            );
        }
    }

    return (
        <span className={cn('inline-flex items-center gap-2.5 select-none', className)}>
            <svg
                viewBox="0 0 64 64"
                fill="none"
                xmlns="http://www.w3.org/2000/svg"
                aria-hidden="true"
                className={cn(dim, 'shrink-0 rounded-lg shadow-[var(--shadow-sm)]')}
            >
                <defs>
                    <linearGradient id={bgId} x1="4" y1="2" x2="60" y2="62" gradientUnits="userSpaceOnUse">
                        <stop offset="0%" stopColor="#2684FF" />
                        <stop offset="52%" stopColor="#0C66E4" />
                        <stop offset="100%" stopColor="#0052CC" />
                    </linearGradient>
                    <linearGradient id={lowerId} x1="16" y1="32" x2="48" y2="50" gradientUnits="userSpaceOnUse">
                        <stop offset="0%" stopColor="#85B8FF" />
                        <stop offset="100%" stopColor="#D6E6FF" />
                    </linearGradient>
                    <linearGradient id={foldId} x1="15" y1="31" x2="27" y2="41" gradientUnits="userSpaceOnUse">
                        <stop offset="0%" stopColor="#0041A3" stopOpacity="0.38" />
                        <stop offset="100%" stopColor="#0041A3" stopOpacity="0" />
                    </linearGradient>
                </defs>
                <rect width="64" height="64" rx="16" fill={`url(#${bgId})`} />
                <rect
                    x="0.75"
                    y="0.75"
                    width="62.5"
                    height="62.5"
                    rx="15.25"
                    stroke="#FFFFFF"
                    strokeOpacity="0.16"
                    strokeWidth="1.5"
                />
                <path
                    d="M 15 32 H 26.5 V 36.5 C 26.5 38.7 28.3 40.5 30.5 40.5 H 45.5 C 48 40.5 50 42.5 50 45 V 46 C 50 48.8 47.8 51 45 51 H 27.5 C 20.6 51 15 45.4 15 38.5 V 32 Z"
                    fill={`url(#${lowerId})`}
                />
                <path d="M 15 32 H 26.5 V 41 L 15 37 Z" fill={`url(#${foldId})`} />
                <path
                    d="M 45 13 C 47.8 13 50 15.2 50 18 V 19 C 50 21.5 48 23.5 45.5 23.5 H 30.5 C 28.3 23.5 26.5 25.3 26.5 27.5 V 33 C 26.5 34.9 24.9 36.5 23 36.5 H 15 V 25.5 C 15 18.6 20.6 13 27.5 13 H 45 Z"
                    fill="#FFFFFF"
                />
            </svg>
            {showWordmark && (
                <span className={cn('font-bold tracking-tight text-[var(--text-primary)]', textClass)}>
                    {resolvedAppName}
                </span>
            )}
        </span>
    );
}

export function IssueTypeIcon({
    slug,
    icon,
    color,
    size = 16,
    className,
    title,
}: {
    slug?: string | null;
    icon?: string | null;
    color?: string | null;
    size?: number;
    className?: string;
    title?: string;
}) {
    const key = (slug || icon || 'task').toLowerCase().replace(/[\s_]+/g, '-');
    const TemplateGlyph = icon ? TEMPLATE_TYPE_GLYPHS[icon] : undefined;

    const renderGlyph = () => {
        if (TemplateGlyph) {
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <rect width="16" height="16" rx="3.5" fill={color || '#0C66E4'} />
                    <TemplateGlyph x={3} y={3} width={10} height={10} color="#FFFFFF" strokeWidth={2.5} />
                </svg>
            );
        }
        if (key.includes('epic')) {
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <rect width="16" height="16" rx="3.5" fill={color || '#6554C0'} />
                    <path d="M9.3 3.2L4.8 8.7H8.1L6.9 12.8L11.4 7.3H8.1L9.3 3.2Z" fill="#FFFFFF" />
                </svg>
            );
        }
        if (key.includes('story')) {
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <rect width="16" height="16" rx="3.5" fill={color || '#1F845A'} />
                    <path
                        d="M5 3.5H11C11.28 3.5 11.5 3.72 11.5 4V12.3C11.5 12.52 11.24 12.64 11.07 12.5L8 9.95L4.93 12.5C4.76 12.64 4.5 12.52 4.5 12.3V4C4.5 3.72 4.72 3.5 5 3.5Z"
                        fill="#FFFFFF"
                    />
                </svg>
            );
        }
        if (key.includes('bug')) {
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <rect width="16" height="16" rx="3.5" fill={color || '#E5493A'} />
                    <circle cx="8" cy="8" r="3.1" fill="#FFFFFF" />
                </svg>
            );
        }
        if (key.includes('sub')) {
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <rect width="16" height="16" rx="3.5" fill={color || '#4BADE8'} />
                    <rect x="3.5" y="4" width="4.5" height="4.5" rx="1" stroke="#FFFFFF" strokeWidth="1.3" />
                    <rect x="8" y="7.5" width="4.5" height="4.5" rx="1" fill="#FFFFFF" />
                </svg>
            );
        }
        if (key.includes('incident') || key.includes('alert')) {
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <rect width="16" height="16" rx="3.5" fill={color || '#DE350B'} />
                    <path d="M8 3.6L12.6 11.8H3.4L8 3.6Z" stroke="#FFFFFF" strokeWidth="1.3" strokeLinejoin="round" />
                    <circle cx="8" cy="10.1" r="0.7" fill="#FFFFFF" />
                </svg>
            );
        }
        if (key.includes('service') || key.includes('request')) {
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <rect width="16" height="16" rx="3.5" fill={color || '#008DA6'} />
                    <path
                        d="M5.2 8.2L7.1 10.1L11 5.9"
                        stroke="#FFFFFF"
                        strokeWidth="1.6"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                </svg>
            );
        }
        if (key.includes('change')) {
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <rect width="16" height="16" rx="3.5" fill={color || '#8777D9'} />
                    <path
                        d="M4.5 6.5H10.8M10.8 6.5L9 4.7M10.8 6.5L9 8.3M11.5 9.8H5.2M5.2 9.8L7 11.6"
                        stroke="#FFFFFF"
                        strokeWidth="1.3"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                </svg>
            );
        }

        // Default: Task
        return (
            <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                <rect width="16" height="16" rx="3.5" fill={color || '#0C66E4'} />
                <path
                    d="M4.8 8.2L7 10.4L11.4 5.8"
                    stroke="#FFFFFF"
                    strokeWidth="1.6"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                />
            </svg>
        );
    };

    return (
        <span className={cn('inline-flex shrink-0 items-center justify-center', className)} title={title}>
            {renderGlyph()}
        </span>
    );
}

export function PriorityIcon({
    slug,
    color,
    size = 15,
    className,
    title,
}: {
    slug?: string | null;
    color?: string | null;
    size?: number;
    className?: string;
    title?: string;
}) {
    const key = (slug || 'medium').toLowerCase();

    const renderSvg = () => {
        if (key === 'highest' || key === 'critical' || key === 'blocker') {
            const c = color || '#CD1317';
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <path
                        d="M3.5 7.2L8 3L12.5 7.2"
                        stroke={c}
                        strokeWidth="1.8"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                    <path
                        d="M3.5 11.8L8 7.6L12.5 11.8"
                        stroke={c}
                        strokeWidth="1.8"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                </svg>
            );
        }
        if (key === 'high') {
            const c = color || '#E97F33';
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <path
                        d="M3.5 10.2L8 5.5L12.5 10.2"
                        stroke={c}
                        strokeWidth="1.9"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                </svg>
            );
        }
        if (key === 'low') {
            const c = color || '#2A8735';
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <path
                        d="M3.5 5.8L8 10.5L12.5 5.8"
                        stroke={c}
                        strokeWidth="1.9"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                </svg>
            );
        }
        if (key === 'lowest' || key === 'trivial') {
            const c = color || '#57A55A';
            return (
                <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                    <path
                        d="M3.5 4.2L8 8.4L12.5 4.2"
                        stroke={c}
                        strokeWidth="1.8"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                    <path
                        d="M3.5 8.8L8 13L12.5 8.8"
                        stroke={c}
                        strokeWidth="1.8"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                </svg>
            );
        }
        // Medium / default
        const c = color || '#E2A000';
        return (
            <svg viewBox="0 0 16 16" width={size} height={size} fill="none" aria-hidden="true">
                <path d="M3.5 6.2H12.5M3.5 9.8H12.5" stroke={c} strokeWidth="1.9" strokeLinecap="round" />
            </svg>
        );
    };

    return (
        <span className={cn('inline-flex shrink-0 items-center justify-center', className)} title={title}>
            {renderSvg()}
        </span>
    );
}

export function StatusBadge({
    name,
    category,
    className,
}: {
    name: string;
    category: StatusCategory | (string & {});
    className?: string;
}) {
    const style =
        category === 'done'
            ? 'bg-[var(--status-done-bg)] text-[var(--status-done-fg)]'
            : category === 'in_progress'
              ? 'bg-[var(--status-in-progress-bg)] text-[var(--status-in-progress-fg)]'
              : 'bg-[var(--status-todo-bg)] text-[var(--status-todo-fg)]';

    return (
        <span
            className={cn(
                'inline-flex items-center gap-1.5 rounded px-2 py-0.5 text-[11px] font-bold uppercase tracking-wide whitespace-nowrap',
                style,
                className,
            )}
        >
            <span className="h-1.5 w-1.5 rounded-full bg-current opacity-85" />
            {name}
        </span>
    );
}

export { PROJECT_SPACE_ARTWORKS, type ProjectSpaceArtworkKey } from './ProjectSpaceArtworks';

export type ProjectSpaceIconKey = ProjectSpaceArtworkKey;

export function getProjectAvatarColor(raw?: string | null): string {
    const bg = (raw || '#0C66E4').split('|')[0]?.trim();
    return bg && /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(bg) ? bg : '#0C66E4';
}

export function parseProjectAvatar(raw?: string | null, projectKey = ''): { bg: string; icon: ProjectSpaceIconKey } {
    const parts = (raw || '#0C66E4').split('|');
    const token = parts[1]?.trim().toLowerCase();
    if (token === 'key') {
        return { bg: getProjectAvatarColor(parts[0]), icon: 'key' };
    }
    const art = resolveSpaceArtwork(token, projectKey);
    return { bg: art.bg, icon: art.key };
}

export function formatProjectAvatar(bg: string, icon: ProjectSpaceIconKey): string {
    return `${getProjectAvatarColor(bg)}|${icon}`;
}

export function resolveProjectAvatarUrl(
    projectId?: number,
    avatarUrl?: string | null,
    avatarPath?: string | null,
): string | null {
    if (avatarUrl) return avatarUrl;
    if (projectId && avatarPath) {
        const version = avatarPath.split('/').pop() ?? avatarPath;
        return `/projects/${projectId}/avatar?v=${encodeURIComponent(version)}`;
    }
    return null;
}

export function ProjectAvatar({
    projectId,
    projectKey,
    name,
    color = '#0C66E4',
    avatarUrl,
    avatarPath,
    size = 'md',
    className,
}: {
    projectId?: number;
    projectKey: string;
    name?: string;
    color?: string;
    avatarUrl?: string | null;
    avatarPath?: string | null;
    size?: 'xs' | 'sm' | 'md' | 'lg';
    className?: string;
}) {
    const { bg, icon } = parseProjectAvatar(color, projectKey);
    const resolvedImageUrl = resolveProjectAvatarUrl(projectId, avatarUrl, avatarPath);
    const [imgFailed, setImgFailed] = useState(false);

    useEffect(() => {
        setImgFailed(false);
    }, [resolvedImageUrl]);

    const sizeClasses =
        size === 'xs'
            ? 'h-5 w-5 text-[9px] rounded'
            : size === 'sm'
              ? 'h-7 w-7 text-[10px] rounded-md'
              : size === 'lg'
                ? 'h-10 w-10 text-xs rounded-lg'
                : 'h-8 w-8 text-[11px] rounded-md';

    if (resolvedImageUrl && !imgFailed) {
        return (
            <span
                aria-label={name ? `${name} (${projectKey})` : projectKey}
                className={cn(
                    'inline-flex shrink-0 items-center justify-center overflow-hidden bg-[var(--bg-subtle)] shadow-2xs select-none',
                    sizeClasses,
                    className,
                )}
            >
                <img
                    src={resolvedImageUrl}
                    alt={name || projectKey}
                    className="h-full w-full object-cover"
                    onError={() => setImgFailed(true)}
                />
            </span>
        );
    }

    if (icon === 'key') {
        return (
            <span
                aria-label={name ? `${name} (${projectKey})` : projectKey}
                className={cn(
                    'inline-flex shrink-0 items-center justify-center overflow-hidden font-mono font-bold text-white shadow-2xs select-none',
                    sizeClasses,
                    className,
                )}
                style={{ backgroundColor: bg }}
            >
                {projectKey.slice(0, size === 'xs' ? 2 : 3).toUpperCase()}
            </span>
        );
    }

    const artwork = resolveSpaceArtwork(icon, projectKey);

    return (
        <span
            aria-label={name ? `${name} (${projectKey})` : projectKey}
            className={cn(
                'inline-flex shrink-0 items-center justify-center overflow-hidden shadow-2xs select-none',
                sizeClasses,
                className,
            )}
            style={{ backgroundColor: artwork.bg }}
        >
            {artwork.render()}
        </span>
    );
}
