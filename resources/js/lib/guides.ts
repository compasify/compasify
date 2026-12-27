import type { Locale } from '@/types/auth';

const DEFAULT_GUIDES_URL = 'https://docs.compasify.com';

/** Set to true once the guides are online at the default address. Until then links to it stay on the page. */
const DEFAULT_GUIDES_ONLINE = false;

type GuideLink = { href: string; target?: '_blank'; rel?: string };

export function guideLink(guidesUrl: string | undefined, locale: Locale, slug = ''): GuideLink {
    const base = (guidesUrl || DEFAULT_GUIDES_URL).replace(/\/+$/, '');
    if (base === DEFAULT_GUIDES_URL && !DEFAULT_GUIDES_ONLINE) return { href: '#' };

    return {
        href: `${base}/${locale === 'vi' ? 'vi/' : ''}${slug}`,
        target: '_blank',
        rel: 'noopener noreferrer',
    };
}
