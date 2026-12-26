import { describe, expect, it } from 'vite-plus/test';
import { groupBlogPosts, withOpenPost, type BlogTreePost } from '../blogTree';

// Midday, so the month is the same in every time zone.
const post = (id: number, day: string | null): BlogTreePost => ({
    id,
    title: `Post ${id}`,
    published_at: day ? `${day}T12:00:00Z` : null,
    url: `/docs/${id}`,
});

describe('blog tree', () => {
    it('groups posts by year and month, newest first, with drafts apart', () => {
        const { drafts, years } = groupBlogPosts([
            post(1, '2025-12-10'),
            post(2, '2026-03-05'),
            post(3, null),
            post(4, '2026-12-20'),
            post(5, '2026-12-22'),
        ]);
        expect(drafts.map((p) => p.id)).toEqual([3]);
        expect(years.map((y) => [y.year, y.count, y.months.map((m) => [m.month, m.posts.map((p) => p.id)])])).toEqual([
            [
                2026,
                3,
                [
                    [12, [5, 4]],
                    [3, [2]],
                ],
            ],
            [2025, 1, [[12, [1]]]],
        ]);
    });

    it('moves the open post out of the drafts once it is published', () => {
        const open = { ...post(3, '2026-12-26'), title: 'Renamed' };
        const { drafts, years } = groupBlogPosts(withOpenPost([post(3, null)], open));
        expect(drafts).toEqual([]);
        expect(years[0].months[0].posts[0].title).toBe('Renamed');
    });

    it('adds an open post the list does not have yet', () => {
        expect(withOpenPost([post(1, '2026-12-01')], post(9, null)).map((p) => p.id)).toEqual([9, 1]);
    });
});
