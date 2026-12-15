import { Keyboard } from 'lucide-react';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';

interface ShortcutRow {
    keys: string[];
    label: string;
}

export function KeyboardShortcutsModal({
    open,
    onOpenChange,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
}) {
    const { t } = useTranslation();

    const groups: { title: string; items: ShortcutRow[] }[] = [
        {
            title: t('shortcuts.groups.global'),
            items: [
                { keys: ['⌘ / Ctrl', 'K'], label: t('shortcuts.openCommandPalette') },
                { keys: ['/'], label: t('shortcuts.quickSearch') },
                { keys: ['?'], label: t('shortcuts.showShortcuts') },
                { keys: ['⌘ / Ctrl', '/'], label: t('shortcuts.showShortcuts') },
            ],
        },
        {
            title: t('shortcuts.groups.actions'),
            items: [{ keys: ['C'], label: t('shortcuts.createIssue') }],
        },
        {
            title: t('shortcuts.groups.navigation'),
            items: [
                { keys: ['G', 'B'], label: t('shortcuts.goBoard') },
                { keys: ['G', 'L'], label: t('shortcuts.goBacklog') },
                { keys: ['G', 'I'], label: t('shortcuts.goIssues') },
                { keys: ['G', 'W'], label: t('shortcuts.goYourWork') },
                { keys: ['G', 'P'], label: t('shortcuts.goProjects') },
                { keys: ['G', 'D'], label: t('shortcuts.goDashboards') },
            ],
        },
        {
            title: t('shortcuts.groups.docs'),
            items: [
                { keys: ['[['], label: t('shortcuts.docsWikiLink') },
                { keys: ['#'], label: t('shortcuts.docsIssueEmbed') },
                { keys: ['/'], label: t('shortcuts.docsSlashCommands') },
                { keys: ['⌘ / Ctrl', 'Shift', 'V'], label: t('shortcuts.docsPlainPaste') },
                { keys: ['Alt', 'Shift', '↑ / ↓'], label: t('shortcuts.docsReorderBlock') },
                { keys: ['⌘ / Ctrl', 'Shift', 'F'], label: t('shortcuts.docsFocusMode') },
                { keys: ['> [!NOTE]'], label: t('shortcuts.docsMarkdownShortcuts') },
            ],
        },
    ];

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-h-[85dvh] max-w-lg overflow-y-auto" data-testid="keyboard-shortcuts-modal">
                <DialogHeader>
                    <DialogTitle className="flex items-center gap-2">
                        <Keyboard className="h-4.5 w-4.5 text-[var(--accent-fg)]" />
                        <span>{t('shortcuts.title')}</span>
                    </DialogTitle>
                    <DialogDescription>{t('shortcuts.subtitle')}</DialogDescription>
                </DialogHeader>

                <div className="space-y-4">
                    {groups.map((group) => (
                        <div key={group.title} className="space-y-1.5">
                            <h4 className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {group.title}
                            </h4>
                            <div className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]">
                                {group.items.map((row) => {
                                    const rowKey = `${group.title}-${row.label}-${row.keys.join('+')}`;
                                    return (
                                        <div
                                            key={rowKey}
                                            className="flex items-center justify-between gap-3 px-3 py-2 text-xs"
                                        >
                                            <span className="text-[var(--text-primary)]">{row.label}</span>
                                            <span className="flex shrink-0 items-center gap-1">
                                                {row.keys.map((k, idx) => (
                                                    <span
                                                        key={`${rowKey}-${k}`}
                                                        className="inline-flex items-center gap-1"
                                                    >
                                                        <kbd className="rounded border border-[var(--border-default)] bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--text-secondary)] shadow-2xs">
                                                            {k}
                                                        </kbd>
                                                        {idx < row.keys.length - 1 && (
                                                            <span className="text-[10px] text-[var(--text-muted)]">
                                                                +
                                                            </span>
                                                        )}
                                                    </span>
                                                ))}
                                            </span>
                                        </div>
                                    );
                                })}
                            </div>
                        </div>
                    ))}
                </div>
            </DialogContent>
        </Dialog>
    );
}
