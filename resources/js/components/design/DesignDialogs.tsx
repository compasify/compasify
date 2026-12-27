import { Download, RotateCcw, Upload } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Skeleton } from '@/components/ui/skeleton';
import { type TranslationKey, useTranslation } from '@/i18n';
import { fromUnit, paperSide } from '@/lib/design/geometry';
import { PAPER_SIZES, type PaperSize } from '@/lib/design/presets';
import { SLIDE_SIZES } from '@/lib/design/slides';
import { docsRequest } from '@/lib/docsApi';
import { cn } from '@/lib/utils';
import type { DesignDocument, DesignOp, DesignUnit, DesignVersion } from '@/types/design';
import { Segment, Slider } from './DesignColor';
import { useDesignEditor } from './DesignContext';
import { Choice, Tick } from './DesignFields';
import { SheetPicture } from './DesignSheetView';

export type DialogKey = 'export' | 'resize' | 'bulk' | 'versions';
interface DialogProps {
    onClose: () => void;
}

export function SizeButton({
    size,
    active,
    onPick,
}: {
    size: PaperSize;
    active?: boolean;
    onPick: (size: PaperSize) => void;
}) {
    const { t } = useTranslation();
    const scale = 40 / Math.max(size.width, size.height);
    return (
        <button
            type="button"
            aria-pressed={active}
            className={cn(
                'flex items-center gap-3 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] p-2.5 text-left hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]',
                active && 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]',
            )}
            onClick={() => onPick(size)}
        >
            <span className="flex h-10 w-10 shrink-0 items-center justify-center">
                <span
                    className="border border-[var(--border-strong)] bg-white shadow-2xs"
                    style={{ width: Math.max(6, size.width * scale), height: Math.max(6, size.height * scale) }}
                />
            </span>
            <span className="min-w-0">
                <span className="block truncate text-sm font-medium">
                    {t(`design.sizes.${size.key}` as TranslationKey)}
                </span>
                <span className="block text-xs text-[var(--text-secondary)] tabular-nums">
                    {size.width} × {size.height} {size.unit}
                </span>
            </span>
        </button>
    );
}

export function CustomSize({
    width,
    height,
    unit,
    label,
    onPick,
}: {
    width: number;
    height: number;
    unit: DesignUnit;
    label: string;
    onPick: (size: PaperSize) => void;
}) {
    const { t } = useTranslation();
    const [form, setForm] = useState({
        width: String(paperSide(width, unit)),
        height: String(paperSide(height, unit)),
        unit,
    });
    const number = (text: string) => Number(text.replace(',', '.'));
    const pixels = [number(form.width), number(form.height)].map((side) => fromUnit(side, form.unit));
    const isValid = pixels.every((side) => side >= 16 && side <= 20_000);
    return (
        <form
            className="flex flex-wrap items-end gap-2"
            onSubmit={(event) => {
                event.preventDefault();
                if (isValid)
                    onPick({ key: 'custom', width: number(form.width), height: number(form.height), unit: form.unit });
            }}
        >
            {(['width', 'height'] as const).map((side) => (
                <label key={side} className="text-xs text-[var(--text-secondary)]">
                    {t(`design.resize.${side}`)}
                    <Input
                        value={form[side]}
                        inputMode="decimal"
                        className="mt-1 h-9 w-24 tabular-nums"
                        onChange={(event) => setForm({ ...form, [side]: event.target.value })}
                    />
                </label>
            ))}
            <Choice
                label={t('design.resize.unit')}
                isLabelHidden
                className="w-20"
                value={form.unit}
                options={(['mm', 'cm', 'in', 'px'] as const).map((unit) => [unit, unit])}
                onChange={(next) =>
                    setForm({
                        width: String(paperSide(pixels[0], next)),
                        height: String(paperSide(pixels[1], next)),
                        unit: next,
                    })
                }
            />
            <Button type="submit" disabled={!isValid}>
                {label}
            </Button>
        </form>
    );
}

