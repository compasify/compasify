import { ArrowDown, ArrowUp, Settings2 } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useProjectPreferences } from '@/hooks/useProjectPreferences';
import { useTranslation } from '@/i18n';

export interface ProjectWidget {
    id: string;
    title: string;
    content: ReactNode;
    wide?: boolean;
}

export function ProjectWidgets({
    projectId,
    preference,
    widgets,
    headerLeft,
}: {
    projectId: number;
    preference: 'summaryWidgets' | 'reportWidgets';
    widgets: ProjectWidget[];
    headerLeft?: ReactNode;
}) {
    const { t } = useTranslation();
    const { preferences, save } = useProjectPreferences(projectId);
    const defaults = widgets.map(({ id }) => id);
    const visible = (preferences[preference] ?? defaults).filter((id) => defaults.includes(id));
    const [draft, setDraft] = useState<string[] | null>(null);
    const [saving, setSaving] = useState(false);
    const controls = [...(draft ?? []), ...defaults.filter((id) => !draft?.includes(id))];

    function move(index: number, offset: number) {
        if (!draft || index + offset < 0 || index + offset >= draft.length) return;
        const next = [...draft];
        [next[index], next[index + offset]] = [next[index + offset], next[index]];
        setDraft(next);
    }

    return (
        <>
            <div className={`flex flex-wrap items-center gap-2 ${headerLeft ? 'justify-between' : 'justify-end'}`}>
                {headerLeft && <div className="min-w-0 flex-1">{headerLeft}</div>}
                <Popover open={draft !== null} onOpenChange={(open) => !saving && setDraft(open ? visible : null)}>
                    <PopoverTrigger asChild>
                        <Button
                            variant="outline"
                            size="sm"
                            className="h-8 shrink-0 gap-1.5 bg-[var(--bg-canvas)] text-[13px]"
                        >
                            <Settings2 className="size-3.5" />
                            {t('projectWidgets.customize')}
                        </Button>
                    </PopoverTrigger>
                    <PopoverContent align="end" className="w-80 space-y-3">
                        <fieldset disabled={saving} className="space-y-1">
                            <legend className="mb-2 text-sm font-semibold">{t('projectWidgets.customize')}</legend>
                            {controls.map((id, index) => {
                                const title = widgets.find((widget) => widget.id === id)?.title ?? id;
                                const checked = draft?.includes(id) ?? false;
                                return (
                                    <div key={id} className="flex min-h-8 items-center justify-between gap-2">
                                        <label className="flex items-center gap-2 text-sm">
                                            <Checkbox
                                                checked={checked}
                                                onCheckedChange={(on) =>
                                                    setDraft((current) =>
                                                        on
                                                            ? [...(current ?? []), id]
                                                            : (current ?? []).filter((item) => item !== id),
                                                    )
                                                }
                                            />
                                            {title}
                                        </label>
                                        {checked && (
                                            <div className="flex">
                                                <Button
                                                    variant="ghost"
                                                    size="icon"
                                                    className="size-7"
                                                    aria-label={t('projectWidgets.moveUp', { title })}
                                                    disabled={index === 0}
                                                    onClick={() => move(index, -1)}
                                                >
                                                    <ArrowUp />
                                                </Button>
                                                <Button
                                                    variant="ghost"
                                                    size="icon"
                                                    className="size-7"
                                                    aria-label={t('projectWidgets.moveDown', { title })}
                                                    disabled={index === (draft?.length ?? 0) - 1}
                                                    onClick={() => move(index, 1)}
                                                >
                                                    <ArrowDown />
                                                </Button>
                                            </div>
                                        )}
                                    </div>
                                );
                            })}
                        </fieldset>
                        <div className="flex justify-between gap-2">
                            <Button variant="ghost" size="sm" disabled={saving} onClick={() => setDraft(defaults)}>
                                {t('projectWidgets.defaults')}
                            </Button>
                            <Button
                                size="sm"
                                disabled={saving}
                                onClick={async () => {
                                    if (!draft) return;
                                    setSaving(true);
                                    const ok = await save({ [preference]: draft });
                                    setSaving(false);
                                    if (ok) setDraft(null);
                                }}
                            >
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </PopoverContent>
                </Popover>
            </div>
            {visible.length === 0 && (
                <p role="status" className="text-sm text-[var(--text-muted)]">
                    {t('projectWidgets.none')}
                </p>
            )}
            <div className="grid grid-cols-1 items-stretch gap-4 lg:grid-cols-2" data-testid={preference}>
                {visible.map((id) => {
                    const widget = widgets.find((entry) => entry.id === id);
                    return (
                        widget && (
                            <div key={id} className={widget.wide ? 'lg:col-span-2' : undefined} data-widget={id}>
                                {widget.content}
                            </div>
                        )
                    );
                })}
            </div>
        </>
    );
}
