import { FilePlus2, Sparkles, Trash2 } from 'lucide-react';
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
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { type TranslationKey, useTranslation } from '@/i18n';
import { docsRequest, extractTemplateInputVariables } from '@/lib/docsApi';
import type { PageTemplateDto, TemplateVariableDescriptor } from '@/types/docs';
import { DocPageIcon } from '@/components/icons/DocsIcons';

export function TemplateVariablesDialog({
    template,
    creating,
    onClose,
    onConfirm,
}: {
    template: PageTemplateDto | null;
    creating: boolean;
    onClose: () => void;
    onConfirm: (template: PageTemplateDto, inputs: Record<string, string>, customTitle?: string) => void;
}) {
    const { t } = useTranslation();
    const variables: TemplateVariableDescriptor[] = template ? extractTemplateInputVariables(template) : [];
    const [values, setValues] = useState<Record<string, string>>({});
    const [customTitle, setCustomTitle] = useState('');

    useEffect(() => {
        if (!template) return;
        const init: Record<string, string> = {};
        for (const v of extractTemplateInputVariables(template)) {
            init[v.name] = v.default_value ?? '';
        }
        setValues(init);
        setCustomTitle('');
    }, [template]);

    const handleSubmit = (e: React.FormEvent) => {
        e.preventDefault();
        if (!template || creating) return;
        onConfirm(template, values, customTitle.trim() || undefined);
    };

    return (
        <Dialog open={template !== null} onOpenChange={(o) => !o && onClose()}>
            <DialogContent className="max-w-md" data-testid="template-variables-dialog">
                <DialogHeader>
                    <DialogTitle className="flex items-center gap-2">
                        <Sparkles className="h-4 w-4 text-[var(--accent-fg)]" />
                        <span>{t('docs.templateVars.fillTitle')}</span>
                    </DialogTitle>
                    <DialogDescription>
                        {t('docs.templateVars.fillDesc', { name: template?.name ?? '' })}
                    </DialogDescription>
                </DialogHeader>
                <form onSubmit={handleSubmit} className="space-y-3">
                    <div className="space-y-1">
                        <Label htmlFor="template-var-page-title">{t('docs.templateVars.pageTitleLabel')}</Label>
                        <Input
                            id="template-var-page-title"
                            value={customTitle}
                            maxLength={500}
                            placeholder={t('docs.templateVars.pageTitlePlaceholder')}
                            onChange={(e) => setCustomTitle(e.target.value)}
                            data-testid="template-var-title-input"
                        />
                    </div>
                    {variables.map((v) => (
                        <div key={v.name} className="space-y-1">
                            <Label htmlFor={`template-var-${v.name}`}>{v.name}</Label>
                            <Input
                                id={`template-var-${v.name}`}
                                value={values[v.name] ?? ''}
                                required={v.required !== false}
                                placeholder={t('docs.templateVars.variablePlaceholder', { name: v.name })}
                                onChange={(e) => setValues((prev) => ({ ...prev, [v.name]: e.target.value }))}
                                data-testid={`template-var-input-${v.name}`}
                            />
                        </div>
                    ))}
                    <div className="flex justify-end gap-2 pt-1">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={creating} data-testid="template-var-submit">
                            {t('docs.templateVars.createWithVariables')}
                        </Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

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
    const inputVars = extractTemplateInputVariables(template);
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
                    <span className="translate-y-3 text-2xl drop-shadow-sm">
                        {template.icon_emoji ?? <DocPageIcon className="size-8" />}
                    </span>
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
                    {inputVars.length > 0 && (
                        <span className="mt-1 inline-flex items-center gap-1 text-[10px] font-medium text-[var(--accent-fg)]">
                            <Sparkles className="h-3 w-3" />
                            {t('docs.templateVars.hasVariablesBadge')}
                        </span>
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
    onUseTemplate: (template: PageTemplateDto, templateInputs?: Record<string, string>, customTitle?: string) => void;
    onBlankPage: () => void;
}) {
    const { t } = useTranslation();
    const [templates, setTemplates] = useState(initialTemplates);
    const [category, setCategory] = useState<string>('all');
    const [pendingDelete, setPendingDelete] = useState<PageTemplateDto | null>(null);
    const [pendingVarsTemplate, setPendingVarsTemplate] = useState<PageTemplateDto | null>(null);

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
    // Built-in groups are translated; groups that people name themselves are shown as typed.
    const categoryLabel = (name: string) => {
        const key = `docs.templates.group.${name}` as TranslationKey;
        const label = t(key);
        return label === key ? name : label;
    };
    const visible = category === 'all' ? templates : templates.filter((tp) => tp.category === category);

    const handleSelectTemplate = (tp: PageTemplateDto) => {
        const inputVars = extractTemplateInputVariables(tp);
        if (inputVars.length > 0) {
            setPendingVarsTemplate(tp);
            return;
        }
        onUseTemplate(tp);
    };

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
                                    {c === 'all' ? t('docs.tree.filterAll') : categoryLabel(c)}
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
                                onSelect={() => handleSelectTemplate(tp)}
                                onDelete={() => setPendingDelete(tp)}
                            />
                        ))}
                    </div>
                </DialogContent>
            </Dialog>

            <TemplateVariablesDialog
                template={pendingVarsTemplate}
                creating={creating}
                onClose={() => setPendingVarsTemplate(null)}
                onConfirm={(tp, inputs, title) => {
                    setPendingVarsTemplate(null);
                    onUseTemplate(tp, inputs, title);
                }}
            />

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
