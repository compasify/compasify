import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { useState } from 'react';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import type { StatusBadgeColor } from '@/types/docs';

export const STATUS_BADGE_COLORS: StatusBadgeColor[] = ['neutral', 'blue', 'green', 'yellow', 'red', 'purple'];

export function normalizeBadgeColor(raw: unknown): StatusBadgeColor {
    return STATUS_BADGE_COLORS.includes(raw as StatusBadgeColor) ? (raw as StatusBadgeColor) : 'neutral';
}

const COLOR_CLASSES: Record<StatusBadgeColor, string> = {
    neutral: 'border-[var(--border-default)] bg-[var(--bg-subtle)] text-[var(--text-secondary)]',
    blue: 'border-blue-500/30 bg-[var(--info-bg)] text-[var(--info-fg)]',
    green: 'border-emerald-500/30 bg-[var(--success-bg)] text-[var(--success-fg)]',
    yellow: 'border-amber-500/35 bg-[var(--warning-bg)] text-[var(--warning-fg)]',
    red: 'border-red-500/30 bg-[var(--danger-bg)] text-[var(--danger-fg)]',
    purple: 'border-purple-500/30 bg-[#EAE6FF] text-[#403294] dark:bg-[#2E254D] dark:text-[#C0B6F2]',
};

const SWATCH_CLASSES: Record<StatusBadgeColor, string> = {
    neutral: 'bg-[var(--text-muted)]',
    blue: 'bg-[#0C66E4] dark:bg-[#579DFF]',
    green: 'bg-[#1F845A] dark:bg-[#4BCE97]',
    yellow: 'bg-[#E2B203] dark:bg-[#F5CD47]',
    red: 'bg-[#AE2E24] dark:bg-[#F87168]',
    purple: 'bg-[#6E5DC6] dark:bg-[#B8ACF6]',
};

export function StatusBadgePill({ label, color }: { label: string; color: StatusBadgeColor }) {
    return (
        <span
            data-testid="doc-status-badge"
            data-color={color}
            className={`inline-flex items-center rounded border px-1.5 py-0.5 text-[11px] font-semibold uppercase tracking-wide align-baseline ${COLOR_CLASSES[color]}`}
        >
            {label}
        </span>
    );
}

function StatusBadgeView({ node, updateAttributes, editor }: NodeViewProps) {
    const { t } = useTranslation();
    const label = String(node.attrs.label ?? 'Status');
    const color = normalizeBadgeColor(node.attrs.color);
    const [open, setOpen] = useState(false);

    if (!editor.isEditable) {
        return (
            <NodeViewWrapper as="span" className="inline-block" contentEditable={false}>
                <StatusBadgePill label={label} color={color} />
            </NodeViewWrapper>
        );
    }

    return (
        <NodeViewWrapper as="span" className="inline-block" contentEditable={false}>
            <Popover open={open} onOpenChange={setOpen}>
                <PopoverTrigger asChild>
                    <button
                        type="button"
                        className="cursor-pointer rounded focus:outline-none focus:ring-2 focus:ring-[var(--focus-ring)]"
                        aria-label={t('docs.editor.statusBadge')}
                    >
                        <StatusBadgePill label={label} color={color} />
                    </button>
                </PopoverTrigger>
                <PopoverContent align="start" className="w-56 space-y-2.5 p-2.5">
                    <input
                        type="text"
                        value={label}
                        maxLength={64}
                        placeholder={t('docs.editor.statusLabelPlaceholder')}
                        onChange={(e) => updateAttributes({ label: e.target.value })}
                        className="w-full rounded border border-[var(--border-default)] bg-[var(--bg-canvas)] px-2 py-1 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-primary)]"
                    />
                    <div className="grid grid-cols-3 gap-1">
                        {STATUS_BADGE_COLORS.map((c) => (
                            <button
                                key={c}
                                type="button"
                                onClick={() => {
                                    updateAttributes({ color: c });
                                    setOpen(false);
                                }}
                                className={`flex items-center gap-1.5 rounded px-1.5 py-1 text-[11px] capitalize cursor-pointer ${
                                    c === color
                                        ? 'bg-[var(--accent-subtle)] font-semibold text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                <span className={`h-2.5 w-2.5 rounded-full ${SWATCH_CLASSES[c]}`} />
                                <span>{t(`docs.editor.statusColors.${c}`)}</span>
                            </button>
                        ))}
                    </div>
                </PopoverContent>
            </Popover>
        </NodeViewWrapper>
    );
}

export const StatusBadgeNode = Node.create({
    name: 'statusBadge',
    group: 'inline',
    inline: true,
    atom: true,
    selectable: true,
    addAttributes() {
        return {
            label: {
                default: 'Status',
                parseHTML: (element) => element.textContent?.trim() || element.getAttribute('data-label') || 'Status',
                renderHTML: (attributes) => ({ 'data-label': attributes.label }),
            },
            color: {
                default: 'neutral',
                parseHTML: (element) => normalizeBadgeColor(element.getAttribute('data-color')),
                renderHTML: (attributes) => ({ 'data-color': normalizeBadgeColor(attributes.color) }),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'span[data-status-badge]' }];
    },
    renderHTML({ HTMLAttributes, node }) {
        const color = normalizeBadgeColor(node.attrs.color);
        return [
            'span',
            mergeAttributes(
                { 'data-status-badge': 'true', class: `status-badge status-badge-${color}` },
                HTMLAttributes,
            ),
            String(node.attrs.label ?? ''),
        ];
    },
    renderText({ node }) {
        return `[${String(node.attrs.label ?? '')}]`;
    },
    addNodeView() {
        return ReactNodeViewRenderer(StatusBadgeView);
    },
});
