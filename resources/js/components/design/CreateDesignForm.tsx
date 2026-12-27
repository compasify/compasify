import { router } from '@inertiajs/react';
import { AppWindow, Brush, FileUp, X } from 'lucide-react';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
import { PAPER_SIZES } from '@/lib/design/presets';
import { docsProjectName, docsRequest, GENERAL_DOCS_KEY } from '@/lib/docsApi';
import type { PageSpaceDto } from '@/types/docs';
import { Choice } from './DesignFields';
import { MAX_INTERFACE_BYTES, saveInterface, SCREENS, type ScreenKey } from '@/lib/interface-design/file';
import { cn } from '@/lib/utils';
import type { DesignKind, DesignUnit } from '@/types/design';

const CUSTOM = 'custom';
const BLANK = 'blank';
const KINDS = [
    ['design', Brush],
    ['interface', AppWindow],
] as const;
const LAST_KIND = 'compasify.design-kind';

function lastKind(): DesignKind {
    try {
        return localStorage.getItem(LAST_KIND) === 'interface' ? 'interface' : 'design';
    } catch {
        return 'design';
    }
}
const SIZES = PAPER_SIZES.flatMap(({ sizes }) => sizes);

/** Names a new design and gives it a size and a place. It opens in the editor once it is made. */
export function CreateDesignForm({
    projectId,
    issueKey,
    places,
    file: dropped = null,
    onCreated,
}: {
    /** The project to suggest. */
    projectId?: number;
    /** Also shows the design on this issue. */
    issueKey?: string;
    /** Where the person can add designs; asked for when left out. */
    places?: PageSpaceDto[];
    /** A design file to begin with. */
    file?: File | null;
    onCreated: () => void;
}) {
    const { t } = useTranslation();
    const [loaded, setLoaded] = useState<PageSpaceDto[] | null>(places ?? null);
    const [picked, setPicked] = useState<string | null>(null);
    const [title, setTitle] = useState('');
    const [kind, setKind] = useState<DesignKind>(() => (dropped ? 'interface' : lastKind()));
    const [screen, setScreen] = useState<ScreenKey | typeof BLANK>('web');
    const [file, setFile] = useState(dropped);
    const picker = useRef<HTMLInputElement>(null);
    const isInterface = kind === 'interface';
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
        if (!place || (!isInterface && !size)) return;
        if (isInterface && file && file.size > MAX_INTERFACE_BYTES) {
            setError(t('interface.file.tooLarge', { size: MAX_INTERFACE_BYTES / 1024 / 1024 }));
            return;
        }
        setCreating(true);
        setError(null);
        const res = await docsRequest<{ page_id: number; url: string }>('POST', '/designs', {
            title: title.trim() || (isInterface && file?.name.replace(/\.fig$/i, '')) || 'Untitled',
            ...(isInterface ? { kind } : { width: size?.width, height: size?.height, unit: size?.unit }),
            project_key: place.project_id ? place.key : GENERAL_DOCS_KEY,
            issue_key: issueKey,
        });
        if (!res.ok || !res.data) {
            setCreating(false);
            setError(res.message ?? t('docs.errors.createFailed'));
            return;
        }
        const { page_id, url } = res.data;
        if (isInterface && file) {
            const saved = await saveInterface(page_id, { file, version: 0 }).catch(() => null);
            // The page is there; its menu takes the file again.
            if (!saved?.ok) toast.error(saved?.message || t('interface.file.unreadable', { name: file.name }));
        }
        try {
            localStorage.setItem(LAST_KIND, kind);
        } catch {
            // Without storage the form starts on the first kind.
        }
        setCreating(false);
        onCreated();
        const isScreen = isInterface && !file && screen !== BLANK;
        router.visit(isScreen ? `${url}${url.includes('?') ? '&' : '?'}screen=${screen}` : url);
    };

    return (
        <form onSubmit={submit} className="space-y-4" data-testid="create-design-form">
            <div role="radiogroup" aria-label={t('design.library.kindLabel')} className="grid gap-3 sm:grid-cols-2">
                {KINDS.map(([key, Icon]) => (
                    <button
                        key={key}
                        type="button"
                        role="radio"
                        aria-checked={kind === key}
                        data-testid={`create-design-kind-${key}`}
                        className={cn(
                            'flex items-start gap-3 rounded-lg border border-[var(--border-default)] p-3 text-left hover:bg-[var(--bg-hover)]',
                            kind === key &&
                                'border-[var(--accent-primary)] bg-[var(--accent-subtle)] hover:bg-[var(--accent-subtle)]',
                        )}
                        onClick={() => setKind(key)}
                    >
                        <Icon className="mt-0.5 h-5 w-5 shrink-0 text-[var(--accent-fg)]" />
                        <span className="min-w-0">
                            <span className="block text-sm font-medium text-[var(--text-primary)]">
                                {t(`design.library.kind.${key}`)}
                            </span>
                            <span className="block text-xs text-[var(--text-secondary)]">
                                {t(`design.library.kindHint.${key}`)}
                            </span>
                        </span>
                    </button>
                ))}
            </div>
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
                    <Label htmlFor="create-design-size">
                        {t(isInterface ? 'design.library.startWith' : 'design.library.size')}
                    </Label>
                    {isInterface ? (
                        <Select
                            value={file ? 'file' : screen}
                            onValueChange={(value) => {
                                if (value === 'file') {
                                    picker.current?.click();
                                    return;
                                }
                                setFile(null);
                                setScreen(value as ScreenKey | typeof BLANK);
                            }}
                        >
                            <SelectTrigger id="create-design-size">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {(Object.keys(SCREENS) as ScreenKey[]).map((key) => (
                                    <SelectItem key={key} value={key}>
                                        {t(`design.library.screen.${key}`)} · {SCREENS[key].width} ×{' '}
                                        {SCREENS[key].height}
                                    </SelectItem>
                                ))}
                                <SelectItem value={BLANK}>{t('design.library.screen.blank')}</SelectItem>
                                <SelectItem value="file">{t('design.library.screen.file')}</SelectItem>
                            </SelectContent>
                        </Select>
                    ) : (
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
                    )}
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
            {isInterface && file && (
                <p className="flex items-center gap-2 rounded-md bg-[var(--bg-subtle)] px-3 py-2 text-sm">
                    <FileUp className="h-4 w-4 shrink-0 text-[var(--text-secondary)]" />
                    <span className="min-w-0 flex-1 truncate">{file.name}</span>
                    <button
                        type="button"
                        aria-label={t('interface.remove')}
                        className="rounded p-1 hover:bg-[var(--bg-hover)]"
                        onClick={() => setFile(null)}
                    >
                        <X className="h-4 w-4" />
                    </button>
                </p>
            )}
            <input
                ref={picker}
                type="file"
                accept=".fig"
                className="hidden"
                data-testid="create-design-file"
                onChange={(event) => {
                    const chosen = event.target.files?.[0];
                    event.target.value = '';
                    if (chosen) setFile(chosen);
                }}
            />
            {!isInterface && sizeKey === CUSTOM && (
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
                <Button
                    type="submit"
                    disabled={creating || !place || (!isInterface && !isSized)}
                    data-testid="create-design-submit"
                >
                    {t('design.library.submit')}
                </Button>
            </div>
        </form>
    );
}
