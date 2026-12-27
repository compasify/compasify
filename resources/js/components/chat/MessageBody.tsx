import { Fragment, memo, type ReactNode } from 'react';
import { mentionLabel } from '@/lib/chat/references';
import type { ChatNode } from '@/lib/chat/types';
import { cn } from '@/lib/utils';

const URL_PATTERN = /(https?:\/\/[^\s<>"']*[^\s<>"'.,;:!?)\]])/g;
const LINK = 'text-[var(--accent-fg)] underline underline-offset-2 wrap-anywhere';

/** Shows a message. An editor for each message would make a long conversation slow. */
export const MessageBody = memo(function MessageBody({ body, me }: { body: ChatNode; me: number }) {
    return (
        <div className="space-y-1 text-sm leading-relaxed wrap-anywhere text-[var(--text-primary)]">
            {children(body, me)}
        </div>
    );
});

function children(node: ChatNode, me: number): ReactNode {
    // The nodes of a message never move, so their position identifies them.
    return node.content?.map((child, index) => <Fragment key={index}>{render(child, me)}</Fragment>);
}

function render(node: ChatNode, me: number): ReactNode {
    switch (node.type) {
        case 'text':
            return marked(node);
        case 'hardBreak':
            return <br />;
        case 'mention':
            return (
                <span
                    className={cn(
                        'rounded px-1 py-0.5 font-medium',
                        node.attrs?.id === `user:${me}`
                            ? 'bg-[var(--warning-bg)] text-[var(--warning-fg)]'
                            : 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                    )}
                >
                    @{mentionLabel(node)}
                </span>
            );
        case 'paragraph':
            return <p className="min-h-[1lh] whitespace-pre-wrap">{children(node, me)}</p>;
        case 'bulletList':
            return <ul className="list-disc space-y-0.5 pl-5">{children(node, me)}</ul>;
        case 'orderedList':
            return <ol className="list-decimal space-y-0.5 pl-5">{children(node, me)}</ol>;
        case 'listItem':
            return <li>{children(node, me)}</li>;
        case 'blockquote':
            return (
                <blockquote className="border-l-2 border-[var(--border-strong)] pl-3 text-[var(--text-secondary)]">
                    {children(node, me)}
                </blockquote>
            );
        case 'codeBlock':
            return (
                <pre className="overflow-x-auto rounded-md bg-[var(--bg-subtle)] p-2.5 font-mono text-xs wrap-normal">
                    {children(node, me)}
                </pre>
            );
        default:
            return null;
    }
}

function marked(node: ChatNode): ReactNode {
    const text = node.text ?? '';
    const marks = node.marks ?? [];
    const plain = !marks.some((mark) => mark.type === 'link' || mark.type === 'code');
    let shown: ReactNode = plain
        ? text.split(URL_PATTERN).map((part, index) =>
              index % 2 === 1 ? (
                  <a key={index} href={part} target="_blank" rel="noreferrer" className={LINK}>
                      {part}
                  </a>
              ) : (
                  part
              ),
          )
        : text;
    for (const mark of marks) {
        if (mark.type === 'bold') shown = <strong>{shown}</strong>;
        else if (mark.type === 'italic') shown = <em>{shown}</em>;
        else if (mark.type === 'strike') shown = <s>{shown}</s>;
        else if (mark.type === 'code') {
            shown = <code className="rounded bg-[var(--bg-subtle)] px-1 py-0.5 font-mono text-xs">{shown}</code>;
        } else if (mark.type === 'link' && typeof mark.attrs?.href === 'string') {
            shown = (
                <a href={mark.attrs.href} target="_blank" rel="noreferrer" className={LINK}>
                    {shown}
                </a>
            );
        }
    }
    return shown;
}
