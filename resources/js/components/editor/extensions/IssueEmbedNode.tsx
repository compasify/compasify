import { Link } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { Lock } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { MergeRequestBadge } from '@/components/issues/MergeRequestBadge';
import { useTranslation } from '@/i18n';
import type { DocIssuePreview } from '@/types/docs';
import { useDocEditorContext } from './DocEditorContext';

const pendingPreviews = new Map<string, Promise<DocIssuePreview | null>>();

function fetchIssuePreview(key: string, pageId: number | null) {
    const url = `/issues/preview/${encodeURIComponent(key)}${pageId === null ? '' : `?page_id=${pageId}`}`;
    const pending = pendingPreviews.get(url);
    if (pending) return pending;
    const request = fetch(url, {
        headers: { Accept: 'application/json' },
        cache: 'no-store',
    })
        .then(async (response): Promise<DocIssuePreview | null> => {
            if ([401, 403, 404].includes(response.status)) return { key, restricted: true };
            if (!response.ok) return null;
            return { ...(await response.json()), restricted: false };
        })
        .catch(() => null)
        .finally(() => pendingPreviews.delete(url));
    pendingPreviews.set(url, request);
    return request;
}

function IssuePreviewSubscription({ id, refresh }: { id: number; refresh: () => void }) {
    useEcho(`issues.${id}`, 'IssueUpdated', refresh, [refresh]);
    return null;
}

export function LiveIssueEmbed({ issueKey }: { issueKey: string }) {
    const { pageId } = useDocEditorContext();
    return <LiveIssueEmbedCard key={`${pageId}:${issueKey}`} issueKey={issueKey} pageId={pageId} />;
}

function LiveIssueEmbedCard({ issueKey, pageId }: { issueKey: string; pageId: number | null }) {
    const { issuePreviews } = useDocEditorContext();
    const [fetched, setFetched] = useState<DocIssuePreview | null>(null);
    const [revision, setRevision] = useState(0);
    const refresh = useCallback(() => setRevision((value) => value + 1), []);

    useEffect(() => {
        if (!issueKey) return;
        let active = true;
        void fetchIssuePreview(issueKey, pageId).then((p) => {
            if (active && p) setFetched(p);
        });
        return () => {
            active = false;
        };
    }, [issueKey, pageId, revision]);

    useEffect(() => {
        // Recheck permissions and recover missed events after a disconnect.
        const timer = window.setInterval(() => {
            if (!document.hidden) refresh();
        }, 30_000);
        window.addEventListener('focus', refresh);
        return () => {
            window.clearInterval(timer);
            window.removeEventListener('focus', refresh);
        };
    }, [refresh]);

    const preview = fetched ?? issuePreviews[issueKey] ?? null;
    return (
        <>
            {preview && !preview.restricted && <IssuePreviewSubscription id={preview.id} refresh={refresh} />}
            <IssueEmbedCard issueKey={issueKey} preview={preview} />
        </>
    );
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
            {preview.merge_requests?.[0] && <MergeRequestBadge request={preview.merge_requests[0]} />}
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
    const issueKey = String(node.attrs.issue_key ?? '');
    return (
        <NodeViewWrapper as="span" className="doc-issue-embed" contentEditable={false}>
            <LiveIssueEmbed issueKey={issueKey} />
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
