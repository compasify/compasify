import { FileDown, FileImage, FileSpreadsheet, FileText, FileUp, type LucideIcon, Shapes } from 'lucide-react';
import { useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { downloadCsv } from '@/lib/csv';
import { cn } from '@/lib/utils';
import {
    csvRows,
    download,
    EXPORT_FORMATS,
    exportBoard,
    type ExportFormat,
    type ExportSource,
    fileName,
    sectionsOf,
} from '@/lib/whiteboard/export';
import { webAddress } from '@/lib/whiteboard/links';
import { TOOL_KEYS } from './WhiteboardPalette';

const FORMAT_ICONS: Record<ExportFormat, LucideIcon> = {
    png: FileImage,
    svg: Shapes,
    pdf: FileText,
    docx: FileText,
    csv: FileSpreadsheet,
    json: FileDown,
};
const SCALES = [1, 2, 3, 4];

export function ExportDialog({
    source,
    selection,
    onClose,
}: {
    source: ExportSource;
    selection: Set<string>;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [format, setFormat] = useState<ExportFormat>('png');
    const [onlySelected, setOnlySelected] = useState(false);
    const [background, setBackground] = useState(true);
    const [bySection, setBySection] = useState(true);
    const [scale, setScale] = useState(2);
    const [busy, setBusy] = useState(false);
    const elements = onlySelected ? source.elements.filter((el) => selection.has(el.id)) : source.elements;
    const hasSections = sectionsOf(elements).length > 0;

    const run = async () => {
        setBusy(true);
        const chosen = { ...source, elements };
        try {
            if (format === 'csv') downloadCsv(fileName(source.title, 'csv'), csvRows(chosen));
            else {
                const blob = await exportBoard(format, chosen, {
                    scale,
                    background,
                    bySection,
                    otherItems: t('whiteboardHub.export.otherItems'),
                });
                download(blob, fileName(source.title, format === 'json' ? 'whiteboard.json' : format));
            }
            onClose();
        } catch {
            toast.error(t('whiteboardHub.export.failed'));
            setBusy(false);
        }
    };
    const option = (id: string, label: string, value: boolean, onChange: (value: boolean) => void) => (
        <div className="flex items-center justify-between gap-3">
            <Label htmlFor={id} className="font-normal">
                {label}
            </Label>
            <Switch id={id} checked={value} onCheckedChange={onChange} />
        </div>
    );

    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="max-w-lg" data-testid="whiteboard-export">
                <DialogHeader>
                    <DialogTitle>{t('whiteboardHub.export.title')}</DialogTitle>
                    <DialogDescription>{t(`whiteboardHub.export.hints.${format}`)}</DialogDescription>
                </DialogHeader>
                <div className="space-y-4">
                    <div
                        role="radiogroup"
                        aria-label={t('whiteboardHub.export.format')}
                        className="grid grid-cols-2 gap-2 sm:grid-cols-3"
                    >
                        {EXPORT_FORMATS.map((item) => {
                            const Icon = FORMAT_ICONS[item];
                            return (
                                <button
                                    key={item}
                                    type="button"
                                    role="radio"
                                    aria-checked={format === item}
                                    onClick={() => setFormat(item)}
                                    className={cn(
                                        'flex cursor-pointer items-center gap-2 rounded-lg border p-3 text-left text-sm font-medium',
                                        format === item
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                            : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]',
                                    )}
                                    data-testid={`whiteboard-export-${item}`}
                                >
                                    <Icon className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                                    {t(`whiteboardHub.export.formats.${item}`)}
                                </button>
                            );
                        })}
                    </div>
                    <div className="space-y-3">
                        {selection.size > 0 &&
                            option(
                                'whiteboard-export-selection',
                                t('whiteboardHub.export.onlySelected', { count: selection.size }),
                                onlySelected,
                                setOnlySelected,
                            )}
                        {(format === 'png' || format === 'svg') &&
                            option(
                                'whiteboard-export-background',
                                t('whiteboardHub.export.background'),
                                background,
                                setBackground,
                            )}
                        {format === 'pdf' &&
                            hasSections &&
                            option(
                                'whiteboard-export-sections',
                                t('whiteboardHub.export.bySection'),
                                bySection,
                                setBySection,
                            )}
                        {format === 'png' && (
                            <div className="flex items-center justify-between gap-3 text-sm">
                                {t('whiteboardHub.export.scale')}
                                <div className="flex gap-0.5 rounded-md bg-[var(--bg-subtle)] p-0.5">
                                    {SCALES.map((item) => (
                                        <button
                                            key={item}
                                            type="button"
                                            aria-pressed={scale === item}
                                            onClick={() => setScale(item)}
                                            className={cn(
                                                'cursor-pointer rounded px-2.5 py-1 text-xs font-medium',
                                                scale === item
                                                    ? 'bg-[var(--bg-elevated)] shadow-2xs'
                                                    : 'text-[var(--text-secondary)]',
                                            )}
                                        >
                                            {item}x
                                        </button>
                                    ))}
                                </div>
                            </div>
                        )}
                    </div>
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="button"
                            disabled={busy || elements.length === 0}
                            onClick={() => void run()}
                            data-testid="whiteboard-export-run"
                        >
                            {t('whiteboardHub.export.run')}
                        </Button>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}

export const IMPORT_TYPES = '.json,.excalidraw,.csv,.tsv,.txt,image/png,image/jpeg,image/gif,image/webp';

export function ImportDialog({ onFiles, onClose }: { onFiles: (files: File[]) => void; onClose: () => void }) {
    const { t } = useTranslation();
    const input = useRef<HTMLInputElement>(null);
    const [over, setOver] = useState(false);
    const take = (files: FileList | null) => {
        if (!files?.length) return;
        onFiles([...files]);
        onClose();
    };
    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="max-w-lg" data-testid="whiteboard-import">
                <DialogHeader>
                    <DialogTitle>{t('whiteboardHub.import.title')}</DialogTitle>
                    <DialogDescription>{t('whiteboardHub.import.hint')}</DialogDescription>
                </DialogHeader>
                <button
                    type="button"
                    onClick={() => input.current?.click()}
                    onDragOver={(event) => {
                        event.preventDefault();
                        setOver(true);
                    }}
                    onDragLeave={() => setOver(false)}
                    onDrop={(event) => {
                        event.preventDefault();
                        take(event.dataTransfer.files);
                    }}
                    className={cn(
                        'flex w-full cursor-pointer flex-col items-center gap-2 rounded-lg border-2 border-dashed p-6 text-sm hover:bg-[var(--bg-hover)]',
                        over ? 'border-[var(--accent-primary)]' : 'border-[var(--border-default)]',
                    )}
                >
                    <FileUp className="h-6 w-6 text-[var(--text-muted)]" />
                    {t('whiteboardHub.import.drop')}
                </button>
                <input
                    ref={input}
                    type="file"
                    multiple
                    hidden
                    accept={IMPORT_TYPES}
                    onChange={(event) => take(event.target.files)}
                    data-testid="whiteboard-import-input"
                />
                <ul className="mt-4 list-disc space-y-1 pl-5 text-sm text-[var(--text-secondary)]">
                    {(['board', 'excalidraw', 'table', 'image'] as const).map((kind) => (
                        <li key={kind}>{t(`whiteboardHub.import.kinds.${kind}`)}</li>
                    ))}
                </ul>
            </DialogContent>
        </Dialog>
    );
}