export function SizeList({
    onPick,
    isActive,
}: {
    onPick: (size: PaperSize) => void;
    isActive?: (size: PaperSize) => boolean;
}) {
    const { t } = useTranslation();
    const { isSlides } = useDesignEditor();
    if (isSlides) {
        return (
            <div className="grid gap-2 sm:grid-cols-3">
                {SLIDE_SIZES.map((size) => (
                    <SizeButton key={size.key} size={size} active={isActive?.(size)} onPick={onPick} />
                ))}
            </div>
        );
    }
    return PAPER_SIZES.map(({ group, sizes }) => (
        <section key={group}>
            <h3 className="mb-2 text-xs font-semibold text-[var(--text-secondary)]">
                {t(`design.sizes.group_${group}`)}
            </h3>
            <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
                {sizes.map((size) => (
                    <SizeButton key={size.key} size={size} active={isActive?.(size)} onPick={onPick} />
                ))}
            </div>
        </section>
    ));
}

export function DesignDialog({ open, onClose }: DialogProps & { open: DialogKey | null }) {
    const { t } = useTranslation();
    const { isSlides } = useDesignEditor();
    return (
        <Dialog open={!!open} onOpenChange={(next) => !next && onClose()}>
            {open && (
                <DialogContent
                    className={cn((open === 'resize' || open === 'versions') && 'max-w-3xl')}
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {t(isSlides && open === 'resize' ? 'design.slides.sizeTitle' : `design.${open}.title`)}
                            </DialogTitle>
                            <DialogDescription>
                                {t(isSlides && open === 'resize' ? 'design.slides.sizeHint' : `design.${open}.hint`)}
                            </DialogDescription>
                        </DialogHeader>
                    }
                >
                    {open === 'export' && <ExportForm onClose={onClose} />}
                    {open === 'resize' && <ResizeForm onClose={onClose} />}
                    {open === 'bulk' && <BulkForm onClose={onClose} />}
                    {open === 'versions' && <Versions onClose={onClose} />}
                </DialogContent>
            )}
        </Dialog>
    );
}

