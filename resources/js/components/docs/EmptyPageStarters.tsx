import { FileUp, LayoutTemplate, PenLine, Sparkles } from 'lucide-react';
import { lazy, Suspense, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { PageTemplateDto, TipTapDoc } from '@/types/docs';

const TemplateGalleryModal = lazy(() =>
    import('@/components/docs/TemplateGalleryModal').then((m) => ({ default: m.TemplateGalleryModal })),
);

/** Ways to begin, shown under an empty page while editing. */
export function EmptyPageStarters({
    pageId,
    onWrite,
    onFill,
    onImport,
    onAskAi,
}: {
    pageId: number;
    onWrite: () => void;
    onFill: (content: TipTapDoc, template: PageTemplateDto, customTitle?: string) => void;
    onImport?: () => void;
    onAskAi?: () => void;
}) {
    const { t } = useTranslation();
    const [galleryOpen, setGalleryOpen] = useState(false);
    const [filling, setFilling] = useState(false);

    const fill = async (template: PageTemplateDto, inputs?: Record<string, string>, customTitle?: string) => {
        setFilling(true);
        const res = await docsRequest<{ content_json: TipTapDoc }>('POST', `/docs/${pageId}/template-content`, {
            template_id: template.id,
            template_inputs: inputs,
        });
        setFilling(false);
        if (!res.ok || !res.data) {
            toast.error(res.message ?? t('docs.errors.generic'));
            return;
        }
        setGalleryOpen(false);
        onFill(res.data.content_json, template, customTitle);
    };

    const starters = [
        { id: 'write', icon: PenLine, label: t('docs.starters.write'), onClick: onWrite },
        {
            id: 'template',
            icon: LayoutTemplate,
            label: t('docs.starters.template'),
            onClick: () => setGalleryOpen(true),
        },
        ...(onImport ? [{ id: 'import', icon: FileUp, label: t('docs.starters.import'), onClick: onImport }] : []),
        ...(onAskAi ? [{ id: 'ai', icon: Sparkles, label: t('docs.starters.ai'), onClick: onAskAi }] : []),
    ];

    return (
        <div className="mt-6 flex flex-wrap gap-2 print:hidden" data-testid="empty-page-starters">
            {starters.map((starter) => (
                <Button
                    key={starter.id}
                    type="button"
                    variant="outline"
                    size="sm"
                    className="gap-1.5 max-sm:h-11"
                    data-testid={`starter-${starter.id}`}
                    onClick={starter.onClick}
                >
                    <starter.icon className="h-3.5 w-3.5" />
                    {starter.label}
                </Button>
            ))}
            {galleryOpen && (
                <Suspense fallback={null}>
                    <TemplateGalleryModal
                        open={galleryOpen}
                        onOpenChange={setGalleryOpen}
                        templates={[]}
                        creating={filling}
                        onUseTemplate={(template, inputs, title) => void fill(template, inputs, title)}
                        onBlankPage={() => {
                            setGalleryOpen(false);
                            onWrite();
                        }}
                    />
                </Suspense>
            )}
        </div>
    );
}
