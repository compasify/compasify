import { Download, FileCode2, FileText, Printer, FileType2 } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';

type ExportFormat = 'md' | 'html' | 'pdf';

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
    const [format, setFormat] = useState<ExportFormat>('md');
    const [includeAssets, setIncludeAssets] = useState(true);

    const formats: { key: ExportFormat; label: string; desc: string; icon: React.ReactNode }[] = [
        { key: 'md', label: 'Markdown (.md)', desc: t('docs.export.mdDesc'), icon: <FileText className="h-5 w-5" /> },
        {
            key: 'html',
            label: 'HTML (.html)',
            desc: t('docs.export.htmlDesc'),
            icon: <FileCode2 className="h-5 w-5" />,
        },
        { key: 'pdf', label: 'PDF (.pdf)', desc: t('docs.export.pdfDesc'), icon: <FileType2 className="h-5 w-5" /> },
    ];

    const href = `/docs/${pageId}/export?format=${format}&include_assets=${includeAssets ? 'true' : 'false'}`;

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
                <div className="space-y-2" role="radiogroup" aria-label={t('docs.export.format')}>
                    {formats.map((f) => (
                        <button
                            key={f.key}
                            type="button"
                            role="radio"
                            aria-checked={format === f.key}
                            data-testid={`export-format-${f.key}`}
                            onClick={() => setFormat(f.key)}
                            className={`flex w-full cursor-pointer items-center gap-3 rounded-lg border p-3 text-left transition-colors ${
                                format === f.key
                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                    : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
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
                    ))}
                </div>
                <div className="flex items-center justify-between rounded-lg border border-[var(--border-subtle)] px-3 py-2">
                    <Label htmlFor="export-include-assets" className="text-sm">
                        {t('docs.export.includeAssets')}
                    </Label>
                    <Switch id="export-include-assets" checked={includeAssets} onCheckedChange={setIncludeAssets} />
                </div>
                <div className="flex flex-wrap justify-between gap-2">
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
