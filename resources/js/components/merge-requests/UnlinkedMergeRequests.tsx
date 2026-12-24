import { router } from '@inertiajs/react';
import { GitPullRequest } from 'lucide-react';
import { useState } from 'react';
import { formatShortDate } from '@/components/boards/boardView';
import { externalDevelopmentUrl } from '@/components/issues/development-links';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import type { OpenMergeRequestDto } from '@/types/enterprise-integrations';

function UnlinkedRow({ mr, projectKey }: { mr: OpenMergeRequestDto; projectKey: string }) {
    const { t, locale } = useTranslation();
    const [linking, setLinking] = useState(false);
    const [issueKey, setIssueKey] = useState(`${projectKey}-`);
    const [saving, setSaving] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const link = async (event: React.FormEvent) => {
        event.preventDefault();
        const key = issueKey.trim().replace(/^#/, '').toUpperCase();
        if (!/^[A-Z][A-Z0-9_]*-\d+$/.test(key)) {
            setError(t('projects.developmentPage.unlinked.invalidKey', { key: projectKey }));
            return;
        }
        setSaving(true);
        setError(null);
        const found = await apiRequest<{ id: number }>(`/issues/preview/${key}`);
        const res = found.data?.id
            ? await apiRequest(`/issues/${found.data.id}/dev-links`, { method: 'POST', body: { url: mr.url } })
            : found;
        setSaving(false);
        if (res.ok && res !== found) {
            router.reload();
            return;
        }
        setError(
            res.status === 404 || res.status === 403
                ? t('projects.developmentPage.unlinked.issueUnavailable', { key })
                : res.error,
        );
    };

    return (
        <li data-testid={`unlinked-mr-${mr.id}`} className="space-y-2 py-2.5">
            <div className="flex flex-wrap items-center gap-2 text-sm">
                <GitPullRequest className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                <a
                    href={externalDevelopmentUrl(mr.url)}
                    target="_blank"
                    rel="noreferrer"
                    className="min-w-0 flex-1 basis-48 hover:underline"
                >
                    <span className="block truncate font-medium">{mr.title}</span>
                    <span className="block truncate text-xs text-[var(--text-muted)]">
                        {[
                            `${mr.repo_name}!${mr.iid}`,
                            mr.source_branch,
                            mr.author_username && `@${mr.author_username}`,
                            formatShortDate(mr.last_activity_at, locale),
                        ]
                            .filter(Boolean)
                            .join(' · ')}
                    </span>
                </a>
                {mr.draft && <Badge variant="outline">{t('projects.developmentPage.unlinked.draft')}</Badge>}
                {!linking && (
                    <Button type="button" size="sm" variant="outline" onClick={() => setLinking(true)}>
                        {t('projects.developmentPage.unlinked.link')}
                    </Button>
                )}
            </div>
            {linking && (
                <form
                    onSubmit={link}
                    onKeyDown={(event) => event.key === 'Escape' && setLinking(false)}
                    className="flex flex-wrap items-center gap-2 pl-6"
                >
                    <input
                        autoFocus
                        value={issueKey}
                        onChange={(event) => setIssueKey(event.target.value)}
                        aria-label={t('projects.developmentPage.unlinked.keyLabel')}
                        aria-invalid={error !== null}
                        className="h-8 w-40 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] px-2 font-mono text-[13px] text-[var(--text-primary)] focus:border-[var(--focus-ring)] focus:outline-none focus:ring-1 focus:ring-[var(--focus-ring)]"
                    />
                    <Button type="submit" size="sm" disabled={saving}>
                        {t('projects.developmentPage.unlinked.link')}
                    </Button>
                    <Button type="button" size="sm" variant="ghost" onClick={() => setLinking(false)}>
                        {t('common.cancel')}
                    </Button>
                    {error && (
                        <p role="alert" className="w-full text-xs text-[var(--danger-fg)]">
                            {error}
                        </p>
                    )}
                </form>
            )}
        </li>
    );
}

/** Open merge requests that no issue is linked to, so work outside the plan can be seen and attached. */
export function UnlinkedMergeRequests({
    mergeRequests,
    projectKey,
}: {
    mergeRequests: OpenMergeRequestDto[];
    projectKey: string;
}) {
    const { t } = useTranslation();
    if (mergeRequests.length === 0) return null;

    return (
        <Card data-testid="unlinked-merge-requests">
            <CardHeader className="pb-2">
                <CardTitle className="flex items-center gap-2 text-sm font-semibold">
                    {t('projects.developmentPage.unlinked.title')}
                    <Badge variant="warning">{mergeRequests.length}</Badge>
                </CardTitle>
                <CardDescription className="text-xs">
                    {t('projects.developmentPage.unlinked.hint', { key: projectKey })}
                </CardDescription>
            </CardHeader>
            <CardContent>
                <ul className="divide-y divide-[var(--border-subtle)]">
                    {mergeRequests.map((mr) => (
                        <UnlinkedRow key={mr.id} mr={mr} projectKey={projectKey} />
                    ))}
                </ul>
            </CardContent>
        </Card>
    );
}
