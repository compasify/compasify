import { FilePlus2, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { PageTemplateDto } from '@/types/docs';

export function TemplateCard({
    template,
    onSelect,
    onDelete,
    disabled,
}: {
    template: PageTemplateDto;
    onSelect: () => void;
    onDelete?: () => void;
    disabled?: boolean;
}) {
    const { t } = useTranslation();
    return (
        <div
            className="group relative flex flex-col overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] transition-shadow hover:shadow-[var(--shadow-md)]"
            data-testid={`template-card-${template.slug}`}
        >
            <button
                type="button"
                disabled={disabled}
                onClick={onSelect}
                className="flex flex-1 cursor-pointer flex-col text-left disabled:cursor-wait disabled:opacity-60"
            >
                <div
                    className="flex h-14 items-end px-3 pb-1"
                    style={{ backgroundColor: template.cover_color ?? 'var(--bg-subtle)' }}
                >
                    <span className="translate-y-3 text-2xl drop-shadow-sm">{template.icon_emoji ?? '📄'}</span>
                </div>
                <div className="flex flex-1 flex-col gap-1 px-3 pb-3 pt-4">
                    <div className="flex items-center gap-1.5">
                        <span className="truncate text-sm font-semibold text-[var(--text-primary)]">
                            {template.name}
                        </span>
                        <Badge variant={template.is_system ? 'primary' : 'outline'} className="ml-auto text-[9px]">
                            {template.is_system ? t('docs.templates.system') : t('docs.templates.custom')}
                        </Badge>
                    </div>
                    {template.description && (
                        <p className="line-clamp-2 text-xs text-[var(--text-secondary)]">{template.description}</p>
                    )}
                </div>
            </button>
            {onDelete && template.can_delete && !template.is_system && (
                <button
                    type="button"
                    aria-label={t('docs.templates.delete')}
                    onClick={onDelete}
                    data-testid={`template-delete-${template.id}`}
                    className="absolute right-1.5 top-1.5 flex h-6 w-6 cursor-pointer items-center justify-center rounded-md bg-[var(--bg-elevated)]/90 text-[var(--danger-fg)] opacity-0 shadow-sm group-hover:opacity-100 focus:opacity-100"
                >
                    <Trash2 className="h-3.5 w-3.5" />
                </button>
            )}
        </div>
    );
}

export function TemplateGalleryModal({
    open,
    onOpenChange,
    templates: initialTemplates,
    creating,
    onUseTemplate,
    onBlankPage,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    templates: PageTemplateDto[];
    creating: boolean;
    onUseTemplate: (template: PageTemplateDto) => void;
    onBlankPage: () => void;
}) {
    const { t } = useTranslation();
    const [templates, setTemplates] = useState(initialTemplates);
    const [category, setCategory] = useState<string>('all');
    const [pendingDelete, setPendingDelete] = useState<PageTemplateDto | null>(null);

    useEffect(() => {
        setTemplates(initialTemplates);
    }, [initialTemplates]);

    useEffect(() => {
        if (!open) return;
        void docsRequest<{ templates: PageTemplateDto[] }>('GET', '/docs/templates').then((res) => {
            if (res.ok && res.data) setTemplates(res.data.templates);
        });
    }, [open]);

    const categories = Array.from(new Set(templates.map((tp) => tp.category).filter((c): c is string => !!c)));
    const visible = category === 'all' ? templates : templates.filter((tp) => tp.category === category);

    const confirmDelete = async () => {
        if (!pendingDelete) return;
        const target = pendingDelete;
        setPendingDelete(null);
        const res = await docsRequest('DELETE', `/docs/templates/${target.id}`);
        if (res.ok) {
            setTemplates((prev) => prev.filter((tp) => tp.id !== target.id));
            toast.success(t('docs.templates.deleted'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    return (
        <>
            <Dialog open={open} onOpenChange={onOpenChange}>
                <DialogContent
                    className="max-h-[85dvh] max-w-4xl"
                    data-testid="template-gallery-modal"
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('docs.templates.galleryTitle')}</DialogTitle>
                            <DialogDescription>{t('docs.templates.galleryDesc')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    {categories.length > 0 && (
                        <div className="flex flex-wrap gap-1">
                            {['all', ...categories].map((c) => (
                                <button
                                    key={c}
                                    type="button"
                                    onClick={() => setCategory(c)}
                                    className={`cursor-pointer rounded-full px-2.5 py-1 text-xs font-medium ${
                                        category === c
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    {c === 'all' ? t('docs.tree.filterAll') : c}
                                </button>
                            ))}
                        </div>
                    )}
                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                        <button
                            type="button"
                            disabled={creating}
                            onClick={onBlankPage}
                            data-testid="template-blank-page"
                            className="flex min-h-32 cursor-pointer flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-[var(--border-strong)] text-sm font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:opacity-60"
                        >
                            <FilePlus2 className="h-6 w-6 text-[var(--accent-fg)]" />
                            {t('docs.templates.blankPage')}
                        </button>
                        {visible.map((tp) => (
                            <TemplateCard
                                key={tp.id}
                                template={tp}
                                disabled={creating}
                                onSelect={() => onUseTemplate(tp)}
                                onDelete={() => setPendingDelete(tp)}
                            />
                        ))}
                    </div>
                </DialogContent>
            </Dialog>
            <AlertDialog open={pendingDelete !== null} onOpenChange={(o) => !o && setPendingDelete(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.templates.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('docs.templates.deleteDesc', { name: pendingDelete?.name ?? '' })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void confirmDelete()} data-testid="template-delete-confirm">
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}
