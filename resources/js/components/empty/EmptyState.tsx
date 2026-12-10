import { Link } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

export type EmptyStateVariant =
    | 'projects'
    | 'board'
    | 'backlog'
    | 'issues'
    | 'filters'
    | 'dashboards'
    | 'teams'
    | 'automation'
    | 'audit'
    | 'generic';

function EmptyIllustration({ variant }: { variant: EmptyStateVariant }) {
    return (
        <svg
            viewBox="0 0 120 96"
            fill="none"
            xmlns="http://www.w3.org/2000/svg"
            aria-hidden="true"
            className="h-24 w-30 text-[var(--accent-fg)]"
        >
            <rect
                x="14"
                y="14"
                width="92"
                height="68"
                rx="12"
                fill="var(--bg-subtle)"
                stroke="var(--border-default)"
                strokeWidth="1.5"
            />
            {variant === 'board' || variant === 'projects' ? (
                <>
                    <rect
                        x="24"
                        y="26"
                        width="22"
                        height="44"
                        rx="4"
                        fill="var(--bg-elevated)"
                        stroke="var(--border-default)"
                    />
                    <rect
                        x="50"
                        y="26"
                        width="22"
                        height="34"
                        rx="4"
                        fill="var(--bg-elevated)"
                        stroke="var(--border-default)"
                    />
                    <rect
                        x="76"
                        y="26"
                        width="20"
                        height="40"
                        rx="4"
                        fill="var(--accent-subtle)"
                        stroke="var(--accent-primary)"
                        strokeOpacity="0.45"
                    />
                    <rect x="28" y="32" width="14" height="6" rx="2" fill="var(--border-strong)" />
                    <rect x="28" y="42" width="14" height="6" rx="2" fill="var(--border-default)" />
                    <rect x="54" y="32" width="14" height="6" rx="2" fill="var(--accent-primary)" fillOpacity="0.6" />
                    <rect x="80" y="32" width="12" height="6" rx="2" fill="var(--status-done-fg)" fillOpacity="0.65" />
                </>
            ) : variant === 'backlog' || variant === 'issues' ? (
                <>
                    <rect
                        x="24"
                        y="26"
                        width="72"
                        height="12"
                        rx="3"
                        fill="var(--bg-elevated)"
                        stroke="var(--border-default)"
                    />
                    <rect
                        x="24"
                        y="42"
                        width="72"
                        height="12"
                        rx="3"
                        fill="var(--bg-elevated)"
                        stroke="var(--border-default)"
                    />
                    <rect
                        x="24"
                        y="58"
                        width="52"
                        height="12"
                        rx="3"
                        fill="var(--accent-subtle)"
                        stroke="var(--accent-primary)"
                        strokeOpacity="0.45"
                    />
                    <circle cx="31" cy="32" r="2.5" fill="var(--accent-primary)" />
                    <circle cx="31" cy="48" r="2.5" fill="var(--status-done-fg)" />
                    <circle cx="31" cy="64" r="2.5" fill="var(--border-strong)" />
                </>
            ) : variant === 'dashboards' ? (
                <>
                    <rect
                        x="24"
                        y="26"
                        width="34"
                        height="22"
                        rx="4"
                        fill="var(--bg-elevated)"
                        stroke="var(--border-default)"
                    />
                    <rect
                        x="62"
                        y="26"
                        width="34"
                        height="44"
                        rx="4"
                        fill="var(--bg-elevated)"
                        stroke="var(--border-default)"
                    />
                    <rect
                        x="24"
                        y="52"
                        width="34"
                        height="18"
                        rx="4"
                        fill="var(--accent-subtle)"
                        stroke="var(--accent-primary)"
                        strokeOpacity="0.4"
                    />
                    <path
                        d="M68 58L74 48L82 53L90 38"
                        stroke="var(--accent-primary)"
                        strokeWidth="2"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                    />
                </>
            ) : variant === 'automation' ? (
                <>
                    <circle
                        cx="35"
                        cy="48"
                        r="10"
                        fill="var(--accent-subtle)"
                        stroke="var(--accent-primary)"
                        strokeWidth="1.5"
                    />
                    <path d="M45 48H62" stroke="var(--border-strong)" strokeWidth="1.5" strokeDasharray="3 2" />
                    <rect
                        x="62"
                        y="34"
                        width="32"
                        height="28"
                        rx="6"
                        fill="var(--bg-elevated)"
                        stroke="var(--border-default)"
                        strokeWidth="1.5"
                    />
                    <path d="M36 43L32.5 48.5H35.5L34.5 53L38 47.5H35L36 43Z" fill="var(--accent-primary)" />
                </>
            ) : variant === 'teams' ? (
                <>
                    <circle
                        cx="48"
                        cy="43"
                        r="8"
                        fill="var(--accent-subtle)"
                        stroke="var(--accent-primary)"
                        strokeWidth="1.5"
                    />
                    <circle
                        cx="72"
                        cy="43"
                        r="8"
                        fill="var(--bg-elevated)"
                        stroke="var(--border-strong)"
                        strokeWidth="1.5"
                    />
                    <path
                        d="M34 65C34 58.9 38.9 54 45 54H51C57.1 54 62 58.9 62 65"
                        stroke="var(--accent-primary)"
                        strokeWidth="1.5"
                        strokeLinecap="round"
                    />
                    <path
                        d="M64 65C64 60 67.5 56 72 56H76C80.5 56 84 60 84 65"
                        stroke="var(--border-strong)"
                        strokeWidth="1.5"
                        strokeLinecap="round"
                    />
                </>
            ) : (
                <>
                    <circle
                        cx="56"
                        cy="46"
                        r="14"
                        fill="var(--bg-elevated)"
                        stroke="var(--accent-primary)"
                        strokeWidth="1.5"
                    />
                    <path d="M66 56L76 66" stroke="var(--accent-primary)" strokeWidth="2.5" strokeLinecap="round" />
                    <rect x="49" y="44" width="14" height="3" rx="1.5" fill="var(--border-strong)" />
                </>
            )}
        </svg>
    );
}

