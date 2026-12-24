import { PluginKey } from '@tiptap/pm/state';
import { Extension } from '@tiptap/react';
import Suggestion, { type SuggestionMatch, type SuggestionProps } from '@tiptap/suggestion';
import { Lock } from 'lucide-react';
import React, { forwardRef, useEffect, useImperativeHandle, useState } from 'react';
import { useTranslation } from '@/i18n';
import type { PageSearchItem, PageTreeItem } from '@/types/docs';
import { createSuggestionRenderer, type PopupRef } from '../TipTapEditor';
import { DocPageIcon } from '@/components/icons/DocsIcons';

const wikiLinkSuggestionKey = new PluginKey('docWikiLinkSuggestion');

function findWikiLinkMatch(
    config: Parameters<NonNullable<Parameters<typeof Suggestion>[0]['findSuggestionMatch']>>[0],
): SuggestionMatch {
    const { $position } = config;
    if ($position.parent.type.name === 'codeBlock') return null;
    const nodeBefore = $position.nodeBefore;
    if (!nodeBefore?.isText || !nodeBefore.text) return null;

    const text = nodeBefore.text;
    const openIdx = text.lastIndexOf('[[');
    if (openIdx === -1) return null;

    const afterOpen = text.slice(openIdx + 2);
    // Stop matching if closed with `]]` or newline
    if (afterOpen.includes(']]') || afterOpen.includes('\n')) return null;
    if (/^toc$/i.test(afterOpen.trim())) return null;

    const textFrom = $position.pos - text.length;
    const from = textFrom + openIdx;
    const to = $position.pos;

    return {
        range: { from, to },
        query: afterOpen,
        text: text.slice(openIdx),
    };
}

const WikiLinkSuggestionList = forwardRef<PopupRef, SuggestionProps<PageSearchItem>>((props, ref) => {
    const { t } = useTranslation();
    const [selectedIndex, setSelectedIndex] = useState(0);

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

    return React.createElement(
        'div',
        {
            'data-testid': 'wiki-link-suggestion-menu',
            className:
                'z-50 max-h-72 w-80 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-1 shadow-lg',
        },
        props.items.length === 0
            ? React.createElement(
                  'div',
                  { className: 'px-2.5 py-2 text-xs text-[var(--text-muted)]' },
                  props.query.trim() ? t('docs.editor.wikiLinkEmpty') : t('docs.editor.wikiLinkPrompt'),
              )
            : props.items.map((item, idx) =>
                  React.createElement(
                      'button',
                      {
                          key: item.id,
                          type: 'button',
                          onClick: () => selectItem(idx),
                          className: `flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs ${
                              idx === selectedIndex
                                  ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                  : 'text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
                          }`,
                      },
                      item.icon_emoji
                          ? React.createElement(
                                'span',
                                { className: 'w-4 shrink-0 text-center text-sm leading-none' },
                                item.icon_emoji,
                            )
                          : React.createElement(DocPageIcon, {
                                className: 'h-3.5 w-3.5 shrink-0',
                            }),
                      React.createElement(
                          'span',
                          { className: 'min-w-0 flex-1 truncate font-medium' },
                          item.title || t('docs.untitled'),
                      ),
                      item.access === 'private'
                          ? React.createElement(Lock, { className: 'h-3 w-3 shrink-0 text-[var(--text-muted)]' })
                          : null,
                      React.createElement(
                          'span',
                          {
                              className:
                                  'shrink-0 rounded bg-[var(--bg-subtle)] px-1 text-[10px] text-[var(--text-muted)]',
                          },
                          item.scope === 'project' && item.project_key ? item.project_key : t('docs.scopeWorkspace'),
                      ),
                  ),
              ),
    );
});
WikiLinkSuggestionList.displayName = 'WikiLinkSuggestionList';

function localFallbackPages(pages: PageTreeItem[], currentPageId: number | null, query: string): PageSearchItem[] {
    const q = query.trim().toLowerCase();
    return pages
        .filter((p) => p.id !== currentPageId && !p.archived_at)
        .filter((p) => !q || p.title.toLowerCase().includes(q))
        .slice(0, 10)
        .map((p) => ({
            id: p.id,
            title: p.title,
            icon_emoji: p.icon_emoji,
            scope: p.url.includes('/projects/') ? 'project' : 'workspace',
            project_id: null,
            project_key: null,
            access: p.access,
            url: p.url,
            updated_at: p.updated_at,
        }));
}

export const WikiLinkSuggestion = Extension.create<{
    getCurrentPageId: () => number | null;
    getLocalPages: () => PageTreeItem[];
}>({
    name: 'docWikiLinkSuggestion',

    addOptions() {
        return {
            getCurrentPageId: () => null,
            getLocalPages: () => [],
        };
    },

    addProseMirrorPlugins() {
        const { getCurrentPageId, getLocalPages } = this.options;

        return [
            Suggestion<PageSearchItem>({
                editor: this.editor,
                pluginKey: wikiLinkSuggestionKey,
                char: '[[',
                allowSpaces: true,
                startOfLine: false,
                findSuggestionMatch: findWikiLinkMatch,
                allow: ({ editor }) => editor.isEditable,
                items: async ({ query, signal }) => {
                    const currentId = getCurrentPageId();
                    const localPages = getLocalPages();
                    try {
                        const res = await fetch(`/docs/page-search?q=${encodeURIComponent(query.trim())}`, {
                            headers: { Accept: 'application/json' },
                            signal,
                        });
                        if (res.ok) {
                            const data = (await res.json()) as { pages?: PageSearchItem[] } | PageSearchItem[];
                            const list = Array.isArray(data) ? data : (data.pages ?? []);
                            const filtered = list.filter((p) => p.id !== currentId);
                            if (filtered.length > 0 || localPages.length === 0) {
                                return filtered.slice(0, 10);
                            }
                        }
                    } catch {
                        // Fall back to local tree pages when aborted/offline
                    }
                    return localFallbackPages(localPages, currentId, query);
                },
                command: ({ editor, range, props }) => {
                    editor
                        .chain()
                        .focus()
                        .deleteRange(range)
                        .insertContent([
                            {
                                type: 'pageEmbed',
                                attrs: {
                                    page_id: props.id,
                                    title: props.title || '',
                                },
                            },
                            { type: 'text', text: ' ' },
                        ])
                        .run();
                },
                render: createSuggestionRenderer(WikiLinkSuggestionList),
            }),
        ];
    },
});
