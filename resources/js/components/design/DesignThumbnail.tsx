import { Link } from '@inertiajs/react';
import { type ReactNode, useState } from 'react';
import { PageTypeIcon } from '@/components/docs/PageTypeIcon';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import { paperSide } from '@/lib/design/geometry';
import { isUntitled } from '@/lib/docsApi';
import { cn } from '@/lib/utils';
import type { DesignSummary } from '@/types/design';

/** The picture of a design, or a sign of its kind while there is none. */
export function DesignPicture({ design, className }: { design: DesignSummary; className?: string }) {
    const [isMissing, setIsMissing] = useState(false);
    if (!design.thumbnail_url || isMissing)
        return <PageTypeIcon contentType={design.kind} className="h-1/3 max-h-10 w-auto" />;
    return (
        <img
            src={design.thumbnail_url}
            alt=""
            loading="lazy"
            {...(design.kind === 'design' && { width: design.width, height: design.height })}
            className={cn('bg-white object-contain', className)}
            onError={() => setIsMissing(true)}
        />
    );
}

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
                <DesignPicture design={design} className="h-auto max-h-full w-auto max-w-full shadow-sm" />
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
                    {t(`design.library.kind.${design.kind}`)}
                    {design.kind === 'design' &&
                        ` · ${paperSide(design.width, design.unit)} × ${paperSide(design.height, design.unit)} ${design.unit}`}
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
