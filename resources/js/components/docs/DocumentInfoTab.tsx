import { isUntitled } from '@/lib/docsApi';
import { Link } from '@inertiajs/react';
import { ArrowUpRight, Link2, Plus, Save, Tag, Trash2, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { IssueEmbedCard } from '@/components/editor/extensions/IssueEmbedNode';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';
import type { DocIssuePreview, DocStats, LinkedPage, PageDto, PageLabelDto, PageProperties } from '@/types/docs';
import { getInitials } from '@/lib/utils';
import { DocPageIcon } from '@/components/icons/DocsIcons';

type CustomEntry = { id: string; key: string; value: string };

function propertiesToEntries(props: PageProperties | null | undefined): CustomEntry[] {
    const custom = props?.custom ?? {};
    return Object.entries(custom).map(([key, value], idx) => ({
        id: `prop-${idx}-${key}`,
        key,
        value: typeof value === 'string' ? value : String(value ?? ''),
    }));
}

function buildPropertiesPayload(summary: string, owner: string, entries: CustomEntry[]): PageProperties {
    const custom: Record<string, string> = {};
    for (const entry of entries) {
        const k = entry.key.trim().slice(0, 64);
        const v = entry.value.trim().slice(0, 500);
        if (k && v && Object.keys(custom).length < 20) {
            custom[k] = v;
        }
    }
    const payload: PageProperties = {};
    const trimmedSummary = summary.trim().slice(0, 1000);
    const trimmedOwner = owner.trim().slice(0, 160);
    if (trimmedSummary) payload.summary = trimmedSummary;
    if (trimmedOwner) payload.owner = trimmedOwner;
    if (Object.keys(custom).length > 0) payload.custom = custom;
    return payload;
}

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
                        <span className="w-4 text-center">{p.icon_emoji ?? <DocPageIcon className="size-4" />}</span>
                        <span className="min-w-0 flex-1 truncate">
                            {isUntitled(p.title) ? t('docs.untitled') : p.title}
                        </span>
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
    onUpdateProperties,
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
    onUpdateProperties?: (properties: PageProperties) => Promise<boolean>;
}) {
    const { t, locale } = useTranslation();
    const [labelOpen, setLabelOpen] = useState(false);
    const [labelQuery, setLabelQuery] = useState('');
    const [summaryDraft, setSummaryDraft] = useState(page.properties?.summary ?? '');
    const [ownerDraft, setOwnerDraft] = useState(page.properties?.owner ?? '');
    const [customEntries, setCustomEntries] = useState<CustomEntry[]>(() => propertiesToEntries(page.properties));
    const [savingProps, setSavingProps] = useState(false);

    useEffect(() => {
        setSummaryDraft(page.properties?.summary ?? '');
        setOwnerDraft(page.properties?.owner ?? '');
        setCustomEntries(propertiesToEntries(page.properties));
    }, [page.id, page.properties]);

    const currentNormalized = buildPropertiesPayload(
        page.properties?.summary ?? '',
        page.properties?.owner ?? '',
        propertiesToEntries(page.properties),
    );
    const draftNormalized = buildPropertiesPayload(summaryDraft, ownerDraft, customEntries);
    const propsDirty = JSON.stringify(currentNormalized) !== JSON.stringify(draftNormalized);

    const handleSaveProperties = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!onUpdateProperties || savingProps) return;
        setSavingProps(true);
        const ok = await onUpdateProperties(draftNormalized);
        setSavingProps(false);
        if (ok) {
            toast.success(t('docs.info.propertiesSaved'));
        } else {
            toast.error(t('docs.info.propertiesFailed'));
        }
    };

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

            <Section title={t('docs.info.properties')}>
                {canEdit && onUpdateProperties ? (
                    <form
                        onSubmit={(e) => void handleSaveProperties(e)}
                        className="space-y-2.5"
                        data-testid="doc-properties-form"
                    >
                        <div className="space-y-1">
                            <label
                                htmlFor="doc-prop-summary"
                                className="block text-[11px] font-medium text-[var(--text-secondary)]"
                            >
                                {t('docs.info.summary')}
                            </label>
                            <Textarea
                                id="doc-prop-summary"
                                value={summaryDraft}
                                maxLength={1000}
                                rows={2}
                                placeholder={t('docs.info.summaryPlaceholder')}
                                onChange={(e) => setSummaryDraft(e.target.value)}
                                className="min-h-[3.5rem] resize-y text-xs"
                                data-testid="doc-prop-summary"
                            />
                        </div>
                        <div className="space-y-1">
                            <label
                                htmlFor="doc-prop-owner"
                                className="block text-[11px] font-medium text-[var(--text-secondary)]"
                            >
                                {t('docs.info.ownerLabel')}
                            </label>
                            <Input
                                id="doc-prop-owner"
                                value={ownerDraft}
                                maxLength={160}
                                placeholder={t('docs.info.ownerPlaceholder')}
                                onChange={(e) => setOwnerDraft(e.target.value)}
                                className="h-7 text-xs"
                                data-testid="doc-prop-owner"
                            />
                        </div>
                        <div className="space-y-1.5">
                            <div className="flex items-center justify-between">
                                <span className="text-[11px] font-medium text-[var(--text-secondary)]">
                                    {t('docs.info.customProperties')}
                                </span>
                                {customEntries.length < 20 && (
                                    <button
                                        type="button"
                                        onClick={() =>
                                            setCustomEntries((prev) => [
                                                ...prev,
                                                { id: `new-${Date.now()}-${prev.length}`, key: '', value: '' },
                                            ])
                                        }
                                        data-testid="doc-prop-add"
                                        className="inline-flex cursor-pointer items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium text-[var(--accent-fg)] hover:bg-[var(--bg-hover)]"
                                    >
                                        <Plus className="h-3 w-3" />
                                        {t('docs.info.addProperty')}
                                    </button>
                                )}
                            </div>
                            {customEntries.map((entry, idx) => (
                                <div
                                    key={entry.id}
                                    className="flex items-center gap-1"
                                    data-testid={`doc-prop-row-${idx}`}
                                >
                                    <Input
                                        value={entry.key}
                                        maxLength={64}
                                        placeholder={t('docs.info.propertyKey')}
                                        aria-label={t('docs.info.propertyKey')}
                                        onChange={(e) => {
                                            const val = e.target.value;
                                            setCustomEntries((prev) =>
                                                prev.map((item) =>
                                                    item.id === entry.id ? { ...item, key: val } : item,
                                                ),
                                            );
                                        }}
                                        className="h-7 w-[42%] font-mono text-[11px]"
                                    />
                                    <Input
                                        value={entry.value}
                                        maxLength={500}
                                        placeholder={t('docs.info.propertyValue')}
                                        aria-label={t('docs.info.propertyValue')}
                                        onChange={(e) => {
                                            const val = e.target.value;
                                            setCustomEntries((prev) =>
                                                prev.map((item) =>
                                                    item.id === entry.id ? { ...item, value: val } : item,
                                                ),
                                            );
                                        }}
                                        className="h-7 flex-1 text-xs"
                                    />
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        className="h-7 w-7 shrink-0 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                        onClick={() =>
                                            setCustomEntries((prev) => prev.filter((item) => item.id !== entry.id))
                                        }
                                        aria-label={t('common.delete')}
                                    >
                                        <Trash2 className="h-3 w-3" />
                                    </Button>
                                </div>
                            ))}
                        </div>
                        {propsDirty && (
                            <Button
                                type="submit"
                                size="sm"
                                disabled={savingProps}
                                className="h-7 w-full gap-1.5 text-xs"
                                data-testid="doc-prop-save"
                            >
                                <Save className="h-3 w-3" />
                                {savingProps ? t('common.saving') : t('docs.info.saveProperties')}
                            </Button>
                        )}
                    </form>
                ) : (
                    <dl className="space-y-1.5 text-xs" data-testid="doc-properties-readonly">
                        {page.properties?.summary && (
                            <div className="space-y-0.5">
                                <dt className="text-[var(--text-muted)]">{t('docs.info.summary')}</dt>
                                <dd className="text-[var(--text-primary)]">{page.properties.summary}</dd>
                            </div>
                        )}
                        {page.properties?.owner && (
                            <div className="flex justify-between gap-2">
                                <dt className="text-[var(--text-muted)]">{t('docs.info.ownerLabel')}</dt>
                                <dd className="truncate font-medium text-[var(--text-primary)]">
                                    {page.properties.owner}
                                </dd>
                            </div>
                        )}
                        {Object.entries(page.properties?.custom ?? {}).map(([k, v]) => (
                            <div key={k} className="flex justify-between gap-2">
                                <dt className="truncate font-mono text-[11px] text-[var(--text-muted)]">{k}</dt>
                                <dd className="truncate text-[var(--text-secondary)]">{v}</dd>
                            </div>
                        ))}
                        {!page.properties?.summary &&
                            !page.properties?.owner &&
                            Object.keys(page.properties?.custom ?? {}).length === 0 && (
                                <p className="text-xs text-[var(--text-muted)]">—</p>
                            )}
                    </dl>
                )}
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
                                        {getInitials(u.name)}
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
