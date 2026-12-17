import { Link, router } from '@inertiajs/react';
import { ExternalLink, Globe, Link2, Plus, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { delayLabel } from '@/lib/views/scheduling';
import type { IssueLinkDto, IssueLinkType, IssueWebLinkDto } from '@/types/issue';

function isHttpUrl(raw: string): boolean {
    const trimmed = raw.trim();
    if (!trimmed) return false;
    try {
        const parsed = new URL(trimmed);
        return (parsed.protocol === 'http:' || parsed.protocol === 'https:') && Boolean(parsed.hostname);
    } catch {
        return false;
    }
}

function hostnameOf(raw: string): string {
    try {
        return new URL(raw).hostname;
    } catch {
        return raw;
    }
}

export function IssueLinksPanel({
    issueId,
    links,
    webLinks = [],
    canLink,
    defaultAdding = null,
    defaultAddingNonce = 0,
    onUpdated,
    onSelectIssue,
}: {
    issueId: number;
    links: IssueLinkDto[];
    webLinks?: IssueWebLinkDto[];
    canLink: boolean;
    defaultAdding?: 'issue' | 'web' | null;
    defaultAddingNonce?: number;
    onUpdated?: () => void;
    onSelectIssue?: (target: { id: number; fullUrl: string }) => void;
}) {
    const { t } = useTranslation();
    const [addingMode, setAddingMode] = useState<'issue' | 'web' | null>(defaultAdding);
    const [linkType, setLinkType] = useState<IssueLinkType>('blocks');
    const [targetKey, setTargetKey] = useState('');
    const [webUrl, setWebUrl] = useState('');
    const [webTitle, setWebTitle] = useState('');
    const [webError, setWebError] = useState('');

    useEffect(() => {
        if (defaultAdding) {
            setWebError('');
            setAddingMode(defaultAdding);
        }
    }, [defaultAdding, defaultAddingNonce, issueId]);

    const submitLink = (e: React.FormEvent) => {
        e.preventDefault();
        if (!targetKey.trim()) return;
        router.post(
            `/issues/${issueId}/links`,
            { link_type: linkType, target_key: targetKey.trim().toUpperCase() },
            {
                preserveState: true,
                preserveScroll: true,
                onSuccess: () => {
                    setTargetKey('');
                    setAddingMode(null);
                    onUpdated?.();
                },
            },
        );
    };

    const deleteLink = (linkId: number) => {
        router.delete(`/issues/${issueId}/links/${linkId}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onUpdated,
        });
    };

    const submitWebLink = (e: React.FormEvent) => {
        e.preventDefault();
        const trimmedUrl = webUrl.trim();
        if (!isHttpUrl(trimmedUrl)) {
            setWebError(t('issues.webLinkInvalidUrl'));
            return;
        }
        setWebError('');
        router.post(
            `/issues/${issueId}/web-links`,
            { url: trimmedUrl, title: webTitle.trim() || undefined },
            {
                preserveState: true,
                preserveScroll: true,
                onSuccess: () => {
                    setWebUrl('');
                    setWebTitle('');
                    setWebError('');
                    setAddingMode(null);
                    onUpdated?.();
                },
                onError: (errors) => {
                    setWebError(Object.values(errors).join(' ') || t('issues.webLinkFailed'));
                },
            },
        );
    };

    const deleteWebLink = (webLinkId: number) => {
        router.delete(`/issues/${issueId}/web-links/${webLinkId}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onUpdated,
        });
    };

    const safeWebLinks = webLinks.filter((wl) => isHttpUrl(wl.url));
    const totalCount = links.length + safeWebLinks.length;

    return (
        <div className="space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-1.5">
                <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    <Link2 className="h-3.5 w-3.5" />
                    <span>
                        {t('issues.linkedIssues')} ({totalCount})
                    </span>
                </h3>
                {canLink && (
                    <div className="flex items-center gap-1">
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => setAddingMode((m) => (m === 'issue' ? null : 'issue'))}
                            data-testid="add-link-toggle"
                            className="h-7 gap-1 text-xs"
                        >
                            <Plus className="h-3.5 w-3.5" />
                            <span>{t('issues.addLink')}</span>
                        </Button>
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => {
                                setWebError('');
                                setAddingMode((m) => (m === 'web' ? null : 'web'));
                            }}
                            data-testid="add-web-link-toggle"
                            className="h-7 gap-1 text-xs"
                        >
                            <Globe className="h-3.5 w-3.5" />
                            <span>{t('issues.addWebLink')}</span>
                        </Button>
                    </div>
                )}
            </div>

            {addingMode === 'issue' && (
                <form
                    onSubmit={submitLink}
                    className="flex flex-wrap items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5"
                >
                    <Select value={linkType} onValueChange={(v) => setLinkType(v as IssueLinkType)}>
                        <SelectTrigger className="h-8 w-36 text-xs">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="blocks">{t('issues.linkTypes.blocks')}</SelectItem>
                            <SelectItem value="clones">{t('issues.linkTypes.clones')}</SelectItem>
                            <SelectItem value="duplicates">{t('issues.linkTypes.duplicates')}</SelectItem>
                            <SelectItem value="relates_to">{t('issues.linkTypes.relates_to')}</SelectItem>
                            <SelectItem value="causes">{t('issues.linkTypes.causes')}</SelectItem>
                        </SelectContent>
                    </Select>
                    <Input
                        value={targetKey}
                        onChange={(e) => setTargetKey(e.target.value.toUpperCase())}
                        placeholder="ORION-2"
                        className="h-8 w-36 text-xs font-mono"
                        data-testid="link-target-key-input"
                        required
                    />
                    <Button type="submit" size="sm" className="h-8 text-xs" data-testid="link-submit-btn">
                        {t('common.add')}
                    </Button>
                </form>
            )}

            {addingMode === 'web' && (
                <form
                    onSubmit={submitWebLink}
                    className="space-y-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5"
                >
                    <div className="flex flex-wrap items-center gap-2">
                        <Input
                            type="url"
                            value={webUrl}
                            onChange={(e) => setWebUrl(e.target.value)}
                            placeholder="https://example.com/spec"
                            aria-label={t('issues.webLinkUrlLabel')}
                            className="h-8 min-w-[200px] flex-1 text-xs"
                            data-testid="web-link-url-input"
                            required
                        />
                        <Input
                            value={webTitle}
                            onChange={(e) => setWebTitle(e.target.value)}
                            placeholder={t('issues.webLinkTitlePlaceholder')}
                            aria-label={t('issues.webLinkTitleLabel')}
                            className="h-8 min-w-[160px] flex-1 text-xs"
                            data-testid="web-link-title-input"
                            maxLength={255}
                        />
                        <Button type="submit" size="sm" className="h-8 text-xs" data-testid="web-link-submit-btn">
                            {t('common.add')}
                        </Button>
                    </div>
                    {webError && (
                        <p role="alert" className="text-[11px] text-[var(--danger-fg)]">
                            {webError}
                        </p>
                    )}
                </form>
            )}

            {safeWebLinks.length > 0 && (
                <div
                    className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]"
                    data-testid="issue-web-links-list"
                >
                    {safeWebLinks.map((wl) => (
                        <div key={wl.id} className="flex items-center justify-between gap-2 px-3 py-2 text-xs">
                            <a
                                href={wl.url}
                                target="_blank"
                                rel="noopener noreferrer"
                                className="flex min-w-0 items-center gap-2 text-[var(--accent-fg)] hover:underline"
                            >
                                <Globe className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                <span className="truncate font-medium">{wl.title}</span>
                                <span className="hidden shrink-0 text-[11px] text-[var(--text-muted)] sm:inline">
                                    {hostnameOf(wl.url)}
                                </span>
                                <ExternalLink className="h-3 w-3 shrink-0" />
                            </a>
                            {canLink && (
                                <button
                                    type="button"
                                    aria-label={t('common.delete')}
                                    data-testid={`delete-web-link-${wl.id}`}
                                    onClick={() => deleteWebLink(wl.id)}
                                    className="shrink-0 cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                >
                                    <Trash2 className="h-3.5 w-3.5" />
                                </button>
                            )}
                        </div>
                    ))}
                </div>
            )}

            {links.length > 0 && (
                <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]">
                    {links.map((link) => (
                        <div key={link.id} className="flex items-center justify-between gap-2 px-3 py-2 text-xs">
                            <div className="flex items-center gap-2 min-w-0">
                                <span className="text-[var(--text-muted)] shrink-0">
                                    {link.label} {delayLabel(link.delay_days)}
                                </span>
                                <Link
                                    href={`/browse/${link.related_issue.key}`}
                                    onClick={(event) => {
                                        if (
                                            !onSelectIssue ||
                                            event.button !== 0 ||
                                            event.metaKey ||
                                            event.ctrlKey ||
                                            event.shiftKey ||
                                            event.altKey
                                        ) {
                                            return;
                                        }
                                        event.preventDefault();
                                        onSelectIssue({
                                            id: link.related_issue.id,
                                            fullUrl: `/browse/${link.related_issue.key}`,
                                        });
                                    }}
                                    className="font-mono font-semibold text-[var(--accent-fg)] hover:underline shrink-0"
                                >
                                    {link.related_issue.key}
                                </Link>
                                <span className="truncate text-[var(--text-primary)]">
                                    {link.related_issue.summary}
                                </span>
                            </div>
                            <div className="flex items-center gap-2 shrink-0">
                                <Badge variant="outline" className="text-[10px]">
                                    {link.related_issue.status.name}
                                </Badge>
                                {canLink && (
                                    <button
                                        type="button"
                                        onClick={() => deleteLink(link.id)}
                                        className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                    >
                                        <Trash2 className="h-3.5 w-3.5" />
                                    </button>
                                )}
                            </div>
                        </div>
                    ))}
                </div>
            )}
        </div>
    );
}