/** The address and name of a link card. */
export function LinkDialog({
    initial,
    onSave,
    onClose,
}: {
    initial: { href?: string; text?: string } | null;
    onSave: (href: string, name: string) => void;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [href, setHref] = useState(initial?.href ?? '');
    const [name, setName] = useState(initial?.text ?? '');
    const [wrong, setWrong] = useState(false);
    const save = (event: React.FormEvent) => {
        event.preventDefault();
        const typed = href.trim();
        const address = webAddress(/^[a-z][a-z\d+.-]*:/i.test(typed) ? typed : `https://${typed}`);
        if (!address) return setWrong(true);
        onSave(address, name.trim() || (initial ? address : ''));
        onClose();
    };
    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="max-w-md" data-testid="whiteboard-link-dialog">
                <DialogHeader>
                    <DialogTitle>{t(initial ? 'whiteboardHub.link.edit' : 'whiteboardHub.link.add')}</DialogTitle>
                    <DialogDescription>{t('whiteboardHub.link.hint')}</DialogDescription>
                </DialogHeader>
                <form onSubmit={save} className="space-y-4">
                    <div className="space-y-1.5">
                        <Label htmlFor="whiteboard-link-href">{t('whiteboardHub.link.address')}</Label>
                        <Input
                            id="whiteboard-link-href"
                            autoFocus
                            required
                            maxLength={2000}
                            value={href}
                            placeholder="https://"
                            aria-invalid={wrong}
                            onChange={(event) => {
                                setHref(event.target.value);
                                setWrong(false);
                            }}
                        />
                        {wrong && <p className="text-xs text-[var(--danger-fg)]">{t('whiteboardHub.link.wrong')}</p>}
                    </div>
                    <div className="space-y-1.5">
                        <Label htmlFor="whiteboard-link-name">{t('whiteboardHub.link.name')}</Label>
                        <Input
                            id="whiteboard-link-name"
                            maxLength={300}
                            value={name}
                            onChange={(event) => setName(event.target.value)}
                        />
                    </div>
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit">{t(initial ? 'common.save' : 'common.add')}</Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

export function ShortcutsDialog({ editable, onClose }: { editable: boolean; onClose: () => void }) {
    const { t } = useTranslation();
    const view: [string, string][] = [
        [t('whiteboardHub.find'), 'Ctrl+F'],
        [t('whiteboardHub.fit'), 'Shift+1'],
        [t('whiteboardHub.fitSelection'), 'Shift+2'],
        [t('whiteboardHub.zoomReset'), '0'],
        [t('whiteboardHub.fullscreen'), 'F'],
        [t('whiteboardHub.hideTools'), 'Ctrl+.'],
        [t('whiteboardHub.tool.hand'), t('whiteboardHub.keys.space')],
    ];
    const edit: [string, string][] = [
        [t('whiteboardHub.undo'), 'Ctrl+Z'],
        [t('whiteboardHub.redo'), 'Ctrl+Shift+Z'],
        [t('whiteboardHub.duplicate'), 'Ctrl+D'],
        [t('whiteboardHub.keys.dragCopy'), t('whiteboardHub.keys.altDrag')],
        [t('whiteboardHub.group'), 'Ctrl+G'],
        [t('whiteboardHub.ungroup'), 'Ctrl+Shift+G'],
        [t('whiteboardHub.lock'), 'Ctrl+Shift+L'],
        [t('whiteboardHub.bold'), 'Ctrl+B'],
        [t('whiteboardHub.toFront'), ']'],
        [t('whiteboardHub.toBack'), '['],
        [t('whiteboardHub.keys.noSnap'), t('whiteboardHub.keys.ctrlDrag')],
        [t('whiteboardHub.keys.ratio'), t('whiteboardHub.keys.shiftDrag')],
        [t('whiteboardHub.addIssues'), 'I'],
    ];
    const tools = TOOL_KEYS.map(({ tool, key }): [string, string] => [t(`whiteboardHub.tool.${tool}`), key]);
    const list = (title: string, rows: [string, string][]) => (
        <section className="space-y-1.5">
            <h3 className="text-xs font-semibold text-[var(--text-muted)]">{title}</h3>
            <dl className="space-y-1">
                {rows.map(([label, keys]) => (
                    <div key={label} className="flex items-center justify-between gap-3 text-sm">
                        <dt>{label}</dt>
                        <dd>
                            <kbd className="rounded border border-[var(--border-default)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] whitespace-nowrap">
                                {keys}
                            </kbd>
                        </dd>
                    </div>
                ))}
            </dl>
        </section>
    );
    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="max-h-[85dvh] max-w-2xl overflow-y-auto" data-testid="whiteboard-shortcuts">
                <DialogHeader>
                    <DialogTitle>{t('whiteboardHub.shortcuts')}</DialogTitle>
                </DialogHeader>
                <div className="grid gap-6 sm:grid-cols-2">
                    {editable && list(t('whiteboardHub.tools'), tools)}
                    <div className="space-y-6">
                        {list(t('whiteboardHub.keys.view'), view)}
                        {editable && list(t('whiteboardHub.keys.edit'), edit)}
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}
