import { PluginKey } from '@tiptap/pm/state';
import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import Suggestion, { type SuggestionMatch, type SuggestionProps } from '@tiptap/suggestion';
import { CalendarDays, Trash2 } from 'lucide-react';
import { forwardRef, useEffect, useImperativeHandle, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { isValidIsoDate } from '@/lib/markdownAst';
import { createSuggestionRenderer, type PopupRef } from '../TipTapEditor';

function pad2(n: number): string {
    return String(n).padStart(2, '0');
}

export function formatLocalIsoDate(d: Date): string {
    return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
}

export function todayIsoDate(): string {
    return formatLocalIsoDate(new Date());
}

export function addDaysIsoDate(days: number): string {
    const d = new Date();
    d.setDate(d.getDate() + days);
    return formatLocalIsoDate(d);
}

function parseLocalIso(iso: string): Date | null {
    const m = iso.trim().match(/^(\d{4})-(\d{2})-(\d{2})$/);
    if (!m) return null;
    const y = Number(m[1]);
    const mo = Number(m[2]) - 1;
    const day = Number(m[3]);
    const d = new Date(y, mo, day);
    if (d.getFullYear() !== y || d.getMonth() !== mo || d.getDate() !== day) return null;
    return d;
}

function diffDaysFromToday(iso: string): number | null {
    const target = parseLocalIso(iso);
    if (!target) return null;
    const now = new Date();
    const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    return Math.round((target.getTime() - today.getTime()) / 86_400_000);
}

function formatDisplayDate(iso: string, locale?: string): string {
    const d = parseLocalIso(iso);
    if (!d) return iso;
    try {
        return new Intl.DateTimeFormat(locale || undefined, {
            month: 'short',
            day: 'numeric',
            year: 'numeric',
        }).format(d);
    } catch {
        return iso;
    }
}

export function DateInlinePill({ date }: { date: string }) {
    const { t, locale } = useTranslation();
    const diff = diffDaysFromToday(date);

    let toneClass = 'border-[var(--border-default)] bg-[var(--bg-subtle)] text-[var(--text-secondary)]';
    let relativeLabel: string | null = null;

    if (diff !== null) {
        if (diff < 0) {
            toneClass = 'border-red-500/30 bg-[var(--danger-bg)] text-[var(--danger-fg)]';
            relativeLabel = t('docs.editor.dateOverdue');
        } else if (diff === 0) {
            toneClass = 'border-amber-500/35 bg-[var(--warning-bg)] text-[var(--warning-fg)]';
            relativeLabel = t('docs.editor.dateToday');
        } else if (diff === 1) {
            toneClass = 'border-amber-500/35 bg-[var(--warning-bg)] text-[var(--warning-fg)]';
            relativeLabel = t('docs.editor.dateTomorrow');
        }
    }

    return (
        <time
            dateTime={date}
            data-date-inline={date}
            data-testid="doc-date-inline"
            className={`inline-flex items-center gap-1 rounded border px-1.5 py-0.5 text-xs font-medium align-baseline ${toneClass}`}
        >
            <CalendarDays className="h-3 w-3 shrink-0" />
            <span>{formatDisplayDate(date, locale)}</span>
            {relativeLabel && <span className="text-[10px] font-semibold opacity-85">· {relativeLabel}</span>}
        </time>
    );
}

function DateInlineView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const date = isValidIsoDate(String(node.attrs.date ?? '')) ? String(node.attrs.date) : todayIsoDate();
    const [open, setOpen] = useState(false);

    if (!editor.isEditable) {
        return (
            <NodeViewWrapper as="span" className="inline-block" contentEditable={false}>
                <DateInlinePill date={date} />
            </NodeViewWrapper>
        );
    }

    const applyDate = (next: string) => {
        if (isValidIsoDate(next)) {
            updateAttributes({ date: next });
            setOpen(false);
        }
    };

    return (
        <NodeViewWrapper as="span" className="inline-block" contentEditable={false}>
            <Popover open={open} onOpenChange={setOpen}>
                <PopoverTrigger asChild>
                    <button
                        type="button"
                        className="cursor-pointer rounded focus:outline-none focus:ring-2 focus:ring-[var(--focus-ring)]"
                        aria-label={t('docs.editor.cmdDate')}
                    >
                        <DateInlinePill date={date} />
                    </button>
                </PopoverTrigger>
                <PopoverContent align="start" className="w-64 space-y-2.5 p-3">
                    <div className="flex items-center justify-between">
                        <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--text-secondary)]">
                            <CalendarDays className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                            {t('docs.editor.cmdDate')}
                        </span>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-6 w-6 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                            onClick={() => {
                                setOpen(false);
                                deleteNode();
                            }}
                            aria-label={t('common.delete')}
                        >
                            <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                    </div>

                    <Input
                        type="date"
                        value={date}
                        onChange={(e) => {
                            if (isValidIsoDate(e.target.value)) {
                                updateAttributes({ date: e.target.value });
                            }
                        }}
                        onKeyDown={(e) => {
                            if (e.key === 'Enter' || e.key === 'Escape') {
                                e.preventDefault();
                                setOpen(false);
                            }
                        }}
                        className="h-8 text-xs"
                    />

                    <div className="grid grid-cols-3 gap-1">
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            className="h-7 px-1.5 text-[11px]"
                            onClick={() => applyDate(todayIsoDate())}
                        >
                            {t('docs.editor.dateToday')}
                        </Button>
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            className="h-7 px-1.5 text-[11px]"
                            onClick={() => applyDate(addDaysIsoDate(1))}
                        >
                            {t('docs.editor.dateTomorrow')}
                        </Button>
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            className="h-7 px-1.5 text-[11px]"
                            onClick={() => applyDate(addDaysIsoDate(7))}
                        >
                            +7d
                        </Button>
                    </div>
                </PopoverContent>
            </Popover>
        </NodeViewWrapper>
    );
}

