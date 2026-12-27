import { ArrowRight, Search, Trash2, X } from 'lucide-react';
import { useMemo, useState } from 'react';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { BLUEPRINT_CATEGORIES, type BlueprintCategory, type ProjectTemplateBlueprintDto } from '@/types/org';
import { hasBoard } from './ProjectBoardPreview';
import { TemplateIllustration } from './TemplateIllustration';
import { useBlueprintText } from './useBlueprintText';

type Group = BlueprintCategory | 'blank';
type Filter = 'all' | Group;

const GROUP_ORDER: Group[] = [...BLUEPRINT_CATEGORIES, 'blank'];

function groupOf(bp: ProjectTemplateBlueprintDto): Group {
    if (bp.key === 'blank') return 'blank';
    if (bp.is_custom) return 'custom';
    return bp.category;
}

function groupsOf(bp: ProjectTemplateBlueprintDto): Group[] {
    const primary = groupOf(bp);
    if (primary !== bp.category) return [primary];
    return [primary, ...(bp.extra_categories ?? []).filter((c) => c !== primary)];
}

function TemplateCard({
    blueprint,
    onUse,
    onDelete,
}: {
    blueprint: ProjectTemplateBlueprintDto;
    onUse: (bp: ProjectTemplateBlueprintDto) => void;
    onDelete?: (bp: ProjectTemplateBlueprintDto) => void;
}) {
    const { t } = useTranslation();
    const { nameOf, descriptionOf } = useBlueprintText();
    const color = blueprint.color || '#0C66E4';
    const isBlank = blueprint.key === 'blank';

    return (
        <div
            role="button"
            tabIndex={0}
            aria-label={nameOf(blueprint)}
            data-testid={`template-card-${blueprint.key}`}
            onClick={() => onUse(blueprint)}
            onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    onUse(blueprint);
                }
            }}
            className="group flex cursor-pointer flex-col overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] text-left transition-[border-color,box-shadow,transform] duration-150 hover:-translate-y-0.5 hover:border-[var(--border-strong)] hover:shadow-[var(--shadow-md)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
        >
            <div
                className="relative h-36 px-4 pt-4"
                style={{
                    background: isBlank ? 'var(--bg-surface)' : `color-mix(in srgb, ${color} 7%, var(--bg-surface))`,
                }}
            >
                <TemplateIllustration blueprint={blueprint} />
                {onDelete && (
                    <button
                        type="button"
                        aria-label={t('templates.deleteTemplate')}
                        data-testid={`delete-custom-template-${blueprint.custom_template_id}`}
                        onClick={(e) => {
                            e.stopPropagation();
                            onDelete(blueprint);
                        }}
                        className="absolute top-2 right-2 cursor-pointer rounded-md bg-[var(--bg-elevated)] p-1.5 text-[var(--text-muted)] opacity-0 shadow-[var(--shadow-sm)] transition-opacity group-hover:opacity-100 hover:text-[var(--danger-fg)] focus-visible:opacity-100"
                    >
                        <Trash2 className="h-3.5 w-3.5" />
                    </button>
                )}
            </div>
            <div className="flex flex-1 flex-col gap-1.5 border-t border-[var(--border-subtle)] px-4 pt-3 pb-3.5">
                <p className="text-sm font-semibold text-[var(--text-primary)]">{nameOf(blueprint)}</p>
                <p className="line-clamp-2 text-[13px] leading-5 text-[var(--text-secondary)]">
                    {descriptionOf(blueprint)}
                </p>
                <div className="mt-auto flex items-center justify-between gap-2 pt-2 text-xs text-[var(--text-muted)]">
                    <span className="truncate">
                        {isBlank
                            ? t('templates.blankModelHint')
                            : !hasBoard(blueprint)
                              ? t('templates.noBoard')
                              : `${blueprint.base_template === 'scrum' ? 'Scrum' : 'Kanban'} · ${t('templates.columnsCount', { count: blueprint.board.columns.length })}`}
                    </span>
                    <span className="hidden shrink-0 items-center gap-1 font-medium text-[var(--accent-fg)] group-hover:flex group-focus-visible:flex">
                        {t('templates.useTemplate')}
                        <ArrowRight className="h-3.5 w-3.5" />
                    </span>
                </div>
            </div>
        </div>
    );
}

