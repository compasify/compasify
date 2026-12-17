import { Link, router } from '@inertiajs/react';
import { Check, Link2, Pencil, Plus, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { formatDependencyLabel } from '@/lib/views/scheduling';
import type { DependencyKind, IssueLinkDto, IssueLinkType, LagUnit, TimeBasis } from '@/types/issue';

const isScheduleLinkType = (t: IssueLinkType) => t === 'blocks' || t === 'precedes';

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
    const [depType, setDepType] = useState<DependencyKind>('fs');
    const [lagValue, setLagValue] = useState('0');
    const [lagUnit, setLagUnit] = useState<LagUnit>('day');
    const [lagBasis, setLagBasis] = useState<TimeBasis>('working');

    const [editingId, setEditingId] = useState<number | null>(null);
    const [editDepType, setEditDepType] = useState<DependencyKind>('fs');
    const [editLagValue, setEditLagValue] = useState('0');
    const [editLagUnit, setEditLagUnit] = useState<LagUnit>('day');
    const [editLagBasis, setEditLagBasis] = useState<TimeBasis>('working');

    const submitLink = (e: React.FormEvent) => {
        e.preventDefault();
        if (!targetKey.trim()) return;
        const payload: Record<string, string | number> = {
            link_type: linkType,
            target_key: targetKey.trim().toUpperCase(),
        };
        if (isScheduleLinkType(linkType)) {
            payload.dependency_type = depType;
            payload.lag_value = Number(lagValue) || 0;
            payload.lag_unit = lagUnit;
            payload.lag_basis = lagBasis;
        }
        router.post(`/issues/${issueId}/links`, payload, {
            preserveScroll: true,
            onSuccess: () => {
                setTargetKey('');
                setDepType('fs');
                setLagValue('0');
                setLagUnit('day');
                setLagBasis('working');
                setAdding(false);
            },
        });
    };

    const startEdit = (link: IssueLinkDto) => {
        setEditingId(link.id);
        setEditDepType(link.dependency_type ?? 'fs');
        setEditLagValue(String(link.lag_value ?? link.delay_days ?? 0));
        setEditLagUnit(link.lag_unit ?? 'day');
        setEditLagBasis(link.lag_basis ?? 'working');
    };

    const saveEdit = (linkId: number) => {
        router.patch(
            `/issues/${issueId}/links/${linkId}`,
            {
                dependency_type: editDepType,
                lag_value: Number(editLagValue) || 0,
                lag_unit: editLagUnit,
                lag_basis: editLagBasis,
            },
            {
                preserveScroll: true,
                onSuccess: () => setEditingId(null),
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
                            <SelectItem value="precedes">{t('issues.linkTypes.precedes')}</SelectItem>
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
                        className="h-8 w-32 text-xs font-mono"
                        data-testid="link-target-key-input"
                        required
                    />
                    {isScheduleLinkType(linkType) && (
                        <>
                            <Select value={depType} onValueChange={(v) => setDepType(v as DependencyKind)}>
                                <SelectTrigger className="h-8 w-20 text-xs" aria-label={t('planning.dependencyType')}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="fs">FS</SelectItem>
                                    <SelectItem value="ss">SS</SelectItem>
                                    <SelectItem value="ff">FF</SelectItem>
                                    <SelectItem value="sf">SF</SelectItem>
                                </SelectContent>
                            </Select>
                            <Input
                                type="number"
                                step="any"
                                value={lagValue}
                                onChange={(e) => setLagValue(e.target.value)}
                                className="h-8 w-20 text-xs font-mono"
                                aria-label={t('planning.lagValue')}
                                placeholder="0"
                            />
                            <Select value={lagUnit} onValueChange={(v) => setLagUnit(v as LagUnit)}>
                                <SelectTrigger className="h-8 w-24 text-xs" aria-label={t('planning.lagUnit')}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="day">d</SelectItem>
                                    <SelectItem value="hour">h</SelectItem>
                                    <SelectItem value="minute">m</SelectItem>
                                    <SelectItem value="week">w</SelectItem>
                                    <SelectItem value="percent">%</SelectItem>
                                </SelectContent>
                            </Select>
                            <Select value={lagBasis} onValueChange={(v) => setLagBasis(v as TimeBasis)}>
                                <SelectTrigger className="h-8 w-28 text-xs" aria-label={t('planning.lagBasis')}>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="working">{t('planning.basisWorking')}</SelectItem>
                                    <SelectItem value="elapsed">{t('planning.basisElapsed')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </>
                    )}
                    <Button type="submit" size="sm" className="h-8 text-xs" data-testid="link-submit-btn">
                        {t('common.add')}
                    </Button>
                </form>
            )}

            {links.length > 0 && (
                <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]">
                    {links.map((link) => {
                        const depBadge = isScheduleLinkType(link.link_type) ? formatDependencyLabel(link) : '';
                        const isEditing = editingId === link.id;
                        return (
                            <div key={link.id} className="space-y-2 px-3 py-2 text-xs">
                                <div className="flex items-center justify-between gap-2">
                                    <div className="flex min-w-0 items-center gap-2">
                                        <span className="shrink-0 text-[var(--text-muted)]">{link.label}</span>
                                        {depBadge && (
                                            <Badge variant="outline" className="shrink-0 font-mono text-[10px]">
                                                {depBadge}
                                            </Badge>
                                        )}
                                        <Link
                                            href={`/browse/${link.related_issue.key}`}
                                            className="shrink-0 font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                        >
                                            {link.related_issue.key}
                                        </Link>
                                        <span className="truncate text-[var(--text-primary)]">
                                            {link.related_issue.summary}
                                        </span>
                                    </div>
                                    <div className="flex shrink-0 items-center gap-2">
                                        <Badge variant="outline" className="text-[10px]">
                                            {link.related_issue.status.name}
                                        </Badge>
                                        {canLink && isScheduleLinkType(link.link_type) && !isEditing && (
                                            <button
                                                type="button"
                                                onClick={() => startEdit(link)}
                                                className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--accent-fg)]"
                                                aria-label={t('common.edit')}
                                            >
                                                <Pencil className="h-3.5 w-3.5" />
                                            </button>
                                        )}
                                        {canLink && (
                                            <button
                                                type="button"
                                                onClick={() => deleteLink(link.id)}
                                                className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                aria-label={t('common.delete')}
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </button>
                                        )}
                                    </div>
                                </div>
                                {isEditing && (
                                    <div className="flex flex-wrap items-center gap-1.5 rounded bg-[var(--bg-surface)] p-2">
                                        <Select
                                            value={editDepType}
                                            onValueChange={(v) => setEditDepType(v as DependencyKind)}
                                        >
                                            <SelectTrigger className="h-7 w-20 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="fs">FS</SelectItem>
                                                <SelectItem value="ss">SS</SelectItem>
                                                <SelectItem value="ff">FF</SelectItem>
                                                <SelectItem value="sf">SF</SelectItem>
                                            </SelectContent>
                                        </Select>
                                        <Input
                                            type="number"
                                            step="any"
                                            value={editLagValue}
                                            onChange={(e) => setEditLagValue(e.target.value)}
                                            className="h-7 w-20 font-mono text-xs"
                                        />
                                        <Select value={editLagUnit} onValueChange={(v) => setEditLagUnit(v as LagUnit)}>
                                            <SelectTrigger className="h-7 w-20 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="day">d</SelectItem>
                                                <SelectItem value="hour">h</SelectItem>
                                                <SelectItem value="minute">m</SelectItem>
                                                <SelectItem value="week">w</SelectItem>
                                                <SelectItem value="percent">%</SelectItem>
                                            </SelectContent>
                                        </Select>
                                        <Select
                                            value={editLagBasis}
                                            onValueChange={(v) => setEditLagBasis(v as TimeBasis)}
                                        >
                                            <SelectTrigger className="h-7 w-28 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="working">{t('planning.basisWorking')}</SelectItem>
                                                <SelectItem value="elapsed">{t('planning.basisElapsed')}</SelectItem>
                                            </SelectContent>
                                        </Select>
                                        <Button
                                            type="button"
                                            size="sm"
                                            className="h-7 px-2 text-xs"
                                            onClick={() => saveEdit(link.id)}
                                        >
                                            <Check className="h-3.5 w-3.5" />
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            className="h-7 px-2 text-xs"
                                            onClick={() => setEditingId(null)}
                                        >
                                            <X className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                )}
                            </div>
                        );
                    })}
                </div>
            )}
        </div>
    );
}
