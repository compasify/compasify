import { Link, usePage } from '@inertiajs/react';
import { AlertTriangle, ExternalLink, Info, ShieldAlert, Wrench, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from '@/i18n';
import { applySystemBranding } from '@/lib/branding';
import { cn } from '@/lib/utils';
import type { SharedPageProps } from '@/types/auth';

function dismissalKey(message: string, level: string): string {
    return `compasify.announcement.dismissed:${level}:${message.slice(0, 80)}`;
}

export function SystemAnnouncementBanner() {
    const { t } = useTranslation();
    const page = usePage<SharedPageProps>();
    const announcement = page.props?.systemAnnouncement;
    const branding = page.props?.systemBranding;
    const isSuperAdmin = Boolean(page.props?.auth?.user?.is_super_admin);

    const [dismissed, setDismissed] = useState(false);

    useEffect(() => {
        applySystemBranding(branding, page.props?.appName);
    }, [branding, page.props?.appName]);

    useEffect(() => {
        if (!announcement?.enabled || !announcement.message || !announcement.dismissible) {
            setDismissed(false);
            return;
        }
        try {
            const key = dismissalKey(announcement.message, announcement.level);
            setDismissed(sessionStorage.getItem(key) === '1');
        } catch {
            setDismissed(false);
        }
    }, [announcement?.enabled, announcement?.message, announcement?.level, announcement?.dismissible]);

    const showMaintenanceNotice = Boolean(branding?.maintenanceMode && isSuperAdmin);
    const showAnnouncement = Boolean(announcement?.enabled && announcement.message && !dismissed);

    if (!showMaintenanceNotice && !showAnnouncement) {
        return null;
    }

    const levelStyles = {
        info: 'border-[var(--info-fg)]/20 bg-[var(--info-bg)] text-[var(--info-fg)]',
        warning: 'border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] text-[var(--warning-fg)]',
        danger: 'border-[var(--danger-fg)]/25 bg-[var(--danger-bg)] text-[var(--danger-fg)]',
    };

    const level = announcement?.level ?? 'info';
    const Icon = level === 'danger' ? ShieldAlert : level === 'warning' ? AlertTriangle : Info;
    const isExternalLink = Boolean(announcement?.linkUrl && /^https?:\/\//i.test(announcement.linkUrl));

    function handleDismiss() {
        setDismissed(true);
        if (announcement?.message) {
            try {
                sessionStorage.setItem(dismissalKey(announcement.message, announcement.level), '1');
            } catch {
                // Ignore storage errors
            }
        }
    }

    return (
        <div className="shrink-0" data-print-hidden>
            {showMaintenanceNotice && (
                <div
                    role="status"
                    data-testid="maintenance-admin-banner"
                    className="flex flex-wrap items-center justify-center gap-x-3 gap-y-1 border-b border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-4 py-1.5 text-xs font-medium text-[var(--warning-fg)]"
                >
                    <span className="inline-flex items-center gap-1.5">
                        <Wrench className="size-3.5 shrink-0" />
                        <span>{t('systemBanner.maintenanceAdminNotice')}</span>
                    </span>
                    <Link
                        href="/admin/system-settings?section=access"
                        className="font-semibold underline underline-offset-2 hover:opacity-80"
                    >
                        {t('systemBanner.manageMaintenance')}
                    </Link>
                </div>
            )}

            {showAnnouncement && announcement?.message && (
                <div
                    role={level === 'danger' ? 'alert' : 'status'}
                    data-testid="system-announcement-banner"
                    className={cn(
                        'flex items-center justify-between gap-3 border-b px-4 py-2 text-xs',
                        levelStyles[level] ?? levelStyles.info,
                    )}
                >
                    <div className="mx-auto flex flex-wrap items-center justify-center gap-x-2.5 gap-y-1">
                        <Icon className="size-3.5 shrink-0" />
                        <span className="font-medium">{announcement.message}</span>
                        {announcement.linkUrl && (
                            <a
                                href={announcement.linkUrl}
                                target={isExternalLink ? '_blank' : undefined}
                                rel={isExternalLink ? 'noopener noreferrer' : undefined}
                                className="inline-flex items-center gap-1 font-semibold underline underline-offset-2 hover:opacity-80"
                            >
                                <span>{announcement.linkLabel || t('systemBanner.learnMore')}</span>
                                {isExternalLink && <ExternalLink className="size-3" />}
                            </a>
                        )}
                    </div>

                    {announcement.dismissible && (
                        <button
                            type="button"
                            onClick={handleDismiss}
                            aria-label={t('common.close')}
                            className="inline-flex size-5 shrink-0 items-center justify-center rounded opacity-75 transition-opacity hover:opacity-100 cursor-pointer"
                        >
                            <X className="size-3.5" />
                        </button>
                    )}
                </div>
            )}
        </div>
    );
}
