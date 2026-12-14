import { Link, router } from '@inertiajs/react';
import { Link2, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { delayLabel } from '@/lib/views/scheduling';
import type { IssueLinkDto, IssueLinkType } from '@/types/issue';

export function IssueLinksPanel({
    issueId,
    links,
    canLink,
}: {
    issueId: number;
    links: IssueLinkDto[];
    canLink: boolean;
}) {
    const { t } = useTranslation();
    const [adding, setAdding] = useState(false);
    const [linkType, setLinkType] = useState<IssueLinkType>('blocks');
    const [targetKey, setTargetKey] = useState('');

    const submitLink = (e: React.FormEvent) => {
        e.preventDefault();
        if (!targetKey.trim()) return;
        router.post(
            `/issues/${issueId}/links`,
            { link_type: linkType, target_key: targetKey.trim().toUpperCase() },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setTargetKey('');
                    setAdding(false);
                },
            },
        );
    };

    const deleteLink = (linkId: number) => {
        router.delete(`/issues/${issueId}/links/${linkId}`, { preserveScroll: true });
    };

    return (
        <div className="space-y-2.5">
            <div className="flex items-center justify-between">
                <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    <Link2 className="h-3.5 w-3.5" />
                    <span>
                        {t('issues.linkedIssues')} ({links.length})
                    </span>
                </h3>
                {canLink && (
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        onClick={() => setAdding((a) => !a)}
                        data-testid="add-link-toggle"
                        className="h-7 gap-1 text-xs"
                    >
                        <Plus className="h-3.5 w-3.5" />
                        <span>{t('issues.addLink')}</span>
                    </Button>
                )}
            </div>

            {adding && (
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
