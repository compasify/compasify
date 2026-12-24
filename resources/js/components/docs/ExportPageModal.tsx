import {
    Download,
    FileArchive,
    FileCode2,
    FileSpreadsheet,
    FileText,
    FileType2,
    FolderTree,
    Printer,
} from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

type ExportFormat = 'pdf' | 'docx' | 'md' | 'html' | 'zip';
type ExportScope = 'single' | 'subtree';
type BundleFormat = 'md' | 'html';

export function ExportPageModal({
    open,
    onOpenChange,
    pageId,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    pageId: number;
}) {
    const { t } = useTranslation();
    const [scope, setScope] = useState<ExportScope>('single');
    const [format, setFormat] = useState<ExportFormat>('pdf');
    const [bundleFormat, setBundleFormat] = useState<BundleFormat>('md');
    const [includeAssets, setIncludeAssets] = useState(true);

    const handleScopeChange = (nextScope: ExportScope) => {
        setScope(nextScope);
        if (nextScope === 'subtree' && format !== 'pdf' && format !== 'zip') {
            setFormat('zip');
        }
    };

    const handleFormatChange = (nextFormat: ExportFormat) => {
        setFormat(nextFormat);
        if (nextFormat === 'zip' && scope === 'single') {
            setScope('subtree');
        }
    };

    const formats: {
        key: ExportFormat;
        label: string;
        desc: string;
        icon: React.ReactNode;
        supportsSubtree: boolean;
    }[] = [
        {
            key: 'pdf',
            label: 'PDF (.pdf)',
            desc: t('docs.export.pdfUnicodeDesc'),
            icon: <FileType2 className="h-5 w-5" />,
            supportsSubtree: true,
        },
        {
            key: 'docx',
            label: 'Word (.docx)',
            desc: t('docs.export.docxDesc'),
            icon: <FileSpreadsheet className="h-5 w-5" />,
            supportsSubtree: false,
        },
        {
            key: 'md',
            label: 'Markdown (.md)',
            desc: t('docs.export.mdDesc'),
            icon: <FileText className="h-5 w-5" />,
            supportsSubtree: false,
        },
        {
            key: 'html',
            label: 'HTML (.html)',
            desc: t('docs.export.htmlDesc'),
            icon: <FileCode2 className="h-5 w-5" />,
            supportsSubtree: false,
        },
        {
            key: 'zip',
            label: t('docs.export.zipLabel'),
            desc: t('docs.export.zipDesc'),
            icon: <FileArchive className="h-5 w-5" />,
            supportsSubtree: true,
        },
    ];

    const params = new URLSearchParams({
        format,
        scope,
        include_assets: includeAssets ? 'true' : 'false',
    });
    if (format === 'zip') {
        params.set('bundle_format', bundleFormat);
    }
    const href = `/docs/${pageId}/export?${params.toString()}`;

    const openPrint = () => {
        const win = window.open(`/docs/${pageId}/print`, '_blank');
        if (!win) return;
        win.addEventListener('load', () => {
            win.focus();
            win.print();
        });
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-lg" data-testid="export-page-modal">
                <DialogHeader>
                    <DialogTitle>{t('docs.export.title')}</DialogTitle>
                    <DialogDescription>{t('docs.export.description')}</DialogDescription>
                </DialogHeader>

                <div className="space-y-4">
                    <div className="space-y-1.5">
                        <Label className="text-xs font-medium text-[var(--text-secondary)]">
                            {t('docs.export.scope')}
                        </Label>
                        <div className="grid grid-cols-2 gap-2" role="radiogroup" aria-label={t('docs.export.scope')}>
                            {(
                                [
                                    { key: 'single', label: t('docs.export.scopeSingle'), icon: DocsLineIcon },
                                    { key: 'subtree', label: t('docs.export.scopeSubtree'), icon: FolderTree },
                                ] as const
                            ).map((opt) => {
                                const Icon = opt.icon;
                                const active = scope === opt.key;
                                return (
                                    <button
                                        key={opt.key}
                                        type="button"
                                        role="radio"
                                        aria-checked={active}
                                        data-testid={`export-scope-${opt.key}`}
                                        onClick={() => handleScopeChange(opt.key)}
                                        className={`flex cursor-pointer items-center gap-2 rounded-lg border px-3 py-2 text-left text-xs font-medium transition-colors ${
                                            active
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--text-primary)]'
                                                : 'border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
                                        }`}
                                    >
                                        <Icon className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                                        <span className="truncate">{opt.label}</span>
                                    </button>
                                );
                            })}
                        </div>
                    </div>

                    <div className="space-y-2" role="radiogroup" aria-label={t('docs.export.format')}>
                        {formats.map((f) => {
                            const disabled = scope === 'subtree' && !f.supportsSubtree;
                            const active = format === f.key;
                            return (
                                <button
                                    key={f.key}
                                    type="button"
                                    role="radio"
                                    aria-checked={active}
                                    disabled={disabled}
                                    data-testid={`export-format-${f.key}`}
                                    onClick={() => handleFormatChange(f.key)}
                                    className={`flex w-full items-center gap-3 rounded-lg border p-3 text-left transition-colors ${
                                        disabled
                                            ? 'cursor-not-allowed border-[var(--border-subtle)] opacity-45'
                                            : active
                                              ? 'cursor-pointer border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                              : 'cursor-pointer border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <span className="text-[var(--accent-fg)]">{f.icon}</span>
                                    <span className="min-w-0 flex-1">
                                        <span className="block text-sm font-semibold text-[var(--text-primary)]">
                                            {f.label}
                                        </span>
                                        <span className="block text-xs text-[var(--text-secondary)]">{f.desc}</span>
                                    </span>
                                </button>
                            );
                        })}
                    </div>

                    {format === 'zip' && (
                        <div className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] px-3 py-2">
                            <Label htmlFor="export-bundle-format" className="text-sm text-[var(--text-primary)]">
                                {t('docs.export.bundleFormat')}
                            </Label>
                            <Select
                                value={bundleFormat}
                                onValueChange={(v) => setBundleFormat(v === 'html' ? 'html' : 'md')}
                            >
                                <SelectTrigger
                                    id="export-bundle-format"
                                    className="w-44"
                                    data-testid="export-bundle-format"
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="md">{t('docs.export.bundleMd')}</SelectItem>
                                    <SelectItem value="html">{t('docs.export.bundleHtml')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                    )}

                    <div className="flex items-center justify-between rounded-lg border border-[var(--border-subtle)] px-3 py-2">
                        <Label htmlFor="export-include-assets" className="text-sm text-[var(--text-primary)]">
                            {t('docs.export.includeAssets')}
                        </Label>
                        <Switch id="export-include-assets" checked={includeAssets} onCheckedChange={setIncludeAssets} />
                    </div>
                </div>

                <div className="flex flex-wrap justify-between gap-2 pt-1">
                    <Button type="button" variant="outline" onClick={openPrint} data-testid="export-print">
                        <Printer className="h-4 w-4" />
                        {t('docs.export.print')}
                    </Button>
                    <Button asChild data-testid="export-download">
                        <a href={href} download onClick={() => onOpenChange(false)}>
                            <Download className="h-4 w-4" />
                            {t('docs.export.download')}
                        </a>
                    </Button>
                </div>
            </DialogContent>
        </Dialog>
    );
}
