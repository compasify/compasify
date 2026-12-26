export type BlogTreePost = {
    id: number;
    title: string;
    icon_emoji?: string | null;
    published_at?: string | null;
    url: string;
};

export type BlogMonth = { key: string; month: number; posts: BlogTreePost[] };
export type BlogYear = { key: string; year: number; count: number; months: BlogMonth[] };

/** Drafts apart, then published posts by year and month of the reader's calendar, newest first. */
export function groupBlogPosts(posts: BlogTreePost[]): { drafts: BlogTreePost[]; years: BlogYear[] } {
    const drafts = posts.filter((post) => !post.published_at);
    const published = posts
        .filter((post) => post.published_at)
        .sort((a, b) => Date.parse(b.published_at!) - Date.parse(a.published_at!) || b.id - a.id);

    const years: BlogYear[] = [];
    for (const post of published) {
        const date = new Date(post.published_at!);
        const yearKey = String(date.getFullYear());
        const monthKey = `${yearKey}-${date.getMonth() + 1}`;
        let year = years.at(-1);
        if (year?.key !== yearKey) {
            year = { key: yearKey, year: date.getFullYear(), count: 0, months: [] };
            years.push(year);
        }
        let month = year.months.at(-1);
        if (month?.key !== monthKey) {
            month = { key: monthKey, month: date.getMonth() + 1, posts: [] };
            year.months.push(month);
        }
        month.posts.push(post);
        year.count += 1;
    }
    return { drafts, years };
}

/** Puts the open post's current title and date over what the list was loaded with. */
export function withOpenPost(posts: BlogTreePost[], open: BlogTreePost | null): BlogTreePost[] {
    if (!open) return posts;
    return posts.some((post) => post.id === open.id)
        ? posts.map((post) => (post.id === open.id ? { ...post, ...open } : post))
        : [open, ...posts];
}