type DateChoice = {
    id: string;
    labelKey?: 'docs.editor.dateToday' | 'docs.editor.dateTomorrow';
    label: string;
    date: string;
};

const dateSuggestionKey = new PluginKey('docDateSuggestion');

function findDateSlashMatch(
    config: Parameters<NonNullable<Parameters<typeof Suggestion>[0]['findSuggestionMatch']>>[0],
): SuggestionMatch {
    const { $position } = config;
    if ($position.parent.type.name === 'codeBlock') return null;

    for (let d = $position.depth; d > 0; d--) {
        if ($position.node(d).type.name === 'codeBlock') return null;
    }

    const nodeBefore = $position.nodeBefore;
    if (!nodeBefore?.isText || !nodeBefore.text) return null;

    const text = nodeBefore.text;
    const openIdx = text.lastIndexOf('//');
    if (openIdx === -1) return null;

    // Must be at start of block OR preceded by whitespace (never after ':' in http:// or https://)
    if (openIdx > 0) {
        if (!/\s/.test(text[openIdx - 1])) return null;
    } else if ($position.parentOffset !== text.length) {
        return null;
    }

    const query = text.slice(openIdx + 2);
    if (query.includes('/') || query.includes('\n') || /\s/.test(query)) return null;

    const textFrom = $position.pos - text.length;
    return {
        range: { from: textFrom + openIdx, to: $position.pos },
        query,
        text: text.slice(openIdx),
    };
}

