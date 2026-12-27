import { router } from '@inertiajs/react';
import { type FormEvent, useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
import { PAPER_SIZES } from '@/lib/design/presets';
import { docsProjectName, docsRequest, GENERAL_DOCS_KEY } from '@/lib/docsApi';
import type { PageSpaceDto } from '@/types/docs';
import { Choice } from './DesignFields';
import type { DesignUnit } from '@/types/design';

const CUSTOM = 'custom';
const SIZES = PAPER_SIZES.flatMap(({ sizes }) => sizes);

/** Names a new design and gives it a size and a place. It opens in the editor once it is made. */
export function CreateDesignForm({
    projectId,
    issueKey,
    places,
    onCreated,
}: {
    /** The project to suggest. */
    projectId?: number;
    /** Also shows the design on this issue. */
    issueKey?: string;
    /** Where the person can add designs; asked for when left out. */
    places?: PageSpaceDto[];
    onCreated: () => void;
}) {
    const { t } = useTranslation();
    const [loaded, setLoaded] = useState<PageSpaceDto[] | null>(places ?? null);
    const [picked, setPicked] = useState<string | null>(null);
    const [title, setTitle] = useState('');
    const [sizeKey, setSizeKey] = useState('a4');
    const [custom, setCustom] = useState({ width: '210', height: '297', unit: 'mm' as DesignUnit });
    const [error, setError] = useState<string | null>(null);
    const [creating, setCreating] = useState(false);

    useEffect(() => {
        if (places) return;
        void docsRequest<{ projects: PageSpaceDto[] }>('GET', '/docs/projects').then((res) => {
            setLoaded(res.ok && res.data ? res.data.projects : []);
            if (!res.ok) setError(res.message ?? t('docs.errors.generic'));
        });
    }, [places, t]);

    const open = loaded ?? [];
    const suggested =
        open.find((place) => projectId && place.project_id === projectId) ??
        open.find((place) => !place.project_id) ??
        open[0];
    const place = open.find((candidate) => String(candidate.id) === picked) ?? suggested;
    const number = (text: string) => Number(text.replace(',', '.'));
    const size =
        sizeKey === CUSTOM
            ? { width: number(custom.width), height: number(custom.height), unit: custom.unit }
            : SIZES.find((candidate) => candidate.key === sizeKey);
    const isSized = Boolean(size && size.width > 0 && size.height > 0);

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        if (!place || !size) return;
        setCreating(true);
        setError(null);
        const res = await docsRequest<{ url: string }>('POST', '/designs', {
            title: title.trim() || 'Untitled',
            width: size.width,
            height: size.height,
            unit: size.unit,
            project_key: place.project_id ? place.key : GENERAL_DOCS_KEY,
            issue_key: issueKey,
        });
        setCreating(false);
        if (!res.ok || !res.data) {
            setError(res.message ?? t('docs.errors.createFailed'));
            return;
        }
        onCreated();
        router.visit(res.data.url);
    };

    return (
        <form onSubmit={submit} className="space-y-4" data-testid="create-design-form">
            <div className="space-y-1.5">
                <Label htmlFor="create-design-title">{t('globalCreate.doc.title')}</Label>
                <Input
                    id="create-design-title"
                    autoFocus
                    maxLength={500}
                    value={title}
                    placeholder={t('docs.untitled')}
                    onChange={(event) => setTitle(event.target.value)}
                />
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
                <div className="min-w-0 space-y-1.5">
                    <Label htmlFor="create-design-size">{t('design.library.size')}</Label>
                    <Select value={sizeKey} onValueChange={setSizeKey}>
                        <SelectTrigger id="create-design-size">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            {SIZES.map((option) => (
                                <SelectItem key={option.key} value={option.key}>
                                    {t(`design.sizes.${option.key}` as TranslationKey)} · {option.width} ×{' '}
                                    {option.height} {option.unit}
                                </SelectItem>
                            ))}
                            <SelectItem value={CUSTOM}>{t('design.library.customSize')}</SelectItem>
                        </SelectContent>
                    </Select>
                </div>
                <div className="min-w-0 space-y-1.5">
                    <Label htmlFor="create-design-project">{t('globalCreate.doc.project')}</Label>
                    <Select value={place ? String(place.id) : ''} onValueChange={setPicked}>
                        <SelectTrigger id="create-design-project">
                            <SelectValue placeholder={loaded ? undefined : t('common.loading')} />
                        </SelectTrigger>
                        <SelectContent>
                            {open.map((option) => (
                                <SelectItem key={option.id} value={String(option.id)}>
                                    {docsProjectName(option, t)}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>
            </div>
            {sizeKey === CUSTOM && (
                <div className="flex flex-wrap items-end gap-3">
                    {(['width', 'height'] as const).map((side) => (
                        <div key={side} className="space-y-1.5">
                            <Label htmlFor={`create-design-${side}`}>{t(`design.resize.${side}`)}</Label>
                            <Input
                                id={`create-design-${side}`}
                                value={custom[side]}
                                inputMode="decimal"
                                className="w-24 tabular-nums"
                                onChange={(event) => setCustom({ ...custom, [side]: event.target.value })}
                            />
                        </div>
                    ))}
                    <Choice
                        label={t('design.resize.unit')}
                        isLabelHidden
                        className="w-20"
                        value={custom.unit}
                        options={(['mm', 'cm', 'in', 'px'] as const).map((unit) => [unit, unit])}
                        onChange={(unit) => setCustom({ ...custom, unit })}
                    />
                </div>
            )}
            {error && (
                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                    {error}
                </p>
            )}
            <div className="flex justify-end">
                <Button type="submit" disabled={creating || !place || !isSized} data-testid="create-design-submit">
                    {t('design.library.submit')}
                </Button>
            </div>
        </form>
    );
}
