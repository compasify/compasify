import { ArrowLeftRight, ExternalLink, Loader2, X } from 'lucide-react';
import { lazy, Suspense, useEffect, useState } from 'react';
import { Link } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { docsRequest, isUntitled } from '@/lib/docsApi';
import type { PageTreeItem, TipTapDoc } from '@/types/docs';
import { DocPageIcon } from '@/components/icons/DocsIcons';

const DocumentEditor = lazy(() =>
    import('@/components/editor/DocumentEditor').then((m) => ({ default: m.DocumentEditor })),
);

interface SidePage {
    id: number;
    title: string;
    url: string;
    content_json: TipTapDoc | null;
}

/** A second page shown read-only beside the one being worked on. */
export function SidePagePane({
    pageId,
    pages,
    currentPageId,
    spaceId,
    onSelect,
    onClose,
}: {
    /** Null shows the page picker. */
    pageId: number | null;
    pages: PageTreeItem[];
    currentPageId: number;
    spaceId?: number;
    onSelect: (pageId: number | null) => void;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [query, setQuery] = useState('');
    const [page, setPage] = useState<SidePage | null>(null);
    const [failed, setFailed] = useState(false);

    useEffect(() => {
        setPage(null);
        setFailed(false);
        if (pageId === null) return;
        let stale = false;
        void docsRequest<SidePage>('GET', `/docs/${pageId}`).then((res) => {
            if (stale) return;
            if (res.ok && res.data) setPage(res.data);
            else setFailed(true);
        });
        return () => {
            stale = true;
        };
    }, [pageId]);

    const name = (title: string) => (isUntitled(title) ? t('docs.untitled') : title);
    const needle = query.trim().toLocaleLowerCase();
    const choices = pages.filter(
        (item) => item.id !== currentPageId && name(item.title).toLocaleLowerCase().includes(needle),
    );

    return (
        <aside
            className="fixed inset-0 z-40 flex flex-col border-l border-[var(--border-default)] bg-[var(--bg-surface)] lg:static lg:z-auto lg:w-[44%] lg:shrink-0 print:hidden"
            data-testid="side-page-pane"
            aria-label={t('docs.sidePane.title')}
        >
            <div className="flex items-center gap-1 border-b border-[var(--border-subtle)] px-3 py-1.5">
                <p className="min-w-0 flex-1 truncate text-sm font-semibold">
                    {page ? name(page.title) : t('docs.sidePane.title')}
                </p>
                {pageId !== null && (
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="size-7"
                        title={t('docs.sidePane.change')}
                        aria-label={t('docs.sidePane.change')}
                        onClick={() => onSelect(null)}
                    >
                        <ArrowLeftRight className="size-3.5" />
                    </Button>
                )}
                {page && (
                    <Button asChild variant="ghost" size="icon" className="size-7">
                        <Link href={page.url} title={t('docs.sidePane.open')} aria-label={t('docs.sidePane.open')}>
                            <ExternalLink className="size-3.5" />
                        </Link>
                    </Button>
                )}
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="size-7"
                    title={t('common.close')}
                    aria-label={t('common.close')}
                    onClick={onClose}
                    data-testid="side-page-close"
                >
                    <X className="size-4" />
                </Button>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3">
                {pageId === null ? (
                    <div className="space-y-2">
                        <Input
                            autoFocus
                            value={query}
                            onChange={(e) => setQuery(e.target.value)}
                            placeholder={t('docs.sidePane.search')}
                            data-testid="side-page-search"
                        />
                        {choices.length === 0 && (
                            <p className="text-sm text-[var(--text-muted)]">{t('docs.sidePane.none')}</p>
                        )}
                        <ul>
                            {choices.map((item) => (
                                <li key={item.id}>
                                    <button
                                        type="button"
                                        className="flex w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm hover:bg-[var(--bg-hover)]"
                                        onClick={() => onSelect(item.id)}
                                    >
                                        <span aria-hidden="true">
                                            {item.icon_emoji ?? <DocPageIcon className="size-4" />}
                                        </span>
                                        <span className="truncate">{name(item.title)}</span>
                                    </button>
                                </li>
                            ))}
                        </ul>
                    </div>
                ) : failed ? (
                    <p className="text-sm text-[var(--danger-fg)]">{t('docs.sidePane.failed')}</p>
                ) : !page ? (
                    <Loader2 className="size-5 animate-spin text-[var(--text-muted)]" />
                ) : (
                    <Suspense fallback={<Loader2 className="size-5 animate-spin text-[var(--text-muted)]" />}>
                        <DocumentEditor
                            key={page.id}
                            pageId={page.id}
                            initialContent={page.content_json}
                            editable={false}
                            pages={pages}
                            canComment={false}
                            canCreateIssue={false}
                            spaceId={spaceId}
                            pageTitle={page.title}
                            collabPlugins={null}
                            onChange={() => {}}
                        />
                    </Suspense>
                )}
            </div>
        </aside>
    );
}