function ExportForm({ onClose }: DialogProps) {
    const { t } = useTranslation();
    const { store, sheet, sheetSize, pageId, isSlides } = useDesignEditor();
    const { pages } = store.document;
    const formats = isSlides ? (['pptx', 'pdf', 'png', 'jpg'] as const) : (['pdf', 'png', 'jpg', 'svg'] as const);
    const [format, setFormat] = useState<'pptx' | 'pdf' | 'png' | 'jpg' | 'svg'>(formats[0]);
    const [which, setWhich] = useState('all');
    const [scale, setScale] = useState(2);
    const [quality, setQuality] = useState(90);
    const [transparent, setTransparent] = useState(false);
    const [bleed, setBleed] = useState(false);
    const [marks, setMarks] = useState(false);
    const [busy, setBusy] = useState(false);
    const isPicture = format === 'png' || format === 'jpg';
    const current = pages.findIndex((page) => page.id === sheet.id) + 1;

    const download = async () => {
        setBusy(true);
        const query = new URLSearchParams({ format });
        if (which === 'current') query.set('page', sheet.id);
        else if (which !== 'all') query.set('page', which);
        if (isPicture) query.set('scale', String(scale));
        if (format === 'jpg') query.set('quality', String(quality));
        if (format === 'png' && transparent) query.set('transparent', 'true');
        if (format === 'pdf' && bleed) query.set('bleed', 'true');
        if (format === 'pdf' && marks) query.set('crop_marks', 'true');
        try {
            const response = await fetch(`/docs/${pageId}/design/export?${query}`, {
                headers: { Accept: 'application/json, */*' },
            });
            if (!response.ok) {
                const body = await response.json().catch(() => null);
                toast.error(body?.message ?? t('design.export.failed'));
                return;
            }
            const name = /filename\*=UTF-8''([^;]+)/.exec(response.headers.get('content-disposition') ?? '')?.[1];
            const link = document.createElement('a');
            link.href = URL.createObjectURL(await response.blob());
            link.download = name ? decodeURIComponent(name) : `design.${format}`;
            link.click();
            setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
            onClose();
        } catch {
            toast.error(t('design.export.failed'));
        } finally {
            setBusy(false);
        }
    };

    return (
        <div className="space-y-4">
            <div className="flex gap-1 rounded-md bg-[var(--bg-subtle)] p-0.5 text-sm">
                {formats.map((item) => (
                    <Segment key={item} active={format === item} onClick={() => setFormat(item)}>
                        {item === 'pptx' ? 'PowerPoint' : item.toUpperCase()}
                    </Segment>
                ))}
            </div>
            <p className="text-xs text-[var(--text-secondary)]">{t(`design.export.about_${format}`)}</p>
            {pages.length > 1 && (
                <div>
                    <Choice
                        label={t(isSlides ? 'design.slides.slides' : 'design.export.pages')}
                        value={which === 'all' || which === 'current' ? which : 'some'}
                        options={[
                            ['all', t(isSlides ? 'design.slides.all' : 'design.export.all', { count: pages.length })],
                            [
                                'current',
                                t(isSlides ? 'design.slides.current' : 'design.export.current', { number: current }),
                            ],
                            ['some', t(isSlides ? 'design.slides.some' : 'design.export.some')],
                        ]}
                        onChange={(next) => setWhich(next === 'some' ? '1-2' : next)}
                    />
                    {which !== 'all' && which !== 'current' && (
                        <Input
                            value={which}
                            placeholder="1, 3-5"
                            aria-label={t('design.export.some')}
                            className="mt-2"
                            onChange={(event) => setWhich(event.target.value)}
                        />
                    )}
                </div>
            )}
            {isPicture && (
                <div>
                    <Slider
                        label={t('design.export.size')}
                        value={scale}
                        min={0.5}
                        max={6}
                        step={0.5}
                        unit="×"
                        onChange={setScale}
                    />
                    <p className="text-xs text-[var(--text-secondary)] tabular-nums">
                        {Math.round(sheetSize.w * scale)} × {Math.round(sheetSize.h * scale)} px
                    </p>
                </div>
            )}
            {format === 'jpg' && (
                <Slider label={t('design.export.quality')} value={quality} min={30} max={100} onChange={setQuality} />
            )}
            {format === 'png' && (
                <Tick
                    label={t('design.export.transparent')}
                    checked={transparent}
                    onChange={setTransparent}
                    className="text-sm"
                />
            )}
            {format === 'pdf' && !isSlides && (
                <Tick label={t('design.export.bleed')} checked={bleed} onChange={setBleed} className="text-sm" />
            )}
            {format === 'pdf' && !isSlides && (
                <Tick label={t('design.export.marks')} checked={marks} onChange={setMarks} className="text-sm" />
            )}
            <Button className="w-full" disabled={busy} onClick={() => void download()}>
                <Download className="h-4 w-4" />
                {t(busy ? 'design.export.working' : 'design.export.go')}
            </Button>
        </div>
    );
}

function ResizeForm({ onClose }: DialogProps) {
    const { t } = useTranslation();
    const { store, isSlides } = useDesignEditor();
    const { document: design, run } = store;
    const [arrange, setArrange] = useState(true);
    const pick = (size: PaperSize) => {
        const [width, height] = [fromUnit(size.width, size.unit), fromUnit(size.height, size.unit)];
        run([
            arrange
                ? { op: 'resize', width, height, unit: size.unit }
                : { op: 'update_design', set: { width, height, unit: size.unit } },
        ]);
        onClose();
    };
    const setBleed = (on: boolean) => run([{ op: 'update_design', set: { bleed: on ? 11.34 : 0 } }]);
    return (
        <div className="space-y-5">
            <CustomSize
                width={design.width}
                height={design.height}
                unit={design.unit}
                label={t('design.resize.go')}
                onPick={pick}
            />
            <div className="space-y-2 text-sm">
                <Tick label={t('design.resize.arrange')} checked={arrange} onChange={setArrange} />
                {!isSlides && <Tick label={t('design.resize.bleed')} checked={!!design.bleed} onChange={setBleed} />}
            </div>
            <SizeList
                isActive={(size) =>
                    Math.abs(fromUnit(size.width, size.unit) - design.width) < 1 &&
                    Math.abs(fromUnit(size.height, size.unit) - design.height) < 1
                }
                onPick={pick}
            />
        </div>
    );
}

