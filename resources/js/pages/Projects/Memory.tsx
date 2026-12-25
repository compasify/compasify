import { Head, Link, router } from '@inertiajs/react';
import { MoreHorizontal, Pencil, Pin, PinOff, Search, Trash2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { DialogButtons, MemoryActions, type SprintOption } from '@/components/projects/MemoryAssistant';
import { SettingsField } from '@/components/settings/SettingsPrimitives';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import { type TranslationKey, useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project } from '@/types/org';

interface Memory {
    id: number;
    content: string;
    category: string;
    source_ref: string;
    confidence: number;
    version: number;
    state: 'pending' | 'approved' | 'rejected';
    pinned: boolean;
    expires_at: string | null;
}

interface Props {
    project: Project;
    memories: Memory[];
    sourceLinks: Record<string, string>;
    canApprove: boolean;
    canEdit: boolean;
    canDelete: boolean;
    canPropose: boolean;
    canCreate: boolean;
    aiEnabled: boolean;
    sprints: SprintOption[];
    search: string;
    page: number;
    lastPage: number;
    total: number;
}

const STATE_BADGES = { pending: 'warning', approved: 'success', rejected: 'danger' } as const;

export default function ProjectMemory({
    project,
    memories,
    sourceLinks,
    canApprove,
    canEdit,
    canDelete,
    canPropose,
    canCreate,
    aiEnabled,
    sprints,
    search,
    page,
    lastPage,
    total,
}: Props) {
    const { t } = useTranslation();
    const [busy, setBusy] = useState(false);
    const [editing, setEditing] = useState<Memory | null>(null);
    const [ending, setEnding] = useState<{ memory: Memory; action: 'reject' | 'delete' } | null>(null);
    const path = `/projects/${project.id}/memory`;
    const pageUrl = (number: number) => {
        const params = new URLSearchParams();
        if (search) params.set('q', search);
        if (number > 1) params.set('page', String(number));
        return params.size ? `${path}?${params}` : path;
    };
    const review = (memory: Memory, action: string, content?: string, onSuccess?: () => void) =>
        router.patch(
            pageUrl(page),
            { memory_id: memory.id, expected_version: memory.version, action, content },
            {
                preserveScroll: true,
                onStart: () => setBusy(true),
                onSuccess,
                onFinish: () => setBusy(false),
            },
        );

    return (
        <ProjectLayout project={project} activeTab="memory" tabs>
            <Head title={`${t('projects.views.memory')} · ${project.name}`} />
            <div className="space-y-4">
                <div className="flex flex-wrap items-center justify-end gap-2 empty:hidden">
                    {(memories.length > 0 || search) && <MemorySearch path={path} search={search} />}
                    <MemoryActions
                        key={project.id}
                        projectId={project.id}
                        canPropose={canPropose}
                        canCreate={canCreate}
                        aiEnabled={aiEnabled}
                        sprints={sprints}
                    />
                </div>

                {memories.length > 0 ? (
                    <Card className="overflow-hidden">
                        <ul className="divide-y divide-[var(--border-subtle)]">
                            {memories.map((memory) => (
                                <MemoryRow
                                    key={`${memory.id}-${memory.version}`}
                                    memory={memory}
                                    sourceUrl={
                                        Object.hasOwn(sourceLinks, memory.source_ref)
                                            ? sourceLinks[memory.source_ref]
                                            : undefined
                                    }
                                    canApprove={canApprove}
                                    canEdit={canEdit}
                                    canDelete={canDelete}
                                    busy={busy}
                                    onReview={(action) => review(memory, action)}
                                    onEnd={(action) => setEnding({ memory, action })}
                                    onEdit={() => setEditing(memory)}
                                />
                            ))}
                        </ul>
                    </Card>
                ) : search ? (
                    <div role="status" className="py-12 text-center text-sm text-[var(--text-muted)]">
                        <p className="wrap-anywhere">{t('projectMemory.noMatches', { query: search })}</p>
                        <Button asChild size="sm" variant="outline" className="mt-3">
                            <Link href={path}>{t('projectMemory.clearSearch')}</Link>
                        </Button>
                    </div>
                ) : (
                    <EmptyState
                        title={t('projectMemory.emptyTitle')}
                        description={t('projectMemory.emptyDescription')}
                    />
                )}

                {lastPage > 1 && (
                    <nav aria-label={t('projectMemory.pages')} className="flex items-center justify-end gap-2">
                        <span aria-live="polite" className="text-xs text-[var(--text-muted)]">
                            {t('common.pageOf', { page, total: lastPage, count: total })}
                        </span>
                        {page > 1 && (
                            <Button asChild variant="outline" size="sm">
                                <Link href={pageUrl(page - 1)} rel="prev">
                                    {t('common.previous')}
                                </Link>
                            </Button>
                        )}
                        {page < lastPage && (
                            <Button asChild variant="outline" size="sm">
                                <Link href={pageUrl(page + 1)} rel="next">
                                    {t('common.next')}
                                </Link>
                            </Button>
                        )}
                    </nav>
                )}
            </div>

            <Dialog open={editing !== null} onOpenChange={(open) => !open && setEditing(null)}>
                {editing && (
                    <MemoryEditor
                        key={`${editing.id}-${editing.version}`}
                        memory={editing}
                        busy={busy}
                        onCancel={() => setEditing(null)}
                        onSave={(content) => review(editing, 'edit', content, () => setEditing(null))}
                    />
                )}
            </Dialog>

            <AlertDialog open={ending !== null} onOpenChange={(open) => !open && setEnding(null)}>
                {ending && (
                    <AlertDialogContent>
                        <AlertDialogHeader>
                            <AlertDialogTitle>{t(`projectMemory.${ending.action}Title`)}</AlertDialogTitle>
                            <AlertDialogDescription>
                                {t(`projectMemory.${ending.action}Description`)}
                            </AlertDialogDescription>
                        </AlertDialogHeader>
                        <p className="line-clamp-3 border-l-2 border-[var(--border-strong)] pl-3 text-sm wrap-anywhere text-[var(--text-secondary)]">
                            {ending.memory.content}
                        </p>
                        <AlertDialogFooter>
                            <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                            <AlertDialogAction onClick={() => review(ending.memory, ending.action)}>
                                {t(`projectMemory.${ending.action}`)}
                            </AlertDialogAction>
                        </AlertDialogFooter>
                    </AlertDialogContent>
                )}
            </AlertDialog>
        </ProjectLayout>
    );
}

function MemorySearch({ path, search }: { path: string; search: string }) {
    const { t } = useTranslation();
    const [query, setQuery] = useState(search);
    const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
    useEffect(() => () => clearTimeout(timer.current), []);
    // Follow the address when it changes elsewhere, such as "Clear search" or the Back button,
    // but never overwrite what is being typed while our own request is on its way.
    const requested = useRef(search);
    useEffect(() => {
        if (search === requested.current) return;
        requested.current = search;
        setQuery(search);
    }, [search]);

    function find(value: string) {
        clearTimeout(timer.current);
        const q = value.trim();
        if (q === requested.current) return;
        requested.current = q;
        router.get(path, q ? { q } : {}, { preserveState: true, preserveScroll: true, replace: true });
    }

    return (
        <form
            role="search"
            className="relative mr-auto w-64 max-w-full"
            onSubmit={(event) => {
                event.preventDefault();
                find(query);
            }}
        >
            <Search className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
            <Input
                type="search"
                aria-label={t('projectMemory.search')}
                placeholder={t('projectMemory.search')}
                className="h-8 pl-7 text-[13px]"
                maxLength={200}
                value={query}
                onChange={(event) => {
                    const { value } = event.target;
                    setQuery(value);
                    clearTimeout(timer.current);
                    timer.current = setTimeout(() => find(value), 350);
                }}
            />
        </form>
    );
}

function MemoryRow({
    memory,
    sourceUrl,
    canApprove,
    canEdit,
    canDelete,
    busy,
    onReview,
    onEnd,
    onEdit,
}: {
    memory: Memory;
    sourceUrl?: string;
    canApprove: boolean;
    canEdit: boolean;
    canDelete: boolean;
    busy: boolean;
    onReview: (action: 'approve' | 'pin' | 'unpin') => void;
    onEnd: (action: 'reject' | 'delete') => void;
    onEdit: () => void;
}) {
    const { t, locale } = useTranslation();
    const expiry = memory.expires_at ? new Date(memory.expires_at) : null;
    const expired = expiry !== null && expiry.getTime() <= Date.now();
    const pending = memory.state === 'pending';
    const reviewable = canApprove && !expired && pending;
    const pinnable = canApprove && !expired && memory.state === 'approved';
    const editable = canEdit && !expired && memory.state !== 'rejected';
    const hasMenu = pinnable || editable || canDelete;

    return (
        <li className="px-5 py-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <h2 className="text-xs font-semibold text-[var(--text-secondary)]">
                        {t(`projectMemory.categories.${memory.category}` as TranslationKey)}
                    </h2>
                    <Badge variant={STATE_BADGES[memory.state]}>{t(`projectMemory.states.${memory.state}`)}</Badge>
                    {memory.pinned && (
                        <span className="inline-flex items-center gap-1 text-xs text-[var(--accent-fg)]">
                            <Pin className="size-3.5" />
                            {t('projectMemory.pinned')}
                        </span>
                    )}
                </div>
                {(reviewable || hasMenu) && (
                    <div className="flex items-center gap-1.5">
                        {reviewable && (
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={busy}
                                onClick={() => onEnd('reject')}
                            >
                                {t('projectMemory.reject')}
                            </Button>
                        )}
                        {reviewable && (
                            <Button type="button" size="sm" disabled={busy} onClick={() => onReview('approve')}>
                                {t('projectMemory.approve')}
                            </Button>
                        )}
                        {hasMenu && (
                            <DropdownMenu modal={false}>
                                <DropdownMenuTrigger asChild>
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant="ghost"
                                        disabled={busy}
                                        aria-label={t('common.moreOptions')}
                                    >
                                        <MoreHorizontal className="size-4" />
                                    </Button>
                                </DropdownMenuTrigger>
                                <DropdownMenuContent align="end">
                                    {pinnable && (
                                        <DropdownMenuItem onSelect={() => onReview(memory.pinned ? 'unpin' : 'pin')}>
                                            {memory.pinned ? <PinOff className="size-4" /> : <Pin className="size-4" />}
                                            {t(memory.pinned ? 'projectMemory.unpin' : 'projectMemory.pin')}
                                        </DropdownMenuItem>
                                    )}
                                    {editable && (
                                        <DropdownMenuItem onSelect={onEdit}>
                                            <Pencil className="size-4" />
                                            {t('projectMemory.edit')}
                                        </DropdownMenuItem>
                                    )}
                                    {canDelete && (
                                        <>
                                            {(pinnable || editable) && <DropdownMenuSeparator />}
                                            <DropdownMenuItem
                                                className="text-[var(--danger-fg)]"
                                                onSelect={() => onEnd('delete')}
                                            >
                                                <Trash2 className="size-4" />
                                                {t('projectMemory.delete')}
                                            </DropdownMenuItem>
                                        </>
                                    )}
                                </DropdownMenuContent>
                            </DropdownMenu>
                        )}
                    </div>
                )}
            </div>
            <p className="mt-2 max-w-prose text-sm leading-relaxed wrap-anywhere whitespace-pre-wrap text-[var(--text-primary)]">
                {memory.content}
            </p>
            <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-[var(--text-muted)]">
                <div className="flex min-w-0 items-baseline gap-1.5">
                    {t('projectMemory.source')}
                    <p className="font-mono break-all text-[var(--text-secondary)]">
                        {sourceUrl ? (
                            <Link className="text-[var(--accent-fg)] hover:underline" href={sourceUrl}>
                                {memory.source_ref}
                            </Link>
                        ) : (
                            memory.source_ref
                        )}
                    </p>
                </div>
                <span>{t('projectMemory.version', { number: memory.version })}</span>
                <span>{t('projectMemory.confidence', { percent: memory.confidence })}</span>
                {expiry && (
                    <time
                        dateTime={memory.expires_at ?? undefined}
                        className={expired ? 'text-[var(--danger-fg)]' : undefined}
                    >
                        {t(expired ? 'projectMemory.expired' : 'projectMemory.expires', {
                            date: expiry.toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' }),
                        })}
                    </time>
                )}
            </div>
        </li>
    );
}

function MemoryEditor({
    memory,
    busy,
    onCancel,
    onSave,
}: {
    memory: Memory;
    busy: boolean;
    onCancel: () => void;
    onSave: (content: string) => void;
}) {
    const { t } = useTranslation();
    const [text, setText] = useState(memory.content);
    return (
        <DialogContent className="sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>{t('projectMemory.edit')}</DialogTitle>
                <DialogDescription>{t('projectMemory.editDescription')}</DialogDescription>
            </DialogHeader>
            <form
                className="space-y-4"
                onSubmit={(event) => {
                    event.preventDefault();
                    onSave(text);
                }}
            >
                <SettingsField
                    id="memory-edit"
                    label={t(`projectMemory.categories.${memory.category}` as TranslationKey)}
                >
                    <Textarea
                        id="memory-edit"
                        rows={8}
                        maxLength={8000}
                        value={text}
                        onChange={(event) => setText(event.target.value)}
                    />
                </SettingsField>
                <DialogButtons>
                    <Button type="button" variant="outline" onClick={onCancel}>
                        {t('common.cancel')}
                    </Button>
                    <Button type="submit" disabled={busy || !text.trim() || text === memory.content}>
                        {busy ? t('common.saving') : t('projectMemory.edit')}
                    </Button>
                </DialogButtons>
            </form>
        </DialogContent>
    );
}
