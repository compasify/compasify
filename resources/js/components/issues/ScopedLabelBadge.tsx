import type { LabelDto } from '@/types/issue';

export function parseScopedLabel(name: string): { scope: string; value: string } | null {
    const idx = name.indexOf('::');
    if (idx <= 0 || idx >= name.length - 2) return null;
    const scope = name.slice(0, idx).trim();
    const value = name.slice(idx + 2).trim();
    if (!scope || !value) return null;
    return { scope, value };
}

export function ScopedLabelBadge({
    label,
    className = '',
}: {
    label: Pick<LabelDto, 'name' | 'color'>;
    className?: string;
}) {
    const parsed = parseScopedLabel(label.name);
    const accent = label.color || '#0C66E4';

    if (!parsed) {
        return (
            <span
                className={`inline-flex items-center rounded px-1.5 py-0.5 text-[10px] font-medium border border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-secondary)] ${className}`}
            >
                {label.name}
            </span>
        );
    }

    return (
        <span
            data-testid={`scoped-label-${parsed.scope}-${parsed.value}`}
            className={`inline-flex items-center overflow-hidden rounded text-[10px] font-medium border ${className}`}
            style={{ borderColor: accent }}
        >
            <span
                className="px-1.5 py-0.5 text-white font-semibold"
                style={{ backgroundColor: accent }}
            >
                {parsed.scope}
            </span>
            <span className="px-1.5 py-0.5 bg-[var(--bg-elevated)] text-[var(--text-primary)]">
                {parsed.value}
            </span>
        </span>
    );
}
