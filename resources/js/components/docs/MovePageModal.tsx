import { router, usePage } from '@inertiajs/react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { useConfirmedMove } from '@/components/docs/useConfirmedMove';
import { Button } from '@/components/ui/button';
import { Combobox } from '@/components/ui/combobox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { docsIndexUrl, docsProjectName, docsRequest, docsSpaceUrl, isUntitled } from '@/lib/docsApi';
import type { SharedPageProps } from '@/types/auth';
import type { DocsIndexPayload, PageDto, PageSpaceDto, PageTreeItem } from '@/types/docs';
import { PageTypeIcon } from './PageTypeIcon';

const WORKSPACE = 'workspace';
const ROOT = 'root';

export function MovePageModal({
    open,
    onOpenChange,
    page,
    currentTree,
    spaces = [],
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    page: PageDto;
    currentTree: PageTreeItem[];
    spaces?: PageSpaceDto[];
}) {
    const { t } = useTranslation();
    const { props } = usePage<SharedPageProps>();
    const navProjects = props.navProjects ?? [];

    const currentDestination = useMemo(() => {
        if (spaces.length > 0 && page.space_id) return `space:${page.space_id}`;
        return page.scope === 'project' && page.project_id ? String(page.project_id) : WORKSPACE;
    }, [page.project_id, page.scope, page.space_id, spaces.length]);

    const [destination, setDestination] = useState(currentDestination);
    const [parentId, setParentId] = useState<string>(page.parent_id ? String(page.parent_id) : ROOT);
    const [tree, setTree] = useState<PageTreeItem[]>(currentTree);
    const [moving, setMoving] = useState(false);
    const { move, dialog } = useConfirmedMove();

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
        let url = docsIndexUrl(destination === WORKSPACE ? 'workspace' : 'project', Number(destination) || null);
        if (destination.startsWith('space:')) {
            const spaceId = Number(destination.slice(6));
            const target = spaces.find((s) => s.id === spaceId);
            if (target) {
                url = docsSpaceUrl({
                    key: target.key,
                    scope: target.project_id ? 'project' : 'workspace',
                    project_id: target.project_id,
                    is_default: target.is_default,
                });
            }
        }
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
        };
        if (destination.startsWith('space:')) {
            const spaceId = Number(destination.slice(6));
            const target = spaces.find((s) => s.id === spaceId);
            body.space_id = spaceId;
            if (target?.project_id) {
                body.scope = 'project';
                body.project_id = target.project_id;
            } else {
                body.scope = 'workspace';
            }
        } else {
            body.scope = destination === WORKSPACE ? 'workspace' : 'project';
            if (destination !== WORKSPACE) body.project_id = Number(destination);
        }

        const res = await move<{ url: string }>('PATCH', `/docs/${page.id}/move`, body);
        setMoving(false);
        if (!res) return;
        if (res.ok && res.data) {
            onOpenChange(false);
            toast.success(t('docs.move.moved'));
            router.visit(res.data.url);
        } else {
            toast.error(res.message ?? t('docs.errors.moveFailed'));
        }
    };

    const destinationOptions =
        spaces.length > 0
            ? spaces.map((s) => ({
                  value: `space:${s.id}`,
                  label: `${s.icon_emoji ?? '📚'} ${docsProjectName(s, t)}${s.project_id ? ` (${s.key})` : ''}`,
                  keywords: s.key,
              }))
            : [
                  { value: WORKSPACE, label: t('docs.general') },
                  ...navProjects.map((p) => ({
                      value: String(p.id),
                      label: `${p.name} (${p.key})`,
                      keywords: p.key,
                  })),
              ];

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            {dialog}
            <DialogContent className="max-w-md" data-testid="move-page-modal">
                <DialogHeader>
                    <DialogTitle>{t('docs.move.title')}</DialogTitle>
                    <DialogDescription>{t('docs.move.description')}</DialogDescription>
                </DialogHeader>
                <div className="space-y-3">
                    <div className="space-y-1">
                        <Label>{t('docs.move.destination')}</Label>
                        <Combobox
                            options={destinationOptions}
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
                                    .filter(
                                        (p) => !excluded.has(p.id) && !p.archived_at && p.content_type !== 'blog_post',
                                    )
                                    .map((p) => ({
                                        value: String(p.id),
                                        label: isUntitled(p.title) ? t('docs.untitled') : p.title,
                                        icon: <PageTypeIcon iconEmoji={p.icon_emoji} contentType={p.content_type} />,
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
