import type { ChatNode } from './types';

const ISSUE_KEY = /(?<![A-Za-z0-9/_-])[A-Z][A-Z0-9]{1,9}-[1-9]\d*(?![A-Za-z0-9_-])/g;
const URL_IN_TEXT = /https?:\/\/[^\s<>"']+/g;
const MAX_CARDS = 5;

export interface MessageReferences {
    issueKeys: string[];
    pageIds: number[];
}

/** The name a mention was written with. */
export function mentionLabel(node: ChatNode): string {
    return typeof node.attrs?.label === 'string' ? node.attrs.label : '';
}

function visit(node: ChatNode, onText: (text: string, href: string | null) => void) {
    if (node.type === 'codeBlock') return;
    if (node.type === 'text' && node.text && !node.marks?.some((mark) => mark.type === 'code')) {
        const link = node.marks?.find((mark) => mark.type === 'link');
        onText(node.text, typeof link?.attrs?.href === 'string' ? link.attrs.href : null);
    }
    node.content?.forEach((child) => visit(child, onText));
}

/** The issues and pages a message points at, by key or by an address in this application. */
export function referencesOf(body: ChatNode | null, origin: string): MessageReferences {
    const issueKeys = new Set<string>();
    const pageIds = new Set<number>();
    const readUrl = (raw: string) => {
        let url: URL;
        try {
            url = new URL(raw, origin);
        } catch {
            return;
        }
        if (url.origin !== origin) return;
        const issue = url.pathname.match(/^\/browse\/([A-Za-z][A-Za-z0-9]{1,9}-\d+)\/?$/);
        if (issue) issueKeys.add(issue[1].toUpperCase());
        const page = url.pathname.match(/^\/docs\/(\d+)\/?$/);
        if (page) pageIds.add(Number(page[1]));
    };
    if (body) {
        visit(body, (text, href) => {
            if (href) return readUrl(href);
            for (const [url] of text.matchAll(URL_IN_TEXT)) readUrl(url);
            for (const [key] of text.replace(URL_IN_TEXT, ' ').matchAll(ISSUE_KEY)) issueKeys.add(key);
        });
    }
    return { issueKeys: [...issueKeys].slice(0, MAX_CARDS), pageIds: [...pageIds].slice(0, MAX_CARDS) };
}

const BLOCKS = new Set(['paragraph', 'codeBlock', 'listItem', 'blockquote']);

/** The words of a message without formatting. */
export function plainText(body: ChatNode | null): string {
    const read = (node: ChatNode): string => {
        if (node.type === 'text') return node.text ?? '';
        if (node.type === 'hardBreak') return '\n';
        if (node.type === 'mention') return `@${mentionLabel(node)}`;
        const inner = (node.content ?? []).map(read).join('');
        return BLOCKS.has(node.type) ? `${inner}\n` : inner;
    };
    return body
        ? read(body)
              .replace(/\n{2,}/g, '\n')
              .trim()
        : '';
}

/** A message with only text and links, as an issue description that notifies nobody. */
export function withoutMentions(body: ChatNode): ChatNode {
    if (body.type === 'mention') return { type: 'text', text: `@${mentionLabel(body)}` };
    return body.content ? { ...body, content: body.content.map(withoutMentions) } : body;
}
