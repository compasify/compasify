import { useEffect, useRef, useState } from 'react';
import { apiRequest } from '@/lib/http';
import { type MessageReferences, referencesOf } from './references';
import type { ChatMessage, IssueCard, PageCard } from './types';

const CHUNK = 40;

export interface Cards {
    issues: Record<string, IssueCard>;
    issuesById: Record<number, IssueCard>;
    pages: Record<number, PageCard>;
}

/** Cards for the issues and pages in these messages. What the person may not see has no card. */
export function usePreviews(messages: ChatMessage[]): Cards {
    const [cards, setCards] = useState<Cards>({ issues: {}, issuesById: {}, pages: {} });
    const asked = useRef(new Set<string>());

    useEffect(() => {
        const keys: string[] = [];
        const ids: number[] = [];
        const pages: number[] = [];
        const once = <T extends string | number>(kind: string, value: T, into: T[]) => {
            const name = `${kind}:${value}`;
            if (asked.current.has(name)) return;
            asked.current.add(name);
            into.push(value);
        };
        for (const message of messages) {
            if (message.deleted) continue;
            const found = referencesOf(message.body, window.location.origin);
            found.issueKeys.forEach((key) => once('key', key, keys));
            found.pageIds.forEach((id) => once('page', id, pages));
            message.issue_ids.forEach((id) => once('issue', id, ids));
        }
        const longest = Math.max(keys.length, ids.length, pages.length);
        for (let from = 0; from < longest; from += CHUNK) {
            const part = <T>(list: T[]) => list.slice(from, from + CHUNK);
            const names = [
                ...part(keys).map((key) => `key:${key}`),
                ...part(ids).map((id) => `issue:${id}`),
                ...part(pages).map((id) => `page:${id}`),
            ];
            void apiRequest<{ issues: IssueCard[]; pages: PageCard[] }>('/chat/previews', {
                method: 'POST',
                body: { issue_keys: part(keys), issue_ids: part(ids), page_ids: part(pages) },
            }).then((res) => {
                if (!res.ok || !res.data) {
                    names.forEach((name) => asked.current.delete(name));
                    return;
                }
                const { issues, pages: found } = res.data;
                if (issues.length === 0 && found.length === 0) return;
                setCards((now) => ({
                    issues: {
                        ...now.issues,
                        ...Object.fromEntries(issues.map((card) => [card.asked_key ?? card.key, card])),
                    },
                    issuesById: { ...now.issuesById, ...Object.fromEntries(issues.map((card) => [card.id, card])) },
                    pages: { ...now.pages, ...Object.fromEntries(found.map((card) => [card.id, card])) },
                }));
            });
        }
    }, [messages]);

    return cards;
}

export function cardsOf(message: ChatMessage, references: MessageReferences, cards: Cards) {
    const issues = [
        ...references.issueKeys.map((key) => cards.issues[key]),
        ...message.issue_ids.map((id) => cards.issuesById[id]),
    ].filter((card): card is IssueCard => card !== undefined);
    return {
        issues: [...new Map(issues.map((card) => [card.id, card])).values()],
        pages: references.pageIds.map((id) => cards.pages[id]).filter((card) => card !== undefined),
    };
}
