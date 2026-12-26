import { Copy, ExternalLink, Share2 } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import type { ProjectFormDto } from '@/types/views';

export type FormFlag = 'is_active' | 'internal_enabled' | 'public_enabled';

export function formLinks(form: ProjectFormDto) {
    return {
        internal: `/projects/${form.project_id}/forms/${form.id}/submit`,
        public: `/intake/${form.public_token}`,
    };
}

/** Sending links and the switches that open or close them. Changes apply at once. */
export function FormShare({
    form,
    archived,
    canCreateIssues,
    onToggle,
}: {
    form: ProjectFormDto;
    archived: boolean;
    canCreateIssues: boolean;
    onToggle: (flag: FormFlag, value: boolean) => void;
}) {
    const { t } = useTranslation();
    const links = formLinks(form);

    const copy = async (path: string) => {
        const url = `${window.location.origin}${path}`;
        try {
            await navigator.clipboard.writeText(url);
            toast.success(t('docs.share.linkCopied'));
        } catch {
            toast.info(url);
        }
    };

    const rows = [
        {
            key: 'internal' as const,
            flag: 'internal_enabled' as const,
            title: t('views.forms.internalLink'),
            description: t('views.forms.internalLinkDesc'),
            canOpen: canCreateIssues,
        },
        {
            key: 'public' as const,
            flag: 'public_enabled' as const,
            title: t('views.forms.publicLink'),
            description: t('views.forms.publicLinkDesc'),
            canOpen: true,
        },
    ];

    return (
        <Popover>
            <PopoverTrigger asChild>
                <Button
                    variant="outline"
                    size="sm"
                    aria-label={`${t('views.forms.share')}: ${form.title}`}
                    data-testid={`share-form-${form.id}`}
                >
                    <Share2 className="size-3.5" />
                    <span className="max-sm:hidden">{t('views.forms.share')}</span>
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-96 max-w-[calc(100vw-2rem)] p-0">
                <label className="flex cursor-pointer items-center gap-3 px-4 py-3">
                    <span className="min-w-0 flex-1">
                        <span className="block text-[13px] font-medium">{t('views.forms.accepting')}</span>
                        <span className="block text-xs text-[var(--text-muted)]">{t('views.forms.acceptingDesc')}</span>
                    </span>
                    <Switch
                        checked={form.is_active}
                        onCheckedChange={(value) => onToggle('is_active', value)}
                        data-testid={`form-toggle-active-${form.id}`}
                    />
                </label>
                {rows.map((row) => {
                    const enabled = form[row.flag];
                    const live = enabled && form.is_active && !archived;
                    return (
                        <div key={row.key} className="space-y-2 border-t border-[var(--border-subtle)] px-4 py-3">
                            <label className="flex cursor-pointer items-center gap-3">
                                <span className="min-w-0 flex-1">
                                    <span className="block text-[13px] font-medium">{row.title}</span>
                                    <span className="block text-xs text-[var(--text-muted)]">{row.description}</span>
                                </span>
                                <Switch
                                    checked={enabled}
                                    onCheckedChange={(value) => onToggle(row.flag, value)}
                                    data-testid={`form-toggle-${row.key}-${form.id}`}
                                />
                            </label>
                            {live && (
                                <div className="flex gap-2">
                                    <Button size="sm" variant="outline" onClick={() => void copy(links[row.key])}>
                                        <Copy className="size-3.5" />
                                        {t('views.forms.copyLink')}
                                    </Button>
                                    {row.canOpen && (
                                        <Button size="sm" variant="ghost" asChild>
                                            <a href={links[row.key]} target="_blank" rel="noreferrer">
                                                <ExternalLink className="size-3.5" />
                                                {t('views.forms.openForm')}
                                            </a>
                                        </Button>
                                    )}
                                </div>
                            )}
                        </div>
                    );
                })}
            </PopoverContent>
        </Popover>
    );
}
