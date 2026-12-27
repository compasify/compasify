import { type FindMatch, findOnPage, textSearchPattern } from '@open-pencil/core';
import { CaseSensitive, ChevronDown, ChevronUp, WholeWord, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { observed, useInterfaceEditor } from './engine';
import { IconButton } from './fields';

/** Finds text and layer names in the whole file, marks them on the canvas and replaces text. */
export const FindPanel = observed(function FindPanel({
    editable,
    onClose,
}: {
    editable: boolean;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const editor = useInterfaceEditor();
    const [query, setQuery] = useState('');
    const [replacement, setReplacement] = useState('');
    const [matchCase, setMatchCase] = useState(false);
    const [wholeWord, setWholeWord] = useState(false);
    const [matches, setMatches] = useState<FindMatch[]>([]);
    const [index, setIndex] = useState(0);
    const [busy, setBusy] = useState(false);
    const version = editor.state.sceneVersion;

    useEffect(() => {
        let active = true;
        const timer = setTimeout(async () => {
            const pattern = textSearchPattern(query, { matchCase, wholeWord });
            const pages = pattern ? editor.graph.getPages() : [];
            // A large file reads its other pages only when they are asked for.
            for (const { id } of pages) {
                await editor.loadPageNodes(id);
                if (!active) return;
            }
            const found = pattern
                ? pages.flatMap(({ id }) => findOnPage(editor.graph, id, pattern, { names: true }))
                : [];
            setMatches(found);
            setIndex((now) => Math.max(0, Math.min(now, found.length - 1)));
        }, 150);
        return () => {
            active = false;
            clearTimeout(timer);
        };
    }, [editor, query, matchCase, wholeWord, version]);

    const current = matches[index] ?? null;
    useEffect(() => {
        const texts = matches.filter(({ field }) => field === 'text');
        editor.setTextMatches(
            texts.length > 0 ? { matches: texts, current: current?.field === 'text' ? current : null } : null,
        );
    }, [editor, matches, current]);
    useEffect(() => () => editor.setTextMatches(null), [editor]);

    const goTo = async (target: number) => {
        if (matches.length === 0) return;
        const next = (target + matches.length) % matches.length;
        setIndex(next);
        const { pageId, nodeId } = matches[next];
        if (pageId !== editor.state.currentPageId) await editor.switchPage(pageId);
        if (!editor.graph.getNode(nodeId)) return;
        editor.select([nodeId]);
        editor.revealNodes([nodeId]);
    };

    const replace = async (targets: FindMatch[]) => {
        setBusy(true);
        try {
            for (const page of new Set(targets.map(({ pageId }) => pageId))) await editor.preparePageNodes(page);
            editor.replaceTextMatches(targets, replacement, { keepCase: !matchCase });
            await editor.loadFontsForNodes([...new Set(targets.map(({ nodeId }) => nodeId))]);
        } finally {
            setBusy(false);
        }
    };
    const texts = matches.filter(({ field }) => field === 'text');

    return (
        <div
            role="search"
            className="absolute top-7 left-1/2 z-20 w-80 max-w-[calc(100%-1.5rem)] -translate-x-1/2 space-y-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-2 shadow-[var(--shadow-md)]"
            onKeyDown={(event) => {
                event.stopPropagation();
                if (event.key === 'Escape') onClose();
            }}
        >
            <div className="flex items-center gap-1">
                <Input
                    autoFocus
                    className="h-8 min-w-0 flex-1 text-xs"
                    placeholder={t('interface.find.placeholder')}
                    aria-label={t('interface.find.placeholder')}
                    value={query}
                    onChange={(event) => {
                        setQuery(event.target.value);
                        setIndex(0);
                    }}
                    onKeyDown={(event) => {
                        if (event.key !== 'Enter' || !current) return;
                        // The first Enter shows the match it is on; the next ones move on.
                        const isShown = editor.state.selectedIds.has(current.nodeId);
                        void goTo(isShown ? index + (event.shiftKey ? -1 : 1) : index);
                    }}
                />
                <IconButton icon={X} label={t('interface.find.close')} onClick={onClose} />
            </div>
            <div className="flex items-center gap-1 text-xs text-[var(--text-secondary)]">
                <IconButton
                    icon={CaseSensitive}
                    label={t('interface.find.matchCase')}
                    active={matchCase}
                    onClick={() => setMatchCase(!matchCase)}
                />
                <IconButton
                    icon={WholeWord}
                    label={t('interface.find.wholeWord')}
                    active={wholeWord}
                    onClick={() => setWholeWord(!wholeWord)}
                />
                <span role="status" className="ml-auto tabular-nums">
                    {query &&
                        (matches.length > 0
                            ? t('interface.find.position', { current: index + 1, total: matches.length })
                            : t('interface.find.none'))}
                </span>
                <IconButton
                    icon={ChevronUp}
                    label={t('interface.find.previous')}
                    disabled={matches.length === 0}
                    onClick={() => void goTo(index - 1)}
                />
                <IconButton
                    icon={ChevronDown}
                    label={t('interface.find.next')}
                    disabled={matches.length === 0}
                    onClick={() => void goTo(index + 1)}
                />
            </div>
            {editable && (
                <div className="flex items-center gap-1">
                    <Input
                        className="h-8 min-w-0 flex-1 text-xs"
                        placeholder={t('interface.find.replacement')}
                        aria-label={t('interface.find.replacement')}
                        value={replacement}
                        onChange={(event) => setReplacement(event.target.value)}
                    />
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        disabled={busy || current?.field !== 'text'}
                        onClick={() => current && void replace([current])}
                    >
                        {t('interface.find.replace')}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        disabled={busy || texts.length === 0}
                        onClick={() => void replace(texts)}
                    >
                        {t('interface.find.replaceAll')}
                    </Button>
                </div>
            )}
        </div>
    );
});