const DateSuggestionList = forwardRef<PopupRef, SuggestionProps<DateChoice>>((props, ref) => {
    const { t, locale } = useTranslation();
    const [selectedIndex, setSelectedIndex] = useState(0);
    const [customDate, setCustomDate] = useState(() => todayIsoDate());

    useEffect(() => {
        setSelectedIndex(0);
    }, [props.items]);

    const selectItem = (index: number) => {
        const item = props.items[index];
        if (item) props.command(item);
    };

    useImperativeHandle(ref, () => ({
        onKeyDown: ({ event }) => {
            if (event.key === 'ArrowUp') {
                setSelectedIndex((prev) => (prev + props.items.length - 1) % Math.max(props.items.length, 1));
                return true;
            }
            if (event.key === 'ArrowDown') {
                setSelectedIndex((prev) => (prev + 1) % Math.max(props.items.length, 1));
                return true;
            }
            if (event.key === 'Enter') {
                if (props.items.length === 0) return false;
                selectItem(selectedIndex);
                return true;
            }
            return false;
        },
    }));

    return (
        <div
            data-testid="date-suggestion-menu"
            className="z-50 w-64 space-y-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-2 shadow-lg"
        >
            <div className="space-y-0.5">
                {props.items.map((item, idx) => (
                    <button
                        key={item.id}
                        type="button"
                        onClick={() => selectItem(idx)}
                        className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-left text-xs ${
                            idx === selectedIndex
                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                        }`}
                    >
                        <span className="inline-flex items-center gap-1.5 font-medium">
                            <CalendarDays className="h-3.5 w-3.5 shrink-0" />
                            <span>{item.labelKey ? t(item.labelKey) : item.label}</span>
                        </span>
                        <span className="font-mono text-[10px] text-[var(--text-muted)]">
                            {formatDisplayDate(item.date, locale)}
                        </span>
                    </button>
                ))}
            </div>
            <div className="border-t border-[var(--border-subtle)] pt-2">
                <label className="mb-1 block text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    {t('docs.editor.cmdDate')}
                </label>
                <Input
                    type="date"
                    value={customDate}
                    onChange={(e) => {
                        const val = e.target.value;
                        setCustomDate(val);
                        if (isValidIsoDate(val)) {
                            props.command({ id: 'custom', label: val, date: val });
                        }
                    }}
                    className="h-7 text-xs"
                />
            </div>
        </div>
    );
});
DateSuggestionList.displayName = 'DateSuggestionList';

export const DateInlineNode = Node.create({
    name: 'dateInline',
    group: 'inline',
    inline: true,
    atom: true,
    selectable: true,

    addAttributes() {
        return {
            date: {
                default: todayIsoDate(),
                parseHTML: (element) => {
                    const raw = element.getAttribute('data-date-inline') ?? element.getAttribute('datetime') ?? '';
                    return isValidIsoDate(raw) ? raw.trim() : todayIsoDate();
                },
                renderHTML: (attributes) => {
                    const date = isValidIsoDate(String(attributes.date ?? ''))
                        ? String(attributes.date).trim()
                        : todayIsoDate();
                    return { 'data-date-inline': date, datetime: date };
                },
            },
        };
    },

    parseHTML() {
        return [{ tag: 'time[data-date-inline]' }];
    },

    renderHTML({ HTMLAttributes, node }) {
        const date = isValidIsoDate(String(node.attrs.date ?? '')) ? String(node.attrs.date).trim() : todayIsoDate();
        return [
            'time',
            mergeAttributes({ 'data-date-inline': date, datetime: date, class: 'date-inline' }, HTMLAttributes),
            date,
        ];
    },

    renderText({ node }) {
        return String(node.attrs.date ?? '');
    },

    addProseMirrorPlugins() {
        return [
            Suggestion<DateChoice>({
                editor: this.editor,
                pluginKey: dateSuggestionKey,
                char: '//',
                startOfLine: false,
                findSuggestionMatch: findDateSlashMatch,
                allow: ({ editor }) => editor.isEditable,
                items: ({ query }) => {
                    const today = todayIsoDate();
                    const tomorrow = addDaysIsoDate(1);
                    const nextWeek = addDaysIsoDate(7);
                    const base: DateChoice[] = [
                        { id: 'today', labelKey: 'docs.editor.dateToday', label: 'Today', date: today },
                        { id: 'tomorrow', labelKey: 'docs.editor.dateTomorrow', label: 'Tomorrow', date: tomorrow },
                        { id: 'next-week', label: '+7d', date: nextWeek },
                    ];
                    const trimmed = query.trim();
                    if (isValidIsoDate(trimmed)) {
                        return [{ id: 'exact', label: trimmed, date: trimmed }, ...base];
                    }
                    if (!trimmed) return base;
                    const q = trimmed.toLowerCase();
                    const filtered = base.filter(
                        (item) => item.label.toLowerCase().includes(q) || item.date.includes(q),
                    );
                    return filtered.length > 0 ? filtered : base;
                },
                command: ({ editor, range, props }) => {
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent([
                            { type: 'dateInline', attrs: { date: props.date } },
                            { type: 'text', text: ' ' },
                        ])
                        .run();
                },
                render: createSuggestionRenderer(DateSuggestionList),
            }),
        ];
    },

    addNodeView() {
        return ReactNodeViewRenderer(DateInlineView);
    },
});
