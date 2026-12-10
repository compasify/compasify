import type { StatusCategory } from '@/types/issue';
import { cn } from '@/lib/utils';

export function CompasifyLogo({
    size = 'md',
    showWordmark = false,
    className,
    appName = 'Compasify',
}: {
    size?: 'sm' | 'md' | 'lg';
    showWordmark?: boolean;
    className?: string;
    appName?: string;
}) {
    const dim = size === 'sm' ? 'h-7 w-7' : size === 'lg' ? 'h-10 w-10' : 'h-8 w-8';
    const textClass = size === 'sm' ? 'text-sm' : size === 'lg' ? 'text-xl' : 'text-base';

    return (
        <span className={cn('inline-flex items-center gap-2.5 select-none', className)}>
            <svg
                viewBox="0 0 32 32"
                fill="none"
                xmlns="http://www.w3.org/2000/svg"
                aria-hidden="true"
                className={cn(dim, 'shrink-0 rounded-lg shadow-[var(--shadow-sm)]')}
            >
                <defs>
                    <linearGradient id="jc-logo-bg" x1="0" y1="0" x2="32" y2="32" gradientUnits="userSpaceOnUse">
                        <stop offset="0%" stopColor="#0C66E4" />
                        <stop offset="100%" stopColor="#0052CC" />
                    </linearGradient>
                    <linearGradient id="jc-logo-fold" x1="8" y1="8" x2="24" y2="24" gradientUnits="userSpaceOnUse">
                        <stop offset="0%" stopColor="#FFFFFF" />
                        <stop offset="100%" stopColor="#CCE0FF" />
                    </linearGradient>
                </defs>
                <rect width="32" height="32" rx="8" fill="url(#jc-logo-bg)" />
                <path
                    d="M22.2 8.5H13.4C13.4 10.6 15.1 12.3 17.2 12.3H19.4V14.5C19.4 16.6 21.1 18.3 23.2 18.3V9.5C23.2 8.95 22.75 8.5 22.2 8.5Z"
                    fill="url(#jc-logo-fold)"
                />
                <path
                    d="M17.6 13.1H8.8C8.8 15.2 10.5 16.9 12.6 16.9H14.8V19.1C14.8 21.2 16.5 22.9 18.6 22.9V14.1C18.6 13.55 18.15 13.1 17.6 13.1Z"
                    fill="#FFFFFF"
                    fillOpacity="0.9"
                />
                <circle cx="11.2" cy="21.4" r="2.1" fill="#85B8FF" />
            </svg>
            {showWordmark && (
                <span className={cn('font-bold tracking-tight text-[var(--text-primary)]', textClass)}>{appName}</span>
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

    const renderGlyph = () => {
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

export function ProjectAvatar({
    projectKey,
    name,
    color = '#0C66E4',
    size = 'md',
    className,
}: {
    projectKey: string;
    name?: string;
    color?: string;
    size?: 'xs' | 'sm' | 'md' | 'lg';
    className?: string;
}) {
    const sizeClasses =
        size === 'xs'
            ? 'h-5 w-5 text-[9px] rounded'
            : size === 'sm'
              ? 'h-7 w-7 text-[10px] rounded-md'
              : size === 'lg'
                ? 'h-10 w-10 text-xs rounded-lg'
                : 'h-8 w-8 text-[11px] rounded-md';

    return (
        <span
            aria-label={name ? `${name} (${projectKey})` : projectKey}
            className={cn(
                'inline-flex shrink-0 items-center justify-center font-mono font-bold text-white shadow-2xs select-none',
                sizeClasses,
                className,
            )}
            style={{ backgroundColor: color || '#0C66E4' }}
        >
            {projectKey.slice(0, size === 'xs' ? 2 : 3).toUpperCase()}
        </span>
    );
}