export function TemplateCatalog({
    blueprints,
    onUse,
    onDelete,
}: {
    blueprints: ProjectTemplateBlueprintDto[];
    onUse: (bp: ProjectTemplateBlueprintDto) => void;
    onDelete?: (bp: ProjectTemplateBlueprintDto) => void;
}) {
    const { t } = useTranslation();
    const { nameOf, descriptionOf } = useBlueprintText();
    const [filter, setFilter] = useState<Filter>('all');
    const [query, setQuery] = useState('');

    const counts = useMemo(() => {
        const map = new Map<Group, number>();
        for (const bp of blueprints) {
            for (const g of groupsOf(bp)) map.set(g, (map.get(g) ?? 0) + 1);
        }
        return map;
    }, [blueprints]);

    const groups = GROUP_ORDER.filter((g) => g === 'custom' || (counts.get(g) ?? 0) > 0);
    const q = query.trim().toLowerCase();

    const visible = blueprints.filter((bp) => {
        if (filter !== 'all' && !groupsOf(bp).includes(filter)) return false;
        if (!q) return true;
        return (
            nameOf(bp).toLowerCase().includes(q) ||
            descriptionOf(bp).toLowerCase().includes(q) ||
            bp.key.toLowerCase().includes(q)
        );
    });

    const ordered = GROUP_ORDER.flatMap((group) => visible.filter((bp) => groupOf(bp) === group));

    const label = (f: Filter) => t(`templates.categories.${f}` as const);
    const renderCard = (bp: ProjectTemplateBlueprintDto) => (
        <TemplateCard
            key={bp.key}
            blueprint={bp}
            onUse={onUse}
            onDelete={onDelete && bp.is_custom && bp.custom_template_id ? onDelete : undefined}
        />
    );

    return (
        <div className="flex flex-col gap-6 lg:flex-row lg:gap-8" data-testid="project-template-gallery">
            <nav aria-label={t('templates.galleryTitle')} className="lg:w-52 lg:shrink-0">
                <div
                    className="-mx-1 flex gap-1 overflow-x-auto px-1 pb-1 lg:sticky lg:top-20 lg:flex-col lg:overflow-visible"
                    role="tablist"
                >
                    {(['all', ...groups] as Filter[]).map((f) => {
                        const active = filter === f;
                        const count = f === 'all' ? blueprints.length : (counts.get(f) ?? 0);
                        return (
                            <button
                                key={f}
                                type="button"
                                role="tab"
                                aria-selected={active}
                                data-testid={`template-category-${f}`}
                                onClick={() => setFilter(f)}
                                className={cn(
                                    'flex shrink-0 cursor-pointer items-center justify-between gap-3 rounded-md px-3 py-2 text-left text-sm whitespace-nowrap transition-colors',
                                    active
                                        ? 'bg-[var(--accent-subtle)] font-medium text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]',
                                )}
                            >
                                <span>{label(f)}</span>
                                <span
                                    className={cn(
                                        'text-xs tabular-nums',
                                        active ? 'text-[var(--accent-fg)]' : 'text-[var(--text-muted)]',
                                    )}
                                >
                                    {count}
                                </span>
                            </button>
                        );
                    })}
                </div>
            </nav>

            <div className="min-w-0 flex-1 space-y-6">
                <div className="relative max-w-md">
                    <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        value={query}
                        onChange={(e) => setQuery(e.target.value)}
                        placeholder={t('templates.searchPlaceholder')}
                        aria-label={t('templates.searchPlaceholder')}
                        data-testid="template-search-input"
                        className="h-10 pr-9 pl-9"
                    />
                    {query && (
                        <button
                            type="button"
                            aria-label={t('templates.clearSearch')}
                            onClick={() => setQuery('')}
                            className="absolute top-1/2 right-2 -translate-y-1/2 cursor-pointer rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
                        >
                            <X className="h-3.5 w-3.5" />
                        </button>
                    )}
                </div>

                {ordered.length === 0 ? (
                    <div className="rounded-lg border border-dashed border-[var(--border-default)] px-6 py-14 text-center">
                        <p className="text-sm font-medium text-[var(--text-primary)]">
                            {filter === 'custom' && !q
                                ? t('templates.noCustomTemplates')
                                : t('templates.noTemplatesMatch')}
                        </p>
                        {filter === 'custom' && !q && (
                            <p className="mt-1 text-sm text-[var(--text-muted)]">
                                {t('templates.customTemplatesHint')}
                            </p>
                        )}
                    </div>
                ) : (
                    <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">{ordered.map(renderCard)}</div>
                )}
            </div>
        </div>
    );
}
