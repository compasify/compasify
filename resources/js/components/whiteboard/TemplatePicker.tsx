import { Search } from 'lucide-react';
import { memo, useMemo, useState } from 'react';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { boardPicture, canvasMeasure } from '@/lib/whiteboard/render';
import {
    type BoardTemplate,
    findTemplates,
    TEMPLATE_CATEGORIES,
    type TemplateCategory,
    templateElements,
} from '@/lib/whiteboard/templates';

const TemplatePreview = memo(function TemplatePreview({ id, locale }: { id: string; locale: string }) {
    const src = useMemo(() => {
        const { svg } = boardPicture(templateElements(id, locale), {
            issues: new Map(),
            images: new Map(),
            measure: canvasMeasure(),
        });
        return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
    }, [id, locale]);
    return <img src={src} alt="" loading="lazy" className="h-full w-full object-contain p-1.5" />;
});

/** Every template with a picture of it, by group and by words. */
export function TemplatePicker({
    value,
    onPick,
    blank = false,
    className,
}: {
    value?: string;
    onPick: (id: string) => void;
    /** Offers an empty board first. */
    blank?: boolean;
    className?: string;
}) {
    const { t, locale } = useTranslation();
    const [query, setQuery] = useState('');
    const [category, setCategory] = useState<TemplateCategory | null>(null);
    const found = findTemplates(query, category);
    const say = (text: BoardTemplate['name']) => text[locale === 'vi' ? 0 : 1];
    const tile = (id: string, name: string, hint: string, picture: React.ReactNode) => (
        <button
            key={id}
            type="button"
            aria-pressed={value === undefined ? undefined : value === id}
            onClick={() => onPick(id)}
            className={cn(
                'flex cursor-pointer flex-col overflow-hidden rounded-lg border text-left',
                value === id
                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                    : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]',
            )}
            data-testid={`whiteboard-template-${id}`}
        >
            {/* The pictures are drawn on paper, whatever the theme. */}
            <span className="flex h-28 w-full shrink-0 items-center justify-center border-b border-[var(--border-subtle)] bg-white">
                {picture}
            </span>
            <span className="p-2.5">
                <span className="block text-sm font-medium">{name}</span>
                <span className="mt-0.5 block text-xs text-[var(--text-muted)]">{hint}</span>
            </span>
        </button>
    );
    return (
        <div className={cn('flex min-h-0 flex-col gap-3', className)}>
            <div className="flex flex-wrap items-center gap-2">
                <div className="relative w-full sm:w-60">
                    <Search className="pointer-events-none absolute top-1/2 left-2.5 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        value={query}
                        placeholder={t('whiteboardHub.templates.search')}
                        aria-label={t('whiteboardHub.templates.search')}
                        className="pl-8"
                        onChange={(event) => setQuery(event.target.value)}
                        onKeyDown={(event) => event.key === 'Enter' && event.preventDefault()}
                    />
                </div>
                <div role="group" aria-label={t('whiteboardHub.templates.groups')} className="flex flex-wrap gap-1">
                    {[null, ...TEMPLATE_CATEGORIES].map((item) => (
                        <button
                            key={item ?? 'all'}
                            type="button"
                            aria-pressed={category === item}
                            onClick={() => setCategory(item)}
                            className={cn(
                                'h-8 cursor-pointer rounded-md px-2.5 text-xs font-medium',
                                category === item
                                    ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]',
                            )}
                        >
                            {t(`whiteboardHub.templates.group.${item ?? 'all'}`)}
                        </button>
                    ))}
                </div>
            </div>
            <div className="grid min-h-0 flex-1 auto-rows-max grid-cols-2 gap-3 overflow-y-auto p-0.5 sm:grid-cols-3 lg:grid-cols-4">
                {blank &&
                    !query.trim() &&
                    !category &&
                    tile('', t('whiteboardHub.templates.blank'), t('whiteboardHub.templates.blankHint'), null)}
                {found.map((template) =>
                    tile(
                        template.id,
                        say(template.name),
                        say(template.hint),
                        <TemplatePreview id={template.id} locale={locale} />,
                    ),
                )}
                {found.length === 0 && (
                    <p className="col-span-full py-10 text-center text-sm text-[var(--text-muted)]">
                        {t('whiteboardHub.templates.none')}
                    </p>
                )}
            </div>
        </div>
    );
}

export function TemplateDialog({ onPick, onClose }: { onPick: (id: string) => void; onClose: () => void }) {
    const { t } = useTranslation();
    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="flex h-[85dvh] max-w-5xl flex-col" data-testid="whiteboard-templates">
                <DialogHeader>
                    <DialogTitle>{t('whiteboardHub.templates.title')}</DialogTitle>
                    <DialogDescription>{t('whiteboardHub.templates.hint')}</DialogDescription>
                </DialogHeader>
                <TemplatePicker
                    className="flex-1"
                    onPick={(id) => {
                        onPick(id);
                        onClose();
                    }}
                />
            </DialogContent>
        </Dialog>
    );
}
