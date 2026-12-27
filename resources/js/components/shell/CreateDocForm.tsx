import { router, usePage } from '@inertiajs/react';
import { Brush, Database, FileSpreadsheet, Folder, Newspaper, PenTool, Presentation } from 'lucide-react';
import { type FormEvent, useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { docsRequest, extractTemplateInputVariables } from '@/lib/docsApi';
import type { SharedPageProps } from '@/types/auth';
import type { CreatedPageResponse, PageContentType, PageSpaceDto, PageTemplateDto } from '@/types/docs';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

const NO_TEMPLATE = 'none';

const PAGE_KINDS = [
    { value: 'page', icon: DocsLineIcon, label: 'globalCreate.doc.page' },
    { value: 'blog_post', icon: Newspaper, label: 'globalCreate.doc.blog' },
    { value: 'database', icon: Database, label: 'globalCreate.doc.database' },
    { value: 'spreadsheet', icon: FileSpreadsheet, label: 'globalCreate.doc.spreadsheet' },
    { value: 'folder', icon: Folder, label: 'globalCreate.doc.folder' },
    { value: 'design', icon: Brush, label: 'globalCreate.doc.design' },
    { value: 'presentation', icon: Presentation, label: 'globalCreate.doc.presentation' },
    { value: 'whiteboard', icon: PenTool, label: 'globalCreate.doc.whiteboard' },
] as const;

/** The space whose documents are on screen, else the current project's, else the workspace default. */
function preferredSpaceId(spaces: PageSpaceDto[], viewingKey: string | undefined, projectId: number | undefined) {
    const match =
        spaces.find((space) => space.key === viewingKey) ??
        spaces.find((space) => projectId && space.project_id === projectId) ??
        spaces.find((space) => space.is_default) ??
        spaces[0];
    return match ? String(match.id) : '';
}

export function CreateDocForm({ projectId, onCreated }: { projectId?: number; onCreated: () => void }) {
    const { t } = useTranslation();
    const viewing = usePage<SharedPageProps & { docs?: { space?: { key?: string } } }>().props.docs?.space?.key;
    const [spaces, setSpaces] = useState<PageSpaceDto[] | null>(null);
    const [templates, setTemplates] = useState<PageTemplateDto[]>([]);
    const [spaceId, setSpaceId] = useState('');
    const [kind, setKind] = useState<PageContentType>('page');
    const [templateId, setTemplateId] = useState(NO_TEMPLATE);
    const [title, setTitle] = useState('');
    const [error, setError] = useState<string | null>(null);
    const [creating, setCreating] = useState(false);

    useEffect(() => {
        void docsRequest<{ spaces: PageSpaceDto[] }>('GET', '/docs/spaces').then((res) => {
            const found = res.ok && res.data ? res.data.spaces : [];
            setSpaces(found);
            setSpaceId(preferredSpaceId(found, viewing, projectId));
            if (!res.ok) setError(res.message ?? t('docs.errors.generic'));
        });
        void docsRequest<{ templates: PageTemplateDto[] }>('GET', '/docs/templates').then((res) => {
            // Templates that ask questions are filled in from the empty page instead.
            if (res.ok && res.data) {
                setTemplates(res.data.templates.filter((tp) => extractTemplateInputVariables(tp).length === 0));
            }
        });
    }, [projectId, t, viewing]);

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        const space = spaces?.find((candidate) => String(candidate.id) === spaceId);
        if (!space) return;
        setCreating(true);
        setError(null);
        const res = await docsRequest<CreatedPageResponse>('POST', '/docs', {
            space_id: space.id,
            space_key: space.key,
            content_type: kind,
            title: title.trim() || undefined,
            template_id: kind === 'page' && templateId !== NO_TEMPLATE ? Number(templateId) : undefined,
        });
        setCreating(false);
        if (!res.ok || !res.data) {
            setError(res.message ?? t('docs.errors.createFailed'));
            return;
        }
        onCreated();
        const isRich = kind === 'page' || kind === 'blog_post';
        router.visit(isRich ? `${res.data.url}${res.data.url.includes('?') ? '&' : '?'}edit=1` : res.data.url);
    };

    return (
        <form onSubmit={submit} className="space-y-4" data-testid="global-create-doc-form">
            <div
                className="grid grid-cols-2 gap-2 sm:grid-cols-4"
                role="radiogroup"
                aria-label={t('globalCreate.doc.kind')}
            >
                {PAGE_KINDS.map((option) => (
                    <button
                        key={option.value}
                        type="button"
                        role="radio"
                        aria-checked={kind === option.value}
                        data-testid={`global-create-doc-kind-${option.value}`}
                        onClick={() => setKind(option.value)}
                        className={`flex cursor-pointer flex-col items-center gap-1.5 rounded-lg border p-3 text-xs font-medium ${
                            kind === option.value
                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        <option.icon className="h-5 w-5" />
                        {t(option.label)}
                    </button>
                ))}
            </div>
            <div className="space-y-1.5">
                <Label htmlFor="create-doc-title">{t('globalCreate.doc.title')}</Label>
                <Input
                    id="create-doc-title"
                    autoFocus
                    maxLength={500}
                    value={title}
                    placeholder={t('docs.untitled')}
                    onChange={(e) => setTitle(e.target.value)}
                />
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
                <div className="space-y-1.5">
                    <Label htmlFor="create-doc-space">{t('globalCreate.doc.space')}</Label>
                    <Select value={spaceId} onValueChange={setSpaceId}>
                        <SelectTrigger id="create-doc-space">
                            <SelectValue placeholder={t('common.loading')} />
                        </SelectTrigger>
                        <SelectContent>
                            {(spaces ?? []).map((space) => (
                                <SelectItem key={space.id} value={String(space.id)}>
                                    {space.icon_emoji ? `${space.icon_emoji} ` : ''}
                                    {space.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>
                {kind === 'page' && (
                    <div className="space-y-1.5">
                        <Label htmlFor="create-doc-template">{t('globalCreate.doc.template')}</Label>
                        <Select value={templateId} onValueChange={setTemplateId}>
                            <SelectTrigger id="create-doc-template">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value={NO_TEMPLATE}>{t('docs.templates.blankPage')}</SelectItem>
                                {templates.map((template) => (
                                    <SelectItem key={template.id} value={String(template.id)}>
                                        {template.icon_emoji ? `${template.icon_emoji} ` : ''}
                                        {template.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                )}
            </div>
            {error && (
                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                    {error}
                </p>
            )}
            <div className="flex justify-end">
                <Button type="submit" disabled={creating || !spaceId} data-testid="global-create-doc-submit">
                    {t('globalCreate.doc.submit')}
                </Button>
            </div>
        </form>
    );
}
