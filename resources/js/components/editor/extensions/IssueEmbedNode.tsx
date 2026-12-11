import { Link } from '@inertiajs/react';
import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { Lock } from 'lucide-react';
import { useEffect, useState } from 'react';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { useTranslation } from '@/i18n';
import type { DocIssuePreview } from '@/types/docs';
import { useDocEditorContext } from './DocEditorContext';

const fallbackCache = new Map<string, DocIssuePreview>();

async function fetchIssuePreview(key: string): Promise<DocIssuePreview> {
    const cached = fallbackCache.get(key);
    if (cached) return cached;
    try {
        const res = await fetch(`/issues/preview/${encodeURIComponent(key)}`, {
            headers: { Accept: 'application/json' },
        });
        if (res.ok) {
            const data = (await res.json()) as Omit<DocIssuePreview, 'restricted'>;
            const preview = { ...data, restricted: false } as DocIssuePreview;
            fallbackCache.set(key, preview);
            return preview;
        }
    } catch {
        // fall through to restricted rendering
    }
    const restricted: DocIssuePreview = { key, restricted: true };
    fallbackCache.set(key, restricted);
    return restricted;
}

export function useIssuePreview(issueKey: string, previews: Record<string, DocIssuePreview>) {
    const provided = previews[issueKey];
    const [fetched, setFetched] = useState<DocIssuePreview | null>(() => fallbackCache.get(issueKey) ?? null);

    useEffect(() => {
        if (provided || !issueKey) return;
        let active = true;
        void fetchIssuePreview(issueKey).then((p) => {
            if (active) setFetched(p);
        });
        return () => {
            active = false;
        };
    }, [issueKey, provided]);

    return provided ?? fetched;
}

export function IssueEmbedCard({ issueKey, preview }: { issueKey: string; preview: DocIssuePreview | null }) {
    const { t } = useTranslation();

    if (!preview) {
        return (
            <span className="doc-issue-card doc-issue-card-loading" data-testid={`issue-embed-${issueKey}`}>
                <span className="font-mono text-xs font-semibold">{issueKey}</span>
            </span>
        );
    }

    if (preview.restricted) {
        return (
            <span
                className="doc-issue-card doc-issue-card-restricted"
                data-testid={`issue-embed-${issueKey}`}
                data-restricted="true"
            >
                <Lock className="h-3 w-3" />
                <span className="font-mono text-xs font-semibold">[{issueKey}]</span>
                <span className="text-xs">({t('docs.issueEmbed.restricted')})</span>
            </span>
        );
    }

    const done = preview.status?.category === 'done';
    return (
        <Link href={preview.url} className="doc-issue-card" data-testid={`issue-embed-${issueKey}`}>
            <IssueTypeIcon slug={preview.issue_type?.slug} color={preview.issue_type?.color} size={14} />
            <span className={`font-mono text-xs font-semibold text-[var(--accent-fg)] ${done ? 'line-through' : ''}`}>
                {preview.key}
            </span>
            <span className="max-w-[18rem] truncate text-xs text-[var(--text-primary)]">{preview.summary}</span>
            <span className="rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px] font-semibold uppercase text-[var(--text-secondary)]">
                {preview.status?.name}
            </span>
            {preview.priority && (
                <span className="text-[10px] font-medium" style={{ color: preview.priority.color }}>
                    {preview.priority.name}
                </span>
            )}
            {preview.assignee && (
                <span
                    title={preview.assignee.name}
                    className="flex h-4 w-4 items-center justify-center rounded-full bg-[var(--accent-primary)] text-[9px] font-bold text-white"
                >
                    {preview.assignee.name.slice(0, 1).toUpperCase()}
                </span>
            )}
        </Link>
    );
}

function IssueEmbedView({ node }: NodeViewProps) {
    const { issuePreviews } = useDocEditorContext();
    const issueKey = String(node.attrs.issue_key ?? '');
    const preview = useIssuePreview(issueKey, issuePreviews);
    return (
        <NodeViewWrapper as="span" className="doc-issue-embed" contentEditable={false}>
            <IssueEmbedCard issueKey={issueKey} preview={preview} />
        </NodeViewWrapper>
    );
}

export const IssueEmbedNode = Node.create({
    name: 'issueEmbed',
    group: 'inline',
    inline: true,
    atom: true,
    selectable: true,
    draggable: true,
    addAttributes() {
        return {
            issue_id: {
                default: null,
                parseHTML: (element) => Number(element.getAttribute('data-issue-id')) || null,
                renderHTML: (attributes) => ({ 'data-issue-id': attributes.issue_id }),
            },
            issue_key: {
                default: '',
                parseHTML: (element) => element.getAttribute('data-issue-key') ?? '',
                renderHTML: (attributes) => ({ 'data-issue-key': attributes.issue_key }),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'span[data-issue-embed]' }];
    },
    renderHTML({ HTMLAttributes, node }) {
        return [
            'span',
            mergeAttributes({ 'data-issue-embed': 'true' }, HTMLAttributes),
            String(node.attrs.issue_key ?? ''),
        ];
    },
    renderText({ node }) {
        return String(node.attrs.issue_key ?? '');
    },
    addNodeView() {
        return ReactNodeViewRenderer(IssueEmbedView);
    },
});
