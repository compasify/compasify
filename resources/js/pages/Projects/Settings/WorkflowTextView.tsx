import { ArrowRight, Plus, Trash2 } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { StatusDto } from '@/types/issue';
import type { WorkflowStatusDto, WorkflowTransitionDto } from '@/types/board';

function statusPillClass(category: StatusDto['category']) {
    if (category === 'done') {
        return 'border-[#1F845A]/40 bg-[#DCFFF1] text-[#1F845A] dark:bg-[#164B35] dark:text-[#7EE2B8]';
    }
    if (category === 'in_progress') {
        return 'border-[#0C66E4]/40 bg-[#E9F2FF] text-[#0C66E4] dark:bg-[#09326C] dark:text-[#85B8FF]';
    }
    return 'border-[#626F86]/40 bg-[#F1F2F4] text-[#44546F] dark:bg-[#2C333A] dark:text-[#B6C2CF]';
}

export function WorkflowTextView({
    nodes,
    transitions,
    statuses,
    selectedTransIdx,
    canManage,
    onSelectTransition,
    onAddTransitionFrom,
    onSetInitial,
    onRemoveNode,
}: {
    nodes: WorkflowStatusDto[];
    transitions: WorkflowTransitionDto[];
    statuses: StatusDto[];
    selectedTransIdx: number | null;
    canManage: boolean;
    onSelectTransition: (idx: number) => void;
    onAddTransitionFrom: (fromStatusId: number) => void;
    onSetInitial: (statusId: number) => void;
    onRemoveNode: (statusId: number) => void;
}) {
    const { t } = useTranslation();

    const statusName = (id: number) => statuses.find((s) => s.id === id)?.name ?? `#${id}`;

    return (
        <div
            data-testid="workflow-text-view"
            className="overflow-x-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            <table className="w-full text-left text-xs">
                <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                    <tr>
                        <th className="px-4 py-3">{t('agile.workflows.textColStatus')}</th>
                        <th className="px-4 py-3">{t('agile.workflows.textColIncoming')}</th>
                        <th className="px-4 py-3">{t('agile.workflows.textColOutgoing')}</th>
                        {canManage && <th className="px-4 py-3 text-right">{t('common.actions')}</th>}
                    </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border-subtle)]">
                    {nodes.map((node) => {
                        const incoming = transitions
                            .map((tr, idx) => ({ tr, idx }))
                            .filter(({ tr }) => tr.to_status_id === node.status_id);

                        const outgoing = transitions
                            .map((tr, idx) => ({ tr, idx }))
                            .filter(
                                ({ tr }) =>
                                    tr.from_status_id === node.status_id ||
                                    (tr.from_status_id === null && tr.to_status_id !== node.status_id),
                            );

                        return (
                            <tr key={node.status_id} className="align-top hover:bg-[var(--bg-hover)]/35">
                                <td className="px-4 py-3">
                                    <div className="flex flex-wrap items-center gap-1.5">
                                        <span
                                            className={`inline-flex items-center rounded border px-2 py-0.5 text-[11px] font-bold uppercase tracking-wide ${statusPillClass(
                                                node.status.category,
                                            )}`}
                                        >
                                            {node.status.name}
                                        </span>
                                        {node.is_initial && (
                                            <Badge variant="outline" className="text-[10px]">
                                                {t('ui.initialBadge')}
                                            </Badge>
                                        )}
                                    </div>
                                    <p className="mt-1 font-mono text-[10px] text-[var(--text-muted)]">
                                        ID {node.status_id} · {node.status.category.replace('_', ' ')}
                                    </p>
                                </td>

                                <td className="px-4 py-3">
                                    <div className="flex flex-col gap-1.5">
                                        {node.is_initial && (
                                            <span className="inline-flex w-fit items-center gap-1 rounded bg-[var(--bg-subtle)] px-2 py-0.5 text-[11px] text-[var(--text-secondary)]">
                                                <strong>{t('agile.workflows.createTransition')}</strong>
                                                <span className="text-[var(--text-muted)]">
                                                    ({t('agile.workflows.fromStart')})
                                                </span>
                                            </span>
                                        )}
                                        {incoming.length === 0 && !node.is_initial && (
                                            <span className="text-[var(--text-muted)]">—</span>
                                        )}
                                        {incoming.map(({ tr, idx }) => {
                                            const active = selectedTransIdx === idx;
                                            return (
                                                <button
                                                    key={`in-${tr.id}-${idx}`}
                                                    type="button"
                                                    onClick={() => onSelectTransition(idx)}
                                                    className={`inline-flex w-fit cursor-pointer items-center gap-1.5 rounded border px-2 py-0.5 text-left text-[11px] transition-colors ${
                                                        active
                                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] font-semibold text-[var(--accent-fg)]'
                                                            : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:border-[var(--accent-primary)]'
                                                    }`}
                                                >
                                                    <span>
                                                        {tr.from_status_id === null
                                                            ? t('agile.workflows.anyStatusShort')
                                                            : statusName(tr.from_status_id)}
                                                    </span>
                                                    <ArrowRight className="size-3 shrink-0 opacity-60" />
                                                    <span className="font-medium text-[var(--text-primary)]">
                                                        {tr.name}
                                                    </span>
                                                </button>
                                            );
                                        })}
                                    </div>
                                </td>

                                <td className="px-4 py-3">
                                    {outgoing.length === 0 ? (
                                        <span className="text-[var(--text-muted)]">—</span>
                                    ) : (
                                        <div className="flex flex-col gap-1.5">
                                            {outgoing.map(({ tr, idx }) => {
                                                const active = selectedTransIdx === idx;
                                                const isGlobal = tr.from_status_id === null;
                                                return (
                                                    <button
                                                        key={`out-${tr.id}-${idx}`}
                                                        type="button"
                                                        onClick={() => onSelectTransition(idx)}
                                                        className={`inline-flex w-fit cursor-pointer items-center gap-1.5 rounded border px-2 py-0.5 text-left text-[11px] transition-colors ${
                                                            active
                                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] font-semibold text-[var(--accent-fg)]'
                                                                : 'border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:border-[var(--accent-primary)]'
                                                        }`}
                                                    >
                                                        {isGlobal && (
                                                            <Badge variant="outline" className="px-1 py-0 text-[9px]">
                                                                {t('agile.workflows.allBadge')}
                                                            </Badge>
                                                        )}
                                                        <span className="font-medium text-[var(--text-primary)]">
                                                            {tr.name}
                                                        </span>
                                                        <ArrowRight className="size-3 shrink-0 opacity-60" />
                                                        <span>{statusName(tr.to_status_id)}</span>
                                                    </button>
                                                );
                                            })}
                                        </div>
                                    )}
                                </td>

                                {canManage && (
                                    <td className="px-4 py-3 text-right">
                                        <div className="flex items-center justify-end gap-1">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="h-7 gap-1 px-2 text-[11px]"
                                                onClick={() => onAddTransitionFrom(node.status_id)}
                                            >
                                                <Plus className="size-3" />
                                                <span>{t('agile.workflows.addTransitionShort')}</span>
                                            </Button>
                                            {!node.is_initial && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-7 px-2 text-[11px]"
                                                    onClick={() => onSetInitial(node.status_id)}
                                                >
                                                    {t('agile.workflows.setInitial')}
                                                </Button>
                                            )}
                                            {nodes.length > 1 && (
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    className="size-7 text-[var(--danger-fg)]"
                                                    aria-label={t('common.remove')}
                                                    onClick={() => onRemoveNode(node.status_id)}
                                                >
                                                    <Trash2 className="size-3.5" />
                                                </Button>
                                            )}
                                        </div>
                                    </td>
                                )}
                            </tr>
                        );
                    })}
                </tbody>
            </table>
        </div>
    );
}
