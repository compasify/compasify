import { Head, Link, router } from '@inertiajs/react';
import { AlertTriangle, Calendar, ExternalLink } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { ApprovalOutcomeBadge } from '@/components/approvals/ApprovalSteps';
import { approvalTypeLabel, stepName } from '@/components/approvals/labels';
import { EmptyState } from '@/components/empty/EmptyState';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { isUntitled } from '@/lib/docsApi';
import { apiRequest } from '@/lib/http';
import { cn } from '@/lib/utils';
import type { ApprovalInboxItem, ApprovalInboxTab } from '@/types/approvals';

function InboxRow({ item, tab }: { item: ApprovalInboxItem; tab: ApprovalInboxTab }) {
    const { t, locale } = useTranslation();
    const fmtDate = (iso: string) =>
        new Date(iso).toLocaleDateString(locale === 'vi' ? 'vi-VN' : 'en-US', { dateStyle: 'medium' });
    const title = item.entity_type === 'page' && isUntitled(item.title) ? t('docs.untitled') : item.title;
    const step = item.step && stepName(item.step.name, t);

    return (
        <li className="px-4 py-3 hover:bg-[var(--bg-hover)]/60" data-testid={`approval-inbox-${item.id}`}>
            <div className="flex flex-wrap items-center gap-2">
                <Link
                    href={item.url}
                    className="min-w-0 rounded text-sm font-medium wrap-anywhere text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none max-sm:py-2"
                >
                    {title}
                </Link>
                <Badge variant="outline">{approvalTypeLabel(item.entity_type, t)}</Badge>
                {tab === 'done' && <ApprovalOutcomeBadge outcome={item.status} />}
                {item.due_at && item.status === 'pending' && (
                    <Badge variant={item.overdue ? 'warning' : 'default'}>
                        {item.overdue ? <AlertTriangle className="h-3 w-3" /> : <Calendar className="h-3 w-3" />}
                        {item.overdue
                            ? t('approvalInbox.overdue', { date: fmtDate(item.due_at) })
                            : t('approvalInbox.due', { date: fmtDate(item.due_at) })}
                    </Badge>
                )}
            </div>
            <p className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-[var(--text-muted)]">
                <span>
                    {t('approvalInbox.sentBy', {
                        name: item.requested_by?.name ?? t('approvalReview.someone'),
                        date: fmtDate(item.created_at),
                    })}
                </span>
                {item.step && item.step.total > 1 && (
                    <span>
                        {'· '}
                        {t('approvalInbox.stepOf', { number: item.step.number, total: item.step.total })}
                        {/^Step \d+$/.test(item.step.name) ? '' : `: ${step}`}
                    </span>
                )}
                {item.item_url && (
                    <Link
                        href={item.item_url}
                        className="inline-flex items-center gap-1 rounded text-[var(--accent-fg)] hover:underline focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none max-sm:py-2"
                    >
                        <ExternalLink className="h-3 w-3" />
                        {t('approvalInbox.openItem')}
                    </Link>
                )}
            </p>
        </li>
    );
}

export default function ApprovalInbox({
    tab,
    items,
    nextCursor,
}: {
    tab: ApprovalInboxTab;
    items: ApprovalInboxItem[];
    nextCursor: number | null;
}) {
    const { t } = useTranslation();
    const [more, setMore] = useState<ApprovalInboxItem[]>([]);
    const [cursor, setCursor] = useState(nextCursor);
    const [loading, setLoading] = useState(false);

    useEffect(() => {
        setMore([]);
        setCursor(nextCursor);
    }, [items, nextCursor]);

    const tabs: { key: ApprovalInboxTab; label: string }[] = [
        { key: 'waiting', label: t('approvalInbox.tabWaiting') },
        { key: 'sent', label: t('approvalInbox.tabSent') },
        { key: 'done', label: t('approvalInbox.tabDone') },
    ];
    const empty = {
        waiting: [t('approvalInbox.emptyWaiting'), t('approvalInbox.emptyWaitingDesc')],
        sent: [t('approvalInbox.emptySent'), t('approvalInbox.emptySentDesc')],
        done: [t('approvalInbox.emptyDone'), t('approvalInbox.emptyDoneDesc')],
    }[tab];

    const loadMore = async () => {
        if (loading || cursor === null) return;
        setLoading(true);
        const res = await apiRequest<{ items: ApprovalInboxItem[]; next_cursor: number | null }>(
            `/approvals/inbox?tab=${tab}&cursor=${cursor}`,
            { fallbackError: t('errors.serverErrorTitle') },
        );
        setLoading(false);
        if (res.ok && res.data) {
            const { items: next, next_cursor } = res.data;
            setMore((prev) => [...prev, ...next]);
            setCursor(next_cursor);
        } else {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
        }
    };

    const shown = [...items, ...more];
    return (
        <AppShell>
            <Head title={t('approvalInbox.title')} />
            <div className="min-w-0 space-y-4" data-testid="approval-inbox-page">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('approvalInbox.title')}</h1>
                    <p className="mt-1 text-sm text-[var(--text-muted)]">{t('approvalInbox.subtitle')}</p>
                </div>
                <nav
                    aria-label={t('approvalInbox.title')}
                    className="inline-flex max-w-full gap-1 overflow-x-auto rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-1"
                >
                    {tabs.map(({ key, label }) => (
                        <button
                            key={key}
                            type="button"
                            aria-current={tab === key ? 'page' : undefined}
                            onClick={() =>
                                router.get('/approvals/inbox', key === 'waiting' ? {} : { tab: key }, {
                                    preserveScroll: true,
                                })
                            }
                            className={cn(
                                'shrink-0 cursor-pointer rounded px-3 py-1.5 text-[13px] font-medium focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none max-sm:min-h-11',
                                tab === key
                                    ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]',
                            )}
                            data-testid={`approval-inbox-tab-${key}`}
                        >
                            {label}
                        </button>
                    ))}
                </nav>
                {shown.length === 0 && cursor === null ? (
                    <EmptyState variant="generic" title={empty[0]} description={empty[1]} />
                ) : (
                    <Card className="overflow-hidden">
                        <ul className="divide-y divide-[var(--border-subtle)]">
                            {shown.map((item) => (
                                <InboxRow key={item.id} item={item} tab={tab} />
                            ))}
                        </ul>
                    </Card>
                )}
                {cursor !== null && (
                    <div className="flex justify-center">
                        <Button
                            type="button"
                            variant="outline"
                            className="max-sm:h-11"
                            disabled={loading}
                            onClick={() => void loadMore()}
                            data-testid="approval-inbox-more"
                        >
                            {loading ? t('common.loading') : t('approvalInbox.showMore')}
                        </Button>
                    </div>
                )}
            </div>
        </AppShell>
    );
}
