import { Form, Head, Link, router } from '@inertiajs/react';
import { useState } from 'react';
import { MemoryAssistant, memoryCopy, type SprintOption } from '@/components/projects/MemoryAssistant';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { Project } from '@/types/org';

interface Memory {
    id: number;
    author_id: number | null;
    content: string;
    category: string;
    source_ref: string;
    confidence: number;
    version: number;
    state: 'pending' | 'approved' | 'revoked' | 'rejected';
    pinned: boolean;
    expires_at: string | null;
}

interface Props {
    project: Project;
    memories: Memory[];
    sourceLinks: Record<string, string>;
    canReview: boolean;
    canPropose: boolean;
    canCreate: boolean;
    aiEnabled: boolean;
    sprints: SprintOption[];
    viewerId: number;
    search: string;
    page: number;
    lastPage: number;
    total: number;
}

export default function ProjectMemory({
    project,
    memories,
    sourceLinks,
    canReview,
    canPropose,
    canCreate,
    aiEnabled,
    sprints,
    viewerId,
    search,
    page,
    lastPage,
    total,
}: Props) {
    const { t, locale } = useTranslation();
    const copy = memoryCopy[locale];
    const [busy, setBusy] = useState(false);
    const path = `/projects/${project.id}/memory`;
    const pageUrl = (number: number) => {
        const params = new URLSearchParams();
        if (search) params.set('q', search);
        if (number > 1) params.set('page', String(number));
        return params.size ? `${path}?${params}` : path;
    };
    const title = t('projects.views.memory');
    return (
        <ProjectLayout project={project} activeTab="memory" tabs>
            <Head title={`${title} · ${project.name}`} />
            <section className="space-y-4">
                <MemoryAssistant
                    key={project.id}
                    projectId={project.id}
                    canPropose={canPropose}
                    canCreate={canCreate}
                    aiEnabled={aiEnabled}
                    sprints={sprints}
                />
                <p className="text-muted-foreground text-sm">{copy.legacySourceNotice}</p>
                <Form key={search} action={path} method="get" role="search" className="flex flex-wrap items-end gap-2">
                    <Input
                        id="memory-search"
                        aria-label={t('projects.views.memorySearch')}
                        placeholder={t('projects.views.memorySearch')}
                        className="h-8 w-48 text-[13px]"
                        type="search"
                        name="q"
                        defaultValue={search}
                        maxLength={200}
                    />
                    <Button size="sm" variant="outline" type="submit">
                        {t('common.search')}
                    </Button>
                    {search && (
                        <Button size="sm" variant="ghost" asChild>
                            <Link href={path}>{t('projects.views.memoryClear')}</Link>
                        </Button>
                    )}
                </Form>
                <nav aria-label={t('projects.views.memoryPages')} className="flex flex-wrap items-center gap-2">
                    <span aria-live="polite" className="mr-auto text-sm">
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
                {!memories.length && (
                    <p role="status" className="text-muted-foreground">
                        {t('projects.views.memoryEmpty')}
                    </p>
                )}
                {memories.map((m) => {
                    const review = (action: string, content?: string) =>
                        router.patch(
                            pageUrl(page),
                            { memory_id: m.id, expected_version: m.version, action, content },
                            {
                                preserveScroll: true,
                                onStart: () => setBusy(true),
                                onFinish: () => setBusy(false),
                            },
                        );
                    const sourceUrl = Object.hasOwn(sourceLinks, m.source_ref) ? sourceLinks[m.source_ref] : undefined;
                    const editable =
                        canReview &&
                        ['approved', 'pending'].includes(m.state) &&
                        (!m.expires_at || Date.parse(m.expires_at) > Date.now());
                    return (
                        <article key={`${m.id}-${m.version}`} className="space-y-3 rounded-lg border p-4">
                            <header className="flex flex-wrap items-center gap-2 text-sm">
                                <strong>{m.category === 'decision' ? copy.decision : m.category}</strong> ·{' '}
                                {copy.states[m.state]} · v{m.version} · {m.confidence}%
                                {m.pinned && <span className="text-primary">{t('projects.views.memoryPinned')}</span>}
                                {m.expires_at && <time dateTime={m.expires_at}>{m.expires_at}</time>}
                            </header>
                            <p className="whitespace-pre-wrap break-words">{m.content}</p>
                            <p className="text-muted-foreground break-all text-xs">
                                {sourceUrl ? (
                                    <Link className="text-primary underline" href={sourceUrl}>
                                        {m.source_ref}
                                    </Link>
                                ) : (
                                    m.source_ref
                                )}
                            </p>
                            {editable && (
                                <fieldset disabled={busy} className="flex flex-wrap gap-2">
                                    <legend className="sr-only">
                                        {m.source_ref} · #{m.id}
                                    </legend>
                                    {m.state === 'pending' ? (
                                        <>
                                            {viewerId !== m.author_id && (
                                                <Button size="sm" onClick={() => review('approve')}>
                                                    {t('projects.views.approveMemory')}
                                                </Button>
                                            )}
                                            <Button size="sm" variant="outline" onClick={() => review('reject')}>
                                                {t('projects.views.rejectMemory')}
                                            </Button>
                                        </>
                                    ) : (
                                        <>
                                            <Button size="sm" onClick={() => review(m.pinned ? 'unpin' : 'pin')}>
                                                {m.pinned
                                                    ? t('projects.views.unpinMemory')
                                                    : t('projects.views.pinMemory')}
                                            </Button>
                                            <Button size="sm" variant="outline" onClick={() => review('revoke')}>
                                                {t('projects.views.revokeMemory')}
                                            </Button>
                                        </>
                                    )}
                                    <MemoryEditor memory={m} save={(content) => review('edit', content)} />
                                </fieldset>
                            )}
                        </article>
                    );
                })}
            </section>
        </ProjectLayout>
    );
}

function MemoryEditor({ memory, save }: { memory: Memory; save: (content: string) => void }) {
    const [text, setText] = useState(memory.content);
    const { t } = useTranslation();
    const label = t('projects.views.memoryEdit');
    return (
        <details className="w-full">
            <summary className="cursor-pointer text-sm">{label}</summary>
            <textarea
                aria-label={label}
                className="my-2 min-h-28 w-full rounded border p-2"
                maxLength={8000}
                value={text}
                onChange={(e) => setText(e.target.value)}
            />
            <Button size="sm" disabled={!text.trim() || text === memory.content} onClick={() => save(text)}>
                {label}
            </Button>
        </details>
    );
}
