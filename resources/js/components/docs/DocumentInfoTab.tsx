import { Link } from '@inertiajs/react';
import { ArrowUpRight, Link2, Plus, Tag, X } from 'lucide-react';
import { useState } from 'react';
import { IssueEmbedCard } from '@/components/editor/extensions/IssueEmbedNode';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';
import type { DocIssuePreview, DocStats, LinkedPage, PageDto, PageLabelDto } from '@/types/docs';

function StatCard({ label, value, testId }: { label: string; value: string; testId: string }) {
    return (
        <div
            className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5"
            data-testid={testId}
        >
            <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">{label}</p>
            <p className="mt-0.5 text-lg font-bold text-[var(--text-primary)]">{value}</p>
        </div>
    );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
    return (
        <section className="space-y-2">
            <h3 className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">{title}</h3>
            {children}
        </section>
    );
}

function LinkedPageList({ pages, emptyText }: { pages: LinkedPage[]; emptyText: string }) {
    const { t } = useTranslation();
    if (pages.length === 0) return <p className="text-xs text-[var(--text-muted)]">{emptyText}</p>;
    return (
        <ul className="space-y-1">
            {pages.map((p) => (
                <li key={p.id}>
                    <Link
                        href={p.url}
                        className="flex items-center gap-2 rounded-md px-1.5 py-1 text-[13px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                    >
                        <span className="w-4 text-center">{p.icon_emoji ?? '📄'}</span>
                        <span className="min-w-0 flex-1 truncate">{p.title || t('docs.untitled')}</span>
                        {p.project_key && (
                            <span className="font-mono text-[10px] text-[var(--text-muted)]">{p.project_key}</span>
                        )}
                    </Link>
                </li>
            ))}
        </ul>
    );
}

export function readingTimeLabel(stats: DocStats, t: ReturnType<typeof useTranslation>['t']): string {
    if (stats.words === 0) return t('docs.info.readingSeconds', { count: 0 });
    if (stats.reading_time_seconds > 0 && stats.reading_time_seconds < 60) {
        return t('docs.info.readingSeconds', { count: stats.reading_time_seconds });
    }
    return t('docs.info.readingMinutes', { count: Math.ceil(stats.words / 200) });
}

