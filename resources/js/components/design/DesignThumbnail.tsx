import { Link } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import { paperSide } from '@/lib/design/geometry';
import { isUntitled } from '@/lib/docsApi';
import type { DesignSummary } from '@/types/design';

/** A design as a picture with its name. The whole card opens it; `actions` sit on the picture. */
export function DesignThumbnail({
    design,
    detail,
    actions,
    onOpen,
}: {
    design: DesignSummary;
    detail?: ReactNode;
    actions?: ReactNode;
    onOpen?: () => void;
}) {
    const { t } = useTranslation();
    const title = isUntitled(design.title) ? t('docs.untitled') : design.title;
    return (
        <article
            className="group relative flex min-w-0 flex-col overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] shadow-2xs focus-within:border-[var(--accent-primary)] hover:border-[var(--border-strong)]"
            data-testid={`design-card-${design.id}`}
        >
            <div className="flex aspect-[4/3] items-center justify-center overflow-hidden bg-[var(--bg-subtle)] p-3">
                <img
                    src={design.thumbnail_url}
                    alt=""
                    loading="lazy"
                    width={design.width}
                    height={design.height}
                    className="h-auto max-h-full w-auto max-w-full bg-white object-contain shadow-sm"
                />
            </div>
            <div className="min-w-0 space-y-1 border-t border-[var(--border-subtle)] px-3 py-2.5">
                <Link
                    href={design.url}
                    onClick={onOpen}
                    className="block truncate text-sm font-medium text-[var(--text-primary)] outline-none after:absolute after:inset-0"
                >
                    {title}
                </Link>
                <p className="truncate text-xs text-[var(--text-secondary)] tabular-nums">
                    {paperSide(design.width, design.unit)} × {paperSide(design.height, design.unit)} {design.unit}
                    {design.page_count > 1 && ` · ${t('design.library.pages', { count: design.page_count })}`}
                </p>
                {detail}
            </div>
            {actions && <div className="absolute top-2 right-2 z-10 flex gap-1">{actions}</div>}
            {design.archived_at && (
                <Badge variant="outline" className="absolute top-2 left-2 bg-[var(--bg-elevated)]">
                    {t('design.library.archived')}
                </Badge>
            )}
        </article>
    );
}
