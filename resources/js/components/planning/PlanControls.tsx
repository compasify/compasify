import { router } from '@inertiajs/react';
import { ChevronDown, Link2, Share2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { ToolbarToggle } from '@/components/boards/ToolbarToggle';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';

export interface PlanFilters {
    teams: number[];
    releases: number[];
    epics: number[];
}

const keys = ['teams', 'releases', 'epics'] as const;

function patch(url: string, filters: PlanFilters, shared: boolean, onFinish: () => void) {
    router.patch(
        url,
        { ...filters, shared },
        {
            preserveScroll: true,
            preserveState: true,
            onError: (e) => toast.error(Object.values(e).join(' ')),
            onFinish,
        },
    );
}

/** Narrows a plan by team, release and epic; its owner can keep the result for everyone. */
export function PlanFilterMenus({
    url,
    owner,
    shared,
    saved,
    filters,
    options,
    onChange,
}: {
    url: string;
    owner: boolean;
    shared: boolean;
    saved: PlanFilters;
    filters: PlanFilters;
    options: Record<keyof PlanFilters, ReadonlyMap<number, string>>;
    onChange: (filters: PlanFilters) => void;
}) {
    const { t } = useTranslation();
    const [busy, setBusy] = useState(false);
    const changed = keys.some(
        (key) => filters[key].length !== saved[key].length || filters[key].some((id) => !saved[key].includes(id)),
    );
    return (
        <>
            {keys.map((key) => {
                const selected = filters[key];
                return (
                    <Popover key={key}>
                        <PopoverTrigger asChild>
                            <Button
                                variant="outline"
                                size="sm"
                                className={
                                    selected.length
                                        ? 'h-8 border-current bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'h-8'
                                }
                            >
                                {t(`planning.${key}`)}
                                {selected.length > 0 && ` (${selected.length})`}
                                <ChevronDown className="size-3.5" />
                            </Button>
                        </PopoverTrigger>
                        <PopoverContent align="start" className="scrollbar-thin max-h-72 w-64 overflow-y-auto p-1.5">
                            {options[key].size === 0 && (
                                <p className="px-2 py-1.5 text-xs text-[var(--text-muted)]">{t('common.noResults')}</p>
                            )}
                            {[...options[key]].map(([id, name]) => (
                                <label
                                    key={id}
                                    className="flex cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-xs hover:bg-[var(--bg-hover)]"
                                >
                                    <Checkbox
                                        aria-label={name}
                                        checked={selected.includes(id)}
                                        onCheckedChange={(on) =>
                                            onChange({
                                                ...filters,
                                                [key]: on ? [...selected, id] : selected.filter((x) => x !== id),
                                            })
                                        }
                                    />
                                    <span className="min-w-0 truncate">{name}</span>
                                </label>
                            ))}
                        </PopoverContent>
                    </Popover>
                );
            })}
            {keys.some((key) => filters[key].length > 0) && (
                <Button
                    variant="ghost"
                    size="sm"
                    className="h-8"
                    onClick={() => onChange({ teams: [], releases: [], epics: [] })}
                >
                    {t('agile.board.clearFilters')}
                </Button>
            )}
            {owner && changed && (
                <Button
                    size="sm"
                    className="h-8"
                    disabled={busy}
                    onClick={() => {
                        setBusy(true);
                        patch(url, filters, shared, () => setBusy(false));
                    }}
                >
                    {t('planning.saveFilters')}
                </Button>
            )}
        </>
    );
}

export function PlanShare({
    url,
    owner,
    shared,
    saved,
}: {
    url: string;
    owner: boolean;
    shared: boolean;
    saved: PlanFilters;
}) {
    const { t } = useTranslation();
    const [busy, setBusy] = useState(false);
    if (!owner && !shared) return null;
    return (
        <Popover>
            <PopoverTrigger asChild>
                <ToolbarToggle icon={Share2} label={t('planning.shareTitle')} active={shared} />
            </PopoverTrigger>
            <PopoverContent align="end" className="w-72 space-y-3 p-3.5 text-xs">
                {owner && (
                    <label className="flex cursor-pointer items-start justify-between gap-3">
                        <span>{t('planning.share')}</span>
                        <Switch
                            aria-label={t('planning.share')}
                            checked={shared}
                            disabled={busy}
                            onCheckedChange={(on) => {
                                setBusy(true);
                                patch(url, saved, on, () => setBusy(false));
                            }}
                        />
                    </label>
                )}
                {shared && (
                    <Button
                        variant="outline"
                        size="sm"
                        className="w-full"
                        onClick={() =>
                            void navigator.clipboard
                                .writeText(location.href)
                                .then(() => toast.success(t('planning.copied')))
                        }
                    >
                        <Link2 className="size-3.5" />
                        {t('planning.copy')}
                    </Button>
                )}
            </PopoverContent>
        </Popover>
    );
}