/** Reads a table pasted from a spreadsheet, or CSV with quotes. */
export function readRows(raw: string): Record<string, string>[] {
    const separator = raw.includes('\t') ? '\t' : raw.split('\n')[0].includes(';') ? ';' : ',';
    const rows: string[][] = [[]];
    let cell = '';
    let quoted = false;
    const text = raw.replace(/\r\n?/g, '\n').trim();
    for (let at = 0; at < text.length; at += 1) {
        const char = text[at];
        if (quoted) {
            if (char !== '"') cell += char;
            else if (text[at + 1] === '"') cell += text[(at += 1)];
            else quoted = false;
        } else if (char === '"' && cell === '') quoted = true;
        else if (char === separator || char === '\n') {
            rows.at(-1)!.push(cell);
            cell = '';
            if (char === '\n') rows.push([]);
        } else cell += char;
    }
    rows.at(-1)!.push(cell);
    const [head, ...body] = rows;
    return body
        .filter((row) => row.some((value) => value.trim()))
        .map((row) => Object.fromEntries(head.map((name, index) => [name.trim(), row[index]?.trim() ?? ''])));
}

function BulkForm({ onClose }: DialogProps) {
    const { t } = useTranslation();
    const fileInput = useRef<HTMLInputElement>(null);
    const { store, sheet } = useDesignEditor();
    const names = useMemo(() => {
        const all = JSON.stringify(sheet.elements).matchAll(/\{\{\s*([^{}"]+?)\s*\}\}/g);
        return [...new Set([...all].map((match) => match[1]))];
    }, [sheet.elements]);
    const [raw, setRaw] = useState(names.length > 0 ? `${names.join('\t')}\n` : '');
    const rows = useMemo(() => (raw.trim() ? readRows(raw) : []), [raw]);
    const missing = names.filter((name) => rows.length > 0 && !(name in rows[0]));
    return (
        <div className="space-y-3">
            {names.length === 0 ? (
                <p className="rounded-md bg-[var(--warning-bg)] p-2.5 text-sm text-[var(--warning-fg)]">
                    {t('design.bulk.noNames', { example: '{{name}}' })}
                </p>
            ) : (
                <p className="text-sm">{t('design.bulk.names', { names: names.join(', ') })}</p>
            )}
            <textarea
                value={raw}
                rows={9}
                aria-label={t('design.bulk.table')}
                placeholder={t('design.bulk.table')}
                className="w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-2 font-mono text-xs whitespace-pre"
                onChange={(event) => setRaw(event.target.value)}
            />
            <Button variant="outline" size="sm" onClick={() => fileInput.current?.click()}>
                <Upload />
                {t('design.bulk.file')}
            </Button>
            <input
                ref={fileInput}
                type="file"
                accept=".csv,.tsv,.txt"
                className="hidden"
                onChange={(event) => void event.target.files?.[0]?.text().then(setRaw)}
            />
            {missing.length > 0 && (
                <p className="text-xs text-[var(--danger-fg)]">
                    {t('design.bulk.missing', { names: missing.join(', ') })}
                </p>
            )}
            <Button
                className="w-full"
                disabled={
                    names.length === 0 ||
                    rows.length === 0 ||
                    missing.length > 0 ||
                    rows.length + store.document.pages.length > 200
                }
                onClick={() => {
                    store.run([{ op: 'copy_page', page: sheet.id, rows }]);
                    onClose();
                }}
            >
                {t('design.bulk.go', { count: rows.length })}
            </Button>
        </div>
    );
}

function Versions({ onClose }: DialogProps) {
    const { t, locale } = useTranslation();
    const { engine, generation, store, pageId } = useDesignEditor();
    const [versions, setVersions] = useState<DesignVersion[] | null>(null);
    const [name, setName] = useState('');
    const [picked, setPicked] = useState<number | null>(null);
    const [shown, setShown] = useState<DesignDocument | null>(null);
    const endpoint = `/docs/${pageId}/design/versions`;

    const load = async () => {
        const answer = await docsRequest<{ versions: DesignVersion[] }>('GET', endpoint);
        setVersions(answer.data?.versions ?? []);
    };
    useEffect(() => {
        void load();
        // eslint-disable-next-line react-hooks/exhaustive-deps -- read once when the dialog opens
    }, []);
    useEffect(() => {
        if (!picked) return;
        let active = true;
        setShown(null);
        void docsRequest<{ document: DesignDocument }>('GET', `${endpoint}/${picked}`).then((answer) => {
            if (!active || !answer.data) return;
            setShown(answer.data.document);
            void engine.needFonts(
                answer.data.document.pages.flatMap((page) => page.elements.flatMap((element) => element.font ?? [])),
            );
        });
        return () => {
            active = false;
        };
    }, [endpoint, engine, picked]);

    const save = async () => {
        const answer = await docsRequest('POST', endpoint, { name: name.trim() });
        if (answer.ok) setName('');
        else toast.error(answer.message ?? t('design.versions.failed'));
        await load();
    };
    const restore = async () => {
        const answer = await store.onServer(() =>
            docsRequest<{ undo: DesignOp[] }>('POST', `${endpoint}/${picked}/restore`),
        );
        if (!answer.ok) {
            toast.error(answer.message ?? t('design.versions.failed'));
            return;
        }
        toast.success(t('design.versions.restored'));
        onClose();
    };

    return (
        <div className="grid gap-4 sm:grid-cols-[15rem_1fr]">
            <div>
                {store.editable && (
                    <form
                        className="mb-3 flex gap-1.5"
                        onSubmit={(event) => {
                            event.preventDefault();
                            if (name.trim()) void save();
                        }}
                    >
                        <Input
                            value={name}
                            maxLength={160}
                            placeholder={t('design.versions.name')}
                            aria-label={t('design.versions.name')}
                            className="h-8"
                            onChange={(event) => setName(event.target.value)}
                        />
                        <Button type="submit" size="sm" disabled={!name.trim()}>
                            {t('common.save')}
                        </Button>
                    </form>
                )}
                {versions === null && <Skeleton className="h-32 w-full" />}
                {versions?.length === 0 && (
                    <p className="text-sm text-[var(--text-secondary)]">{t('design.versions.none')}</p>
                )}
                <ul className="max-h-96 space-y-0.5 overflow-y-auto">
                    {versions?.map((version) => (
                        <li key={version.id}>
                            <button
                                type="button"
                                aria-pressed={picked === version.id}
                                className={cn(
                                    'w-full rounded-md px-2 py-1.5 text-left text-sm hover:bg-[var(--bg-hover)]',
                                    picked === version.id && 'bg-[var(--accent-subtle)]',
                                )}
                                onClick={() => setPicked(version.id)}
                            >
                                {version.name ?? new Date(version.created_at).toLocaleString(locale)}
                                <span className="block text-xs text-[var(--text-secondary)]">
                                    {[
                                        version.name && new Date(version.created_at).toLocaleString(locale),
                                        version.author,
                                    ]
                                        .filter(Boolean)
                                        .join(' · ')}
                                </span>
                            </button>
                        </li>
                    ))}
                </ul>
            </div>
            <div>
                {!picked && <p className="text-sm text-[var(--text-secondary)]">{t('design.versions.pick')}</p>}
                {picked && !shown && <Skeleton className="h-80 w-full" />}
                {shown && (
                    <>
                        {store.editable && (
                            <Button size="sm" className="mb-3" onClick={() => void restore()}>
                                <RotateCcw className="h-3.5 w-3.5" />
                                {t('design.versions.restore')}
                            </Button>
                        )}
                        <div className="max-h-[60vh] space-y-3 overflow-y-auto bg-[var(--bg-subtle)] p-3">
                            {shown.pages.map((page) => (
                                <SheetPicture
                                    key={page.id}
                                    engine={engine}
                                    generation={generation}
                                    page={page}
                                    width={page.width ?? shown.width}
                                    height={page.height ?? shown.height}
                                    prefix="version-"
                                    className="mx-auto max-h-96 max-w-full bg-white"
                                />
                            ))}
                        </div>
                    </>
                )}
            </div>
        </div>
    );
}
