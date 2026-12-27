import { RefreshCw } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import { libraryIdOf, publishedRevision } from '@/lib/interface-design/libraries';
import { loadEveryPage } from '@/lib/interface-design/pages';
import type { DesignSummary } from '@/types/design';
import { observed, useSession } from './engine';

/** Publishes this design for others to use, and chooses which published designs this one uses. */
export const LibrariesDialog = observed(function LibrariesDialog({
    open,
    pageId,
    title,
    editable,
    onClose,
}: {
    open: boolean;
    pageId: number;
    title: string;
    editable: boolean;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const { editor, state, libraries } = useSession();
    const [designs, setDesigns] = useState<DesignSummary[] | null>(null);
    const [working, setWorking] = useState<string | null>(null);
    void state.sceneVersion;

    useEffect(() => {
        if (!open) return;
        let active = true;
        void apiRequest<{ designs: DesignSummary[] }>('/designs').then(({ data }) => {
            if (active) setDesigns(data?.designs ?? []);
        });
        void libraries.load(true);
        // Components on pages nobody opened count too.
        void loadEveryPage(editor);
        return () => {
            active = false;
        };
    }, [open, editor, libraries]);

    const run = async (id: string, work: () => Promise<void>) => {
        setWorking(id);
        try {
            await work();
        } catch (reason) {
            console.error(reason);
            toast.error(t('interface.libraries.failed'));
        } finally {
            setWorking(null);
        }
    };
    const publish = () =>
        run('own', async () => {
            const isNew = await libraries.publish(pageId, title);
            toast.success(t(isNew ? 'interface.libraries.published' : 'interface.libraries.unchanged'));
        });

    if (!open) return null;
    const counts = libraries.publishable();
    const isPublished = publishedRevision(editor, pageId) !== null;
    const offered = designs?.filter(({ id, library_revision }) => id !== pageId && library_revision !== null);
    return (
        <Dialog open onOpenChange={(next) => !next && onClose()}>
            <DialogContent className="max-w-lg">
                <DialogHeader>
                    <DialogTitle>{t('interface.libraries.title')}</DialogTitle>
                    <DialogDescription>{t('interface.libraries.hint')}</DialogDescription>
                </DialogHeader>
                <section className="flex items-center gap-3 rounded-lg border border-[var(--border-default)] p-3">
                    <div className="min-w-0 flex-1">
                        <h3 className="text-sm font-medium">
                            {t(isPublished ? 'interface.libraries.isPublished' : 'interface.libraries.own')}
                        </h3>
                        <p className="text-xs text-[var(--text-muted)]">{t('interface.libraries.counts', counts)}</p>
                    </div>
                    <Button
                        type="button"
                        size="sm"
                        disabled={
                            !editable ||
                            working !== null ||
                            counts.components + counts.styles + counts.collections === 0
                        }
                        onClick={() => void publish()}
                    >
                        {t(isPublished ? 'interface.libraries.publishAgain' : 'interface.libraries.publish')}
                    </Button>
                </section>
                <section className="mt-4">
                    <h3 className="mb-1 text-sm font-medium">{t('interface.libraries.others')}</h3>
                    {offered?.length === 0 && (
                        <p className="py-3 text-sm text-[var(--text-muted)]">{t('interface.libraries.none')}</p>
                    )}
                    {!offered && (
                        <p role="status" className="py-3 text-sm text-[var(--text-muted)]">
                            {t('common.loading')}
                        </p>
                    )}
                    <ul className="max-h-80 overflow-y-auto scrollbar-thin">
                        {offered?.map((design) => {
                            const id = libraryIdOf(design.id);
                            const isUsed = libraries.isEnabled(id);
                            return (
                                <li key={design.id} className="flex min-h-12 items-center gap-3 py-1.5">
                                    <span className="min-w-0 flex-1">
                                        <span className="block truncate text-sm">{design.title}</span>
                                        <span className="block truncate text-xs text-[var(--text-muted)]">
                                            {design.project?.name ?? design.owner?.name}
                                        </span>
                                    </span>
                                    {libraries.isOutdated(id) && editable && (
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            disabled={working !== null}
                                            onClick={() =>
                                                void run(id, async () => {
                                                    await libraries.update(id);
                                                    toast.success(t('interface.libraries.updated'));
                                                })
                                            }
                                        >
                                            <RefreshCw className="h-3.5 w-3.5" />
                                            {t('interface.libraries.update')}
                                        </Button>
                                    )}
                                    <Switch
                                        aria-label={t('interface.libraries.use', { name: design.title })}
                                        checked={isUsed}
                                        disabled={!editable || working !== null}
                                        onCheckedChange={(on) =>
                                            void run(id, async () => {
                                                if (!on) libraries.disable(id);
                                                else if (!(await libraries.enable(id)))
                                                    toast.error(t('interface.libraries.unreadable'));
                                            })
                                        }
                                    />
                                </li>
                            );
                        })}
                    </ul>
                </section>
            </DialogContent>
        </Dialog>
    );
});
