import { Plus, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { CreateDesignForm } from '@/components/design/CreateDesignForm';
import { DesignThumbnail } from '@/components/design/DesignThumbnail';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { docsRequest, isUntitled } from '@/lib/docsApi';
import type { DesignSummary } from '@/types/design';

type Listed = { designs: DesignSummary[] };

/** The designs shown on an issue. They stay where they are kept when taken off it. */
export function IssueDesigns({
    issue,
    designs,
    canLink,
    addRequest,
    onChanged,
    onOpen,
}: {
    issue: { id: number; key: string; project_id: number };
    designs: DesignSummary[];
    canLink: boolean;
    /** Opens the add window each time it grows. */
    addRequest: number;
    onChanged: (designs: DesignSummary[]) => void;
    onOpen?: () => void;
}) {
    const { t } = useTranslation();
    const [adding, setAdding] = useState(addRequest > 0);

    useEffect(() => {
        if (addRequest > 0) setAdding(true);
    }, [addRequest]);

    const change = async (method: 'POST' | 'DELETE', id: number) => {
        const url = `/issues/${issue.id}/designs${method === 'DELETE' ? `/${id}` : ''}`;
        const res = await docsRequest<Listed>(method, url, method === 'POST' ? { design_id: id } : undefined);
        if (res.ok && res.data) onChanged(res.data.designs);
        else toast.error(res.message ?? t('docs.errors.generic'));
        return res.ok;
    };

    return (
        <section className="space-y-2">
            <div className="flex items-center justify-between gap-2">
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                    {t('design.library.title')} ({designs.length})
                </h3>
                {canLink && (
                    <Button
                        type="button"
                        size="icon"
                        variant="ghost"
                        className="size-7"
                        title={t('design.library.add')}
                        aria-label={t('design.library.add')}
                        onClick={() => setAdding(true)}
                    >
                        <Plus className="h-4 w-4" />
                    </Button>
                )}
            </div>
            <div className="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-3">
                {designs.map((design) => (
                    <DesignThumbnail
                        key={design.id}
                        design={design}
                        onOpen={onOpen}
                        actions={
                            canLink && (
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="outline"
                                    title={t('design.library.takeOff')}
                                    aria-label={t('design.library.takeOff')}
                                    className="size-7 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 pointer-coarse:opacity-100"
                                    onClick={() => void change('DELETE', design.id)}
                                >
                                    <X className="h-4 w-4" />
                                </Button>
                            )
                        }
                    />
                ))}
            </div>
            <Dialog open={adding} onOpenChange={setAdding}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('design.library.add')}</DialogTitle>
                            <DialogDescription>{t('design.library.addHint', { key: issue.key })}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <Tabs defaultValue="new">
                        <TabsList className="w-full">
                            <TabsTrigger value="new" className="flex-1">
                                {t('design.library.create')}
                            </TabsTrigger>
                            <TabsTrigger value="existing" className="flex-1">
                                {t('design.library.existing')}
                            </TabsTrigger>
                        </TabsList>
                        <TabsContent value="new" className="pt-2">
                            <CreateDesignForm
                                projectId={issue.project_id}
                                issueKey={issue.key}
                                onCreated={() => setAdding(false)}
                            />
                        </TabsContent>
                        <TabsContent value="existing" className="pt-2">
                            <PickDesign
                                except={designs}
                                onPick={(id) => void change('POST', id).then((ok) => ok && setAdding(false))}
                            />
                        </TabsContent>
                    </Tabs>
                </DialogContent>
            </Dialog>
        </section>
    );
}

function PickDesign({ except, onPick }: { except: DesignSummary[]; onPick: (id: number) => void }) {
    const { t } = useTranslation();
    const [query, setQuery] = useState('');
    const [found, setFound] = useState<DesignSummary[] | null>(null);

    useEffect(() => {
        void docsRequest<Listed>('GET', '/designs').then((res) => {
            setFound(res.ok && res.data ? res.data.designs : []);
            if (!res.ok) toast.error(res.message ?? t('docs.errors.generic'));
        });
    }, [t]);

    const wanted = query.trim().toLocaleLowerCase();
    const open = (found ?? []).filter(
        (design) =>
            !except.some((shown) => shown.id === design.id) && design.title.toLocaleLowerCase().includes(wanted),
    );
    return (
        <div className="space-y-3">
            <Input
                type="search"
                value={query}
                placeholder={t('design.library.search')}
                aria-label={t('design.library.search')}
                onChange={(event) => setQuery(event.target.value)}
            />
            {open.length > 0 ? (
                <ul className="max-h-80 space-y-1 overflow-y-auto scrollbar-thin">
                    {open.map((design) => (
                        <li key={design.id}>
                            <button
                                type="button"
                                className="flex w-full min-w-0 cursor-pointer items-center gap-3 rounded-md p-1.5 text-left hover:bg-[var(--bg-hover)]"
                                onClick={() => onPick(design.id)}
                            >
                                <span className="flex size-12 shrink-0 items-center justify-center rounded bg-[var(--bg-subtle)] p-1">
                                    <img
                                        src={design.thumbnail_url}
                                        alt=""
                                        loading="lazy"
                                        className="max-h-full max-w-full bg-white object-contain"
                                    />
                                </span>
                                <span className="min-w-0">
                                    <span className="block truncate text-sm font-medium">
                                        {isUntitled(design.title) ? t('docs.untitled') : design.title}
                                    </span>
                                    <span className="block truncate text-xs text-[var(--text-secondary)]">
                                        {design.project?.name ?? t('docs.general')}
                                    </span>
                                </span>
                            </button>
                        </li>
                    ))}
                </ul>
            ) : (
                <p className="py-6 text-center text-sm text-[var(--text-secondary)]">
                    {t(found ? 'design.library.noMatch' : 'common.loading')}
                </p>
            )}
        </div>
    );
}
