import { Link } from '@inertiajs/react';
import { GitPullRequest } from 'lucide-react';
import { useEffect, useState } from 'react';
import { formatShortDate } from '@/components/boards/boardView';
import { externalDevelopmentUrl } from '@/components/issues/development-links';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import type { OpenMergeRequestDto } from '@/types/enterprise-integrations';

interface ReviewRequestsDto {
    has_repositories: boolean;
    account_linked: boolean;
    merge_requests: Array<OpenMergeRequestDto & { issue_keys: string[] }>;
}

/** Merge requests waiting for the person's review. Stays hidden when none of their projects has a repository. */
export function ReviewRequestsCard({ organizationId }: { organizationId: number }) {
    const { t, locale } = useTranslation();
    const [data, setData] = useState<ReviewRequestsDto | null>(null);
    const [failed, setFailed] = useState(false);

    useEffect(() => {
        let gone = false;
        setData(null);
        setFailed(false);
        void apiRequest<ReviewRequestsDto>('/merge-requests/review-requests').then((res) => {
            if (gone) return;
            if (res.ok && res.data) setData(res.data);
            else setFailed(true);
        });
        return () => {
            gone = true;
        };
    }, [organizationId]);

    if (!failed && !data?.has_repositories) return null;
    const mergeRequests = data?.merge_requests ?? [];

    return (
        <Card data-testid="your-work-reviews">
            <CardHeader>
                <CardTitle className="flex items-center gap-2 text-base">
                    {t('yourWork.reviews.title')}
                    {mergeRequests.length > 0 && <Badge variant="primary">{mergeRequests.length}</Badge>}
                </CardTitle>
                <CardDescription className="text-xs">{t('yourWork.reviews.hint')}</CardDescription>
            </CardHeader>
            <CardContent>
                {mergeRequests.length === 0 ? (
                    <p className="py-4 text-sm text-[var(--text-muted)]">
                        {failed
                            ? t('yourWork.reviews.failed')
                            : data?.account_linked
                              ? t('yourWork.reviews.empty')
                              : t('yourWork.reviews.notLinked')}
                    </p>
                ) : (
                    mergeRequests.map((mr) => (
                        <div
                            key={mr.id}
                            data-testid={`review-request-${mr.id}`}
                            className="-mx-2 flex items-center gap-2 rounded-md px-2 py-2 text-sm hover:bg-[var(--bg-surface)]"
                        >
                            <GitPullRequest className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                            <a
                                href={externalDevelopmentUrl(mr.url)}
                                target="_blank"
                                rel="noreferrer"
                                className="min-w-0 flex-1 hover:underline"
                            >
                                <span className="block truncate font-medium">{mr.title}</span>
                                <span className="block truncate text-xs text-[var(--text-muted)]">
                                    {[
                                        `${mr.repo_name}!${mr.iid}`,
                                        mr.author_username && `@${mr.author_username}`,
                                        formatShortDate(mr.last_activity_at, locale),
                                    ]
                                        .filter(Boolean)
                                        .join(' · ')}
                                </span>
                            </a>
                            {mr.draft && (
                                <Badge variant="outline">{t('projects.developmentPage.unlinked.draft')}</Badge>
                            )}
                            {mr.issue_keys.slice(0, 2).map((key) => (
                                <Link
                                    key={key}
                                    href={`/browse/${key}`}
                                    className="shrink-0 rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)] hover:underline"
                                >
                                    {key}
                                </Link>
                            ))}
                            {mr.issue_keys.length > 2 && (
                                <span className="shrink-0 text-xs text-[var(--text-muted)]">
                                    +{mr.issue_keys.length - 2}
                                </span>
                            )}
                        </div>
                    ))
                )}
            </CardContent>
        </Card>
    );
}