export function DocumentInfoTab({
    page,
    stats,
    contributors,
    orgLabels,
    canEdit,
    linkedIssues,
    backlinks,
    forwardLinks,
    onAttachLabel,
    onDetachLabel,
}: {
    page: PageDto;
    stats: DocStats;
    contributors: UserSummary[];
    orgLabels: PageLabelDto[];
    canEdit: boolean;
    linkedIssues: DocIssuePreview[];
    backlinks: LinkedPage[];
    forwardLinks: LinkedPage[];
    onAttachLabel: (input: { page_label_id: number } | { name: string }) => void;
    onDetachLabel: (labelId: number) => void;
}) {
    const { t, locale } = useTranslation();
    const [labelOpen, setLabelOpen] = useState(false);
    const [labelQuery, setLabelQuery] = useState('');
    const attachedIds = new Set(page.labels.map((l) => l.id));
    const available = orgLabels.filter((l) => !attachedIds.has(l.id));
    const fmt = (iso: string) =>
        new Date(iso).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', { dateStyle: 'medium', timeStyle: 'short' });
    const exactMatch = orgLabels.some((l) => l.name.toLowerCase() === labelQuery.trim().toLowerCase());

    return (
        <div className="space-y-5" data-testid="doc-info-tab">
            <div className="grid grid-cols-2 gap-2">
                <StatCard label={t('docs.info.words')} value={stats.words.toLocaleString()} testId="doc-stat-words" />
                <StatCard
                    label={t('docs.info.characters')}
                    value={stats.characters.toLocaleString()}
                    testId="doc-stat-characters"
                />
                <StatCard
                    label={t('docs.info.paragraphs')}
                    value={stats.paragraphs.toLocaleString()}
                    testId="doc-stat-paragraphs"
                />
                <StatCard
                    label={t('docs.info.readingTime')}
                    value={readingTimeLabel(stats, t)}
                    testId="doc-stat-reading"
                />
            </div>

            <Section title={t('docs.info.details')}>
                <dl className="space-y-1 text-xs">
                    <div className="flex justify-between gap-2">
                        <dt className="text-[var(--text-muted)]">{t('docs.info.owner')}</dt>
                        <dd className="truncate font-medium text-[var(--text-primary)]">{page.owner?.name ?? '—'}</dd>
                    </div>
                    <div className="flex justify-between gap-2">
                        <dt className="text-[var(--text-muted)]">{t('docs.info.created')}</dt>
                        <dd className="text-[var(--text-secondary)]">{fmt(page.created_at)}</dd>
                    </div>
                    <div className="flex justify-between gap-2">
                        <dt className="text-[var(--text-muted)]">{t('docs.info.updated')}</dt>
                        <dd className="text-[var(--text-secondary)]">{fmt(page.updated_at)}</dd>
                    </div>
                </dl>
            </Section>

            <Section title={t('docs.info.contributors')}>
                {contributors.length === 0 ? (
                    <p className="text-xs text-[var(--text-muted)]">—</p>
                ) : (
                    <ul className="space-y-1.5" data-testid="doc-contributors">
                        {contributors.map((u) => (
                            <li key={u.id} className="flex items-center gap-2 text-[13px]">
                                <Avatar className="h-6 w-6">
                                    {u.avatar_url && <AvatarImage src={u.avatar_url} alt={u.name} />}
                                    <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-semibold text-white">
                                        {u.name.slice(0, 2).toUpperCase()}
                                    </AvatarFallback>
                                </Avatar>
                                <span className="truncate text-[var(--text-primary)]">{u.name}</span>
                            </li>
                        ))}
                    </ul>
                )}
            </Section>

            <Section title={t('docs.info.labels')}>
                <div className="flex flex-wrap items-center gap-1.5" data-testid="doc-labels">
                    {page.labels.map((label) => (
                        <span
                            key={label.id}
                            className="inline-flex items-center gap-1 rounded-full border border-[var(--border-default)] px-2 py-0.5 text-[11px] font-medium text-[var(--text-primary)]"
                        >
                            <span
                                className="h-2 w-2 rounded-full"
                                style={{ backgroundColor: label.color ?? 'var(--text-muted)' }}
                            />
                            {label.name}
                            {canEdit && (
                                <button
                                    type="button"
                                    aria-label={t('docs.info.removeLabel', { name: label.name })}
                                    onClick={() => onDetachLabel(label.id)}
                                    className="cursor-pointer rounded-full text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                >
                                    <X className="h-3 w-3" />
                                </button>
                            )}
                        </span>
                    ))}
                    {page.labels.length === 0 && !canEdit && (
                        <span className="text-xs text-[var(--text-muted)]">{t('docs.info.noLabels')}</span>
                    )}
                    {canEdit && (
                        <Popover open={labelOpen} onOpenChange={setLabelOpen}>
                            <PopoverTrigger asChild>
                                <button
                                    type="button"
                                    data-testid="doc-add-label"
                                    className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-dashed border-[var(--border-strong)] px-2 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                >
                                    <Plus className="h-3 w-3" />
                                    {t('docs.info.addLabel')}
                                </button>
                            </PopoverTrigger>
                            <PopoverContent align="start" className="w-60 p-0">
                                <Command>
                                    <CommandInput
                                        value={labelQuery}
                                        onValueChange={setLabelQuery}
                                        placeholder={t('docs.info.searchLabels')}
                                    />
                                    <CommandList>
                                        <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                                        <CommandGroup>
                                            {available.map((label) => (
                                                <CommandItem
                                                    key={label.id}
                                                    value={label.name}
                                                    onSelect={() => {
                                                        onAttachLabel({ page_label_id: label.id });
                                                        setLabelOpen(false);
                                                    }}
                                                >
                                                    <Tag
                                                        className="h-3.5 w-3.5"
                                                        style={{ color: label.color ?? undefined }}
                                                    />
                                                    {label.name}
                                                </CommandItem>
                                            ))}
                                            {labelQuery.trim() && !exactMatch && (
                                                <CommandItem
                                                    value={`create-${labelQuery}`}
                                                    onSelect={() => {
                                                        onAttachLabel({ name: labelQuery.trim() });
                                                        setLabelQuery('');
                                                        setLabelOpen(false);
                                                    }}
                                                >
                                                    <Plus className="h-3.5 w-3.5" />
                                                    {t('docs.info.createLabel', { name: labelQuery.trim() })}
                                                </CommandItem>
                                            )}
                                        </CommandGroup>
                                    </CommandList>
                                </Command>
                            </PopoverContent>
                        </Popover>
                    )}
                </div>
            </Section>

            <Section title={t('docs.info.linkedIssues')}>
                {linkedIssues.length === 0 ? (
                    <p className="text-xs text-[var(--text-muted)]">{t('docs.info.noLinkedIssues')}</p>
                ) : (
                    <ul className="space-y-1.5" data-testid="doc-linked-issues">
                        {linkedIssues.map((issue) => (
                            <li key={issue.key} className="min-w-0">
                                <IssueEmbedCard issueKey={issue.key} preview={issue} />
                            </li>
                        ))}
                    </ul>
                )}
            </Section>

            <Section title={t('docs.info.backlinks')}>
                <div data-testid="doc-backlinks">
                    <LinkedPageList pages={backlinks} emptyText={t('docs.info.noBacklinks')} />
                </div>
            </Section>

            <Section title={t('docs.info.forwardLinks')}>
                <div data-testid="doc-forward-links">
                    <LinkedPageList pages={forwardLinks} emptyText={t('docs.info.noForwardLinks')} />
                </div>
            </Section>

            <p className="flex items-center gap-1 text-[10px] text-[var(--text-muted)]">
                <Link2 className="h-3 w-3" />
                {t('docs.info.linksHint')}
                <ArrowUpRight className="h-3 w-3" />
            </p>
        </div>
    );
}
