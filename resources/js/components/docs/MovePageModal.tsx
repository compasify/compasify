import { router, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Combobox } from '@/components/ui/combobox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { docsIndexUrl, docsRequest } from '@/lib/docsApi';
import type { SharedPageProps } from '@/types/auth';
import type { DocsIndexPayload, PageDto, PageTreeItem } from '@/types/docs';

const WORKSPACE = 'workspace';
const ROOT = 'root';

export function MovePageModal({
    open,
    onOpenChange,
    page,
    currentTree,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    page: PageDto;
    currentTree: PageTreeItem[];
}) {
    const { t } = useTranslation();
    const { props } = usePage<SharedPageProps>();
    const navProjects = props.navProjects ?? [];
    const currentDestination = page.scope === 'project' && page.project_id ? String(page.project_id) : WORKSPACE;
    const [destination, setDestination] = useState(currentDestination);
    const [parentId, setParentId] = useState<string>(page.parent_id ? String(page.parent_id) : ROOT);
    const [tree, setTree] = useState<PageTreeItem[]>(currentTree);
    const [moving, setMoving] = useState(false);

    useEffect(() => {
        if (!open) return;
        setDestination(currentDestination);
        setParentId(page.parent_id ? String(page.parent_id) : ROOT);
        setTree(currentTree);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [open]);

    useEffect(() => {
        if (!open) return;
        if (destination === currentDestination) {
            setTree(currentTree);
            return;
        }
        setTree([]);
        const url = docsIndexUrl(destination === WORKSPACE ? 'workspace' : 'project', Number(destination) || null);
        void docsRequest<DocsIndexPayload>('GET', url).then((res) => {
            if (res.ok && res.data) setTree(res.data.tree);
        });
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [destination, open]);

    const excluded = new Set<number>([page.id]);
    let grew = true;
    while (grew) {
        grew = false;
        for (const item of tree) {
            if (item.parent_id && excluded.has(item.parent_id) && !excluded.has(item.id)) {
                excluded.add(item.id);
                grew = true;
            }
        }
    }

    const submit = async () => {
        setMoving(true);
        const body: Record<string, unknown> = {
            parent_id: parentId === ROOT ? null : Number(parentId),
            scope: destination === WORKSPACE ? 'workspace' : 'project',
        };
        if (destination !== WORKSPACE) body.project_id = Number(destination);
        const res = await docsRequest<{ url: string }>('PATCH', `/docs/${page.id}/move`, body);
        setMoving(false);
        if (res.ok && res.data) {
            onOpenChange(false);
            toast.success(t('docs.move.moved'));
            router.visit(res.data.url);
        } else {
            toast.error(res.message ?? t('docs.errors.moveFailed'));
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-md" data-testid="move-page-modal">
                <DialogHeader>
                    <DialogTitle>{t('docs.move.title')}</DialogTitle>
                    <DialogDescription>{t('docs.move.description')}</DialogDescription>
                </DialogHeader>
                <div className="space-y-3">
                    <div className="space-y-1">
                        <Label>{t('docs.move.destination')}</Label>
                        <Combobox
                            options={[
                                { value: WORKSPACE, label: t('docs.workspaceDocs') },
                                ...navProjects.map((p) => ({
                                    value: String(p.id),
                                    label: `${p.name} (${p.key})`,
                                    keywords: p.key,
                                })),
                            ]}
                            value={destination}
                            onValueChange={(v) => {
                                setDestination(v);
                                setParentId(ROOT);
                            }}
                            searchPlaceholder={t('common.search')}
                            emptyText={t('common.noResults')}
                            data-testid="move-destination"
                        />
                    </div>
                    <div className="space-y-1">
                        <Label>{t('docs.move.parent')}</Label>
                        <Combobox
                            options={[
                                { value: ROOT, label: t('docs.move.topLevel') },
                                ...tree
                                    .filter((p) => !excluded.has(p.id) && !p.archived_at)
                                    .map((p) => ({
                                        value: String(p.id),
                                        label: `${p.icon_emoji ?? '📄'} ${p.title || t('docs.untitled')}`,
                                    })),
                            ]}
                            value={parentId}
                            onValueChange={setParentId}
                            searchPlaceholder={t('common.search')}
                            emptyText={t('common.noResults')}
                            data-testid="move-parent"
                        />
                    </div>
                    <p className="text-xs text-[var(--text-muted)]">{t('docs.move.subtreeHint')}</p>
                    <div className="flex justify-end gap-2">
                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="button" disabled={moving} onClick={() => void submit()} data-testid="move-submit">
                            {t('docs.move.submit')}
                        </Button>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}
