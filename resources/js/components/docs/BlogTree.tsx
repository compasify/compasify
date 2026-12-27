import { Link } from '@inertiajs/react';
import { ChevronRight, Newspaper, Plus } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useTranslation } from '@/i18n';
import { groupBlogPosts, withOpenPost, type BlogTreePost } from '@/lib/blogTree';
import { docsRequest, docsSpaceUrl, GENERAL_DOCS_KEY, isUntitled } from '@/lib/docsApi';
import type { DocsSpace } from '@/types/docs';
import { PageTypeIcon } from './PageTypeIcon';

/** The most the server returns; older posts are found by searching. */
const POST_LIMIT = 100;

// The sidebar is drawn anew on every page, so what it loaded and what the reader opened stay here.
const loadedPosts = new Map<number, BlogTreePost[]>();
const toggledGroups = new Map<string, boolean>();

const ROW =
    'group flex items-center gap-1.5 rounded-md py-1.5 pr-1 text-[13px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]';

/** The space's blog in the sidebar: drafts, then posts by year and month. */
export function BlogTree({
    space,
    openPost,
    search,
    onCreate,
}: {
    space: DocsSpace;
    /** The post being read, with its current title and date. */
    openPost: BlogTreePost | null;
    search: string;
    onCreate?: () => void;
}) {
    const { t, locale } = useTranslation();
    const spaceId = space.id ?? null;
    const spaceKey = space.key ?? GENERAL_DOCS_KEY;
    const openPostId = openPost?.id ?? null;
    const [posts, setPosts] = useState<BlogTreePost[] | null>(() => (spaceId && loadedPosts.get(spaceId)) || null);
    const [failed, setFailed] = useState(false);
    const [, redraw] = useState(0);

    useEffect(() => {
        if (!spaceId) return;
        let current = true;
        void docsRequest<{ blog_posts: BlogTreePost[] }>(
            'GET',
            `/docs/projects/${encodeURIComponent(spaceKey)}/blog?limit=${POST_LIMIT}`,
        ).then((res) => {
            if (!current) return;
            setFailed(!res.ok);
            if (!res.ok || !res.data) return;
            loadedPosts.set(spaceId, res.data.blog_posts);
            setPosts(res.data.blog_posts);
        });
        return () => {
            current = false;
        };
    }, [spaceId, spaceKey, openPostId]);

    // The blog sits below the page tree, so a long tree would hide the post being read.
    const activeRow = useRef<HTMLLIElement>(null);
    const loaded = posts !== null;
    useEffect(() => {
        if (openPostId) activeRow.current?.scrollIntoView({ block: 'nearest' });
    }, [openPostId, loaded]);

    const query = search.trim().toLowerCase();
    const { drafts, years } = useMemo(() => {
        const all = withOpenPost(posts ?? [], openPost);
        return groupBlogPosts(query ? all.filter((post) => post.title.toLowerCase().includes(query)) : all);
    }, [openPost, posts, query]);

    const feedUrl = `${docsSpaceUrl(space)}${docsSpaceUrl(space).includes('?') ? '&' : '?'}tab=blog`;
    const empty = drafts.length === 0 && years.length === 0;
    if (query && empty) return null;

    const stateKey = (key: string) => `${spaceId}:${key}`;
    // Until the reader decides, the newest month and the month of the open post are open.
    const isOpen = (key: string, byDefault: boolean) =>
        Boolean(query) || (toggledGroups.get(stateKey(key)) ?? byDefault);
    const toggle = (key: string, open: boolean) => {
        toggledGroups.set(stateKey(key), !open);
        redraw((n) => n + 1);
    };

    const group = (key: string, label: string, count: number, depth: number, byDefault: boolean, body: ReactNode) => {
        const open = isOpen(key, byDefault);
        return (
            <li key={key}>
                <button
                    type="button"
                    aria-expanded={open}
                    onClick={() => toggle(key, open)}
                    className={`${ROW} w-full cursor-pointer text-left focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none`}
                    style={{ paddingLeft: `${depth * 14 + 4}px` }}
                    data-testid={`blog-tree-${key}`}
                >
                    <span className="flex h-5 w-5 shrink-0 items-center justify-center">
                        <ChevronRight className={`h-3.5 w-3.5 transition-transform ${open ? 'rotate-90' : ''}`} />
                    </span>
                    <span className="min-w-0 flex-1 truncate first-letter:uppercase">{label}</span>
                    <span className="px-1 text-[11px] text-[var(--text-muted)]">{count}</span>
                </button>
                {open && <ul className="space-y-0.5">{body}</ul>}
            </li>
        );
    };

    const row = (post: BlogTreePost, depth: number) => {
        const title = isUntitled(post.title) ? t('docs.untitled') : post.title;
        const active = post.id === openPostId;
        return (
            <li key={post.id} ref={active ? activeRow : undefined}>
                <Link
                    href={post.url}
                    preserveScroll
                    title={title}
                    aria-current={active ? 'page' : undefined}
                    className={
                        active
                            ? 'flex items-center gap-1.5 rounded-md bg-[var(--accent-subtle)] py-1.5 pr-1 text-[13px] font-medium text-[var(--accent-fg)]'
                            : ROW
                    }
                    style={{ paddingLeft: `${depth * 14 + 10}px` }}
                    data-testid={`blog-tree-post-${post.id}`}
                >
                    <PageTypeIcon iconEmoji={post.icon_emoji} contentType="blog_post" />
                    <span className="truncate">{title}</span>
                </Link>
            </li>
        );
    };

    const monthName = (year: number, month: number) =>
        new Intl.DateTimeFormat(locale === 'vi' ? 'vi-VN' : 'en-US', { month: 'long' }).format(
            new Date(year, month - 1, 1),
        );

    return (
        <section className="mt-2 border-t border-[var(--border-subtle)] pt-2 pb-1" data-testid="blog-tree">
            <div className="flex items-center gap-1 pr-1">
                <Link
                    href={feedUrl}
                    className="flex min-w-0 flex-1 items-center gap-2 rounded-md px-2 py-1.5 text-[13px] font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    data-testid="sidebar-blog-link"
                >
                    <Newspaper className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                    <span className="truncate">{t('docs.projects.blogTab')}</span>
                </Link>
                {onCreate && (
                    <button
                        type="button"
                        title={t('docs.blog.newPost')}
                        aria-label={t('docs.blog.newPost')}
                        onClick={onCreate}
                        className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                        data-testid="blog-tree-create"
                    >
                        <Plus className="h-3.5 w-3.5" />
                    </button>
                )}
            </div>
            {empty ? (
                <p className="px-2 py-1 text-xs text-[var(--text-muted)]">
                    {failed ? t('docs.errors.generic') : posts ? t('docs.blog.emptyTitle') : t('common.loading')}
                </p>
            ) : (
                <ul className="space-y-0.5">
                    {drafts.length > 0 &&
                        group(
                            'drafts',
                            t('docs.blog.drafts'),
                            drafts.length,
                            0,
                            true,
                            drafts.map((post) => row(post, 2)),
                        )}
                    {years.map((year, yearIndex) => {
                        const hasOpenPost = year.months.some((m) => m.posts.some((p) => p.id === openPostId));
                        return group(
                            year.key,
                            String(year.year),
                            year.count,
                            0,
                            yearIndex === 0 || hasOpenPost,
                            year.months.map((month, monthIndex) =>
                                group(
                                    month.key,
                                    monthName(year.year, month.month),
                                    month.posts.length,
                                    1,
                                    (yearIndex === 0 && monthIndex === 0) ||
                                        month.posts.some((p) => p.id === openPostId),
                                    month.posts.map((post) => row(post, 3)),
                                ),
                            ),
                        );
                    })}
                </ul>
            )}
            {!query && posts && posts.filter((post) => post.published_at).length >= POST_LIMIT && (
                <Link
                    href={`${docsSpaceUrl(space)}${docsSpaceUrl(space).includes('?') ? '&' : '?'}tab=search`}
                    className="block rounded-md px-2 py-1.5 text-xs text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                >
                    {t('docs.blog.searchOlder', { count: POST_LIMIT })}
                </Link>
            )}
        </section>
    );
}
