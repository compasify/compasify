import { Head, Link, router } from '@inertiajs/react';
import { ChevronRight, Clock, Globe, Lock, Menu, Moon, Sun, X } from 'lucide-react';
import { lazy, Suspense, useEffect, useMemo, useState } from 'react';
import { PublicDocRenderer } from '@/components/docs/PublicDocRenderer';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Skeleton } from '@/components/ui/skeleton';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { PublicDocsShowPayload, PublicSubpageTreeItem } from '@/types/docs';
import { DocPageIcon, DocsIcon } from '@/components/icons/DocsIcons';

const PublicInterface = lazy(() =>
    import('@/components/docs/PublicInterface').then((m) => ({ default: m.PublicInterface })),
);

type PublicTreeNode = PublicSubpageTreeItem & { children: PublicTreeNode[] };

function buildPublicTree(items: PublicSubpageTreeItem[]): PublicTreeNode[] {
    const map = new Map<number, PublicTreeNode>();
    for (const item of items) map.set(item.id, { ...item, children: [] });
    const roots: PublicTreeNode[] = [];
    for (const item of items) {
        const node = map.get(item.id)!;
        const parent = item.parent_id ? map.get(item.parent_id) : undefined;
        if (parent && parent.id !== node.id) parent.children.push(node);
        else roots.push(node);
    }
    return roots;
}

function PublicTreeBranch({
    nodes,
    depth,
    activePageId,
}: {
    nodes: PublicTreeNode[];
    depth: number;
    activePageId: number;
}) {
    const { t } = useTranslation();
    return (
        <ul className="space-y-0.5">
            {nodes.map((node) => {
                const active = node.id === activePageId;
                return (
                    <li key={node.id}>
                        <Link
                            href={node.url}
                            className={`flex items-center gap-2 rounded-md py-1.5 pr-2 text-xs transition-colors ${
                                active
                                    ? 'bg-[var(--accent-subtle)] font-semibold text-[var(--accent-fg)]'
                                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'
                            }`}
                            style={{ paddingLeft: `${depth * 14 + 8}px` }}
                        >
                            {node.icon_emoji ? (
                                <span className="w-4 shrink-0 text-center text-sm leading-none">{node.icon_emoji}</span>
                            ) : (
                                <DocPageIcon className="h-3.5 w-3.5 shrink-0" />
                            )}
                            <span className="truncate">{node.title || t('docs.untitled')}</span>
                        </Link>
                        {node.children.length > 0 && (
                            <PublicTreeBranch nodes={node.children} depth={depth + 1} activePageId={activePageId} />
                        )}
                    </li>
                );
            })}
        </ul>
    );
}