export function EmptyState({
    variant = 'generic',
    title,
    description,
    actionLabel,
    actionHref,
    onAction,
    secondaryAction,
    className,
    'data-testid': testId,
}: {
    variant?: EmptyStateVariant;
    title?: string;
    description?: string;
    actionLabel?: string;
    actionHref?: string;
    onAction?: () => void;
    secondaryAction?: ReactNode;
    className?: string;
    'data-testid'?: string;
}) {
    const { t } = useTranslation();

    const defaultTitle =
        variant === 'projects'
            ? t('empty.projects.title')
            : variant === 'board'
              ? t('empty.board.title')
              : variant === 'backlog'
                ? t('empty.backlog.title')
                : variant === 'issues'
                  ? t('empty.issues.title')
                  : variant === 'filters'
                    ? t('empty.filters.title')
                    : variant === 'dashboards'
                      ? t('empty.dashboards.title')
                      : variant === 'teams'
                        ? t('empty.teams.title')
                        : variant === 'automation'
                          ? t('empty.automation.title')
                          : variant === 'audit'
                            ? t('empty.audit.title')
                            : t('empty.generic.title');

    const defaultDesc =
        variant === 'projects'
            ? t('empty.projects.description')
            : variant === 'board'
              ? t('empty.board.description')
              : variant === 'backlog'
                ? t('empty.backlog.description')
                : variant === 'issues'
                  ? t('empty.issues.description')
                  : variant === 'filters'
                    ? t('empty.filters.description')
                    : variant === 'dashboards'
                      ? t('empty.dashboards.description')
                      : variant === 'teams'
                        ? t('empty.teams.description')
                        : variant === 'automation'
                          ? t('empty.automation.description')
                          : variant === 'audit'
                            ? t('empty.audit.description')
                            : t('empty.generic.description');

    const resolvedTitle = title ?? defaultTitle;
    const resolvedDesc = description ?? defaultDesc;

    return (
        <div
            data-testid={testId ?? `empty-state-${variant}`}
            className={cn(
                'flex flex-col items-center justify-center rounded-xl border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)]/70 px-6 py-12 text-center',
                className,
            )}
        >
            <EmptyIllustration variant={variant} />
            <h3 className="mt-4 text-base font-semibold text-[var(--text-primary)]">{resolvedTitle}</h3>
            <p className="mt-1.5 max-w-md text-sm text-[var(--text-muted)]">{resolvedDesc}</p>
            {(actionLabel && (actionHref || onAction)) || secondaryAction ? (
                <div className="mt-5 flex flex-wrap items-center justify-center gap-2.5">
                    {actionLabel && actionHref && (
                        <Button asChild size="sm">
                            <Link href={actionHref}>{actionLabel}</Link>
                        </Button>
                    )}
                    {actionLabel && !actionHref && onAction && (
                        <Button type="button" size="sm" onClick={onAction}>
                            {actionLabel}
                        </Button>
                    )}
                    {secondaryAction}
                </div>
            ) : null}
        </div>
    );
}