export default function PublicDocsShow({ publicDoc }: { publicDoc: PublicDocsShowPayload }) {
    const { t, locale } = useTranslation();
    const [dark, setDark] = useState(() =>
        typeof document !== 'undefined' ? document.documentElement.classList.contains('dark') : false,
    );
    const [sidebarOpen, setSidebarOpen] = useState(false);
    const [password, setPassword] = useState('');
    const [unlocking, setUnlocking] = useState(false);
    const [unlockError, setUnlockError] = useState<string | null>(null);

    useEffect(() => {
        if (typeof document === 'undefined') return;
        document.documentElement.classList.toggle('dark', dark);
    }, [dark]);

    const subpagesTree = publicDoc.subpagesTree ?? [];
    const treeRoots = useMemo(() => buildPublicTree(subpagesTree), [subpagesTree]);
    const allowedPageUrls = useMemo(() => {
        const map = new Map<number, string>();
        for (const item of subpagesTree) {
            map.set(item.id, item.url);
        }
        if (publicDoc.page) {
            map.set(publicDoc.page.id, `/public/docs/${publicDoc.token}`);
        }
        return map;
    }, [publicDoc.page, publicDoc.token, subpagesTree]);

    const handleUnlock = async (e: React.FormEvent) => {
        e.preventDefault();
        if (unlocking || !password) return;
        setUnlocking(true);
        setUnlockError(null);
        const res = await docsRequest<{ unlocked?: boolean }>('POST', `/public/docs/${publicDoc.token}/unlock`, {
            password,
        });
        setUnlocking(false);
        if (res.ok) {
            router.visit(window.location.pathname + window.location.search, { replace: true });
            return;
        }
        if (res.status === 429) {
            setUnlockError(t('docs.publicReader.rateLimited'));
        } else {
            setUnlockError(res.message ?? t('docs.publicReader.invalidPassword'));
        }
    };

    const page = publicDoc.page;
    const pageTitle = page?.title || t('docs.publicReader.badge');
    const hasSidebar = Boolean(publicDoc.link?.include_subpages && subpagesTree.length > 0 && page);

    return (
        <div className="flex min-h-screen flex-col bg-[var(--bg-canvas)] text-[var(--text-primary)]">
            <Head title={pageTitle} />

            {/* Distraction-free Public Header */}
            <header className="sticky top-0 z-30 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)]/95 backdrop-blur-xs">
                <div className="mx-auto flex h-14 max-w-6xl items-center justify-between gap-3 px-4 sm:px-6">
                    <div className="flex min-w-0 items-center gap-2.5">
                        {hasSidebar && (
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                className="h-8 w-8 md:hidden"
                                onClick={() => setSidebarOpen((v) => !v)}
                                aria-label={t('docs.publicReader.pagesSidebar')}
                            >
                                {sidebarOpen ? <X className="h-4 w-4" /> : <Menu className="h-4 w-4" />}
                            </Button>
                        )}
                        <Link
                            href={`/public/docs/${publicDoc.token}`}
                            className="flex min-w-0 items-center gap-2 text-sm font-semibold text-[var(--text-primary)]"
                        >
                            <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                                {page?.icon_emoji ?? <DocsIcon className="size-4" />}
                            </span>
                            <span className="truncate">{page?.space_name || pageTitle}</span>
                        </Link>
                        <Badge variant="outline" className="hidden text-[10px] sm:inline-flex">
                            <Globe className="h-3 w-3" />
                            {t('docs.publicReader.badge')}
                        </Badge>
                    </div>

                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-8 w-8"
                        onClick={() => setDark((d) => !d)}
                        aria-label={t('docs.publicReader.toggleTheme')}
                        data-testid="public-theme-toggle"
                    >
                        {dark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
                    </Button>
                </div>
            </header>

            {publicDoc.requiresPassword ? (
                <main className="flex flex-1 items-center justify-center px-4 py-12" data-testid="public-password-gate">
                    <Card className="w-full max-w-md">
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2">
                                <Lock className="h-5 w-5 text-[var(--accent-fg)]" />
                                <span>{t('docs.publicReader.passwordTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('docs.publicReader.passwordDesc')}</CardDescription>
                        </CardHeader>
                        <CardContent>
                            <form onSubmit={(e) => void handleUnlock(e)} className="space-y-4">
                                <div className="space-y-1.5">
                                    <Label htmlFor="public-doc-password">{t('docs.publicReader.passwordLabel')}</Label>
                                    <Input
                                        id="public-doc-password"
                                        type="password"
                                        required
                                        autoFocus
                                        value={password}
                                        placeholder={t('docs.publicReader.passwordPlaceholder')}
                                        onChange={(e) => setPassword(e.target.value)}
                                        data-testid="public-password-input"
                                    />
                                </div>
                                {(unlockError || publicDoc.rateLimited) && (
                                    <p
                                        className="text-xs font-medium text-[var(--danger-fg)]"
                                        role="alert"
                                        data-testid="public-password-error"
                                    >
                                        {unlockError ?? t('docs.publicReader.rateLimited')}
                                    </p>
                                )}
                                <Button
                                    type="submit"
                                    className="w-full"
                                    disabled={unlocking || !password}
                                    data-testid="public-password-submit"
                                >
                                    {unlocking ? t('docs.publicReader.unlocking') : t('docs.publicReader.unlockButton')}
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                </main>
            ) : publicDoc.notPublished ? (
                <main className="flex flex-1 items-center justify-center px-4 py-12" data-testid="public-not-published">
                    <Card className="w-full max-w-md">
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2">
                                <Clock className="h-5 w-5 text-[var(--text-muted)]" />
                                <span>{t('docs.publicReader.notPublishedTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('docs.publicReader.notPublishedDesc')}</CardDescription>
                        </CardHeader>
                    </Card>
                </main>
            ) : page ? (
                <div
                    className={`mx-auto flex w-full flex-1 flex-col md:flex-row ${publicDoc.interface ? '' : 'max-w-6xl'}`}
                >
                    {hasSidebar && (
                        <aside
                            className={`w-full shrink-0 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 md:sticky md:top-14 md:h-[calc(100dvh-3.5rem)] md:w-64 md:overflow-y-auto md:border-r md:border-b-0 ${
                                sidebarOpen ? 'block' : 'hidden md:block'
                            }`}
                            data-testid="public-subpages-sidebar"
                        >
                            <p className="mb-2 px-2 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('docs.publicReader.pagesSidebar')}
                            </p>
                            <PublicTreeBranch nodes={treeRoots} depth={0} activePageId={page.id} />
                        </aside>
                    )}

                    {publicDoc.interface ? (
                        <main
                            className="flex h-[calc(100dvh-3.5rem)] min-w-0 flex-1 flex-col"
                            data-testid="public-interface"
                        >
                            <Suspense fallback={<Skeleton className="min-h-0 w-full flex-1 rounded-none" />}>
                                <PublicInterface
                                    key={page.id}
                                    design={publicDoc.interface}
                                    title={page.title || t('docs.untitled')}
                                />
                            </Suspense>
                        </main>
                    ) : (
                        <main className="min-w-0 flex-1 px-4 py-8 sm:px-10" data-testid="public-doc-reader">
                            <article className="mx-auto max-w-3xl space-y-6">
                                {page.cover_color && (
                                    <div
                                        className="h-24 w-full rounded-xl"
                                        style={{ backgroundColor: page.cover_color }}
                                    />
                                )}
                                <header className="space-y-2 border-b border-[var(--border-subtle)] pb-4">
                                    <div className="flex items-center gap-3">
                                        {page.icon_emoji && (
                                            <span className="text-4xl leading-none">{page.icon_emoji}</span>
                                        )}
                                        <h1 className="text-3xl font-bold tracking-tight text-[var(--text-primary)]">
                                            {page.title || t('docs.untitled')}
                                        </h1>
                                    </div>
                                    <p className="text-xs text-[var(--text-muted)]">
                                        {t('docs.publicReader.updatedOn', {
                                            date: new Date(page.updated_at).toLocaleDateString(
                                                locale === 'vi' ? 'vi-VN' : 'en-US',
                                                { dateStyle: 'long' },
                                            ),
                                        })}
                                    </p>
                                </header>

                                {publicDoc.headings && publicDoc.headings.length > 2 && (
                                    <nav
                                        aria-label={t('docs.pane.outline')}
                                        className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3"
                                    >
                                        <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                            {t('docs.pane.outline')}
                                        </p>
                                        <ul className="space-y-1 text-xs">
                                            {publicDoc.headings.map((h) => (
                                                <li key={h.id} style={{ paddingLeft: `${(h.level - 1) * 12}px` }}>
                                                    <a
                                                        href={`#${h.id}`}
                                                        className="inline-flex items-center gap-1 text-[var(--text-secondary)] hover:text-[var(--accent-fg)]"
                                                    >
                                                        <ChevronRight className="h-3 w-3 opacity-60" />
                                                        <span>{h.text}</span>
                                                    </a>
                                                </li>
                                            ))}
                                        </ul>
                                    </nav>
                                )}

                                {publicDoc.design ? (
                                    <div className="space-y-6" data-testid="public-design">
                                        {publicDoc.design.length === 0 && (
                                            <p className="text-sm text-[var(--text-secondary)]">
                                                {t('design.waitsForApproval')}
                                            </p>
                                        )}
                                        {publicDoc.design.map((sheet) => (
                                            <img
                                                key={sheet.number}
                                                src={sheet.url}
                                                alt={sheet.text || t('design.pages.number', { number: sheet.number })}
                                                width={Math.round(sheet.width)}
                                                height={Math.round(sheet.height)}
                                                loading="lazy"
                                                className="mx-auto h-auto max-w-full border border-[var(--border-default)]"
                                            />
                                        ))}
                                    </div>
                                ) : (
                                    <PublicDocRenderer doc={page.content_json} allowedPageUrls={allowedPageUrls} />
                                )}

                                <footer className="border-t border-[var(--border-subtle)] pt-6 text-center text-xs text-[var(--text-muted)]">
                                    {t('docs.publicReader.poweredBy')}
                                </footer>
                            </article>
                        </main>
                    )}
                </div>
            ) : null}
        </div>
    );
}
