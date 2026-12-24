import { createLucideIcon } from 'lucide-react';
import { useId } from 'react';

/** Outline version of `DocsIcon` for navigation, tabs and buttons, where the neighbours are outline icons. */
export const DocsLineIcon = createLucideIcon('compasify-docs', [
    ['rect', { x: '3', y: '7', width: '13', height: '14', rx: '3', key: 'front' }],
    ['path', { d: 'M8 3h10a3 3 0 0 1 3 3v11', key: 'back' }],
    ['path', { d: 'M7 12h5', key: 'line-1' }],
    ['path', { d: 'M7 16h3', key: 'line-2' }],
]);

/** Compasify Docs product mark: two stacked pages in the brand blues, legible from 14px. */
export function DocsIcon({ className }: { className?: string }) {
    const id = useId();
    const frontId = `compasify-docs-front-${id}`;
    return (
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
            <defs>
                <linearGradient id={frontId} x1="2" y1="6" x2="18" y2="23" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="#2684FF" />
                    <stop offset="52%" stopColor="#0C66E4" />
                    <stop offset="100%" stopColor="#0052CC" />
                </linearGradient>
            </defs>
            <rect x="7" y="1" width="16" height="18" rx="4.5" fill="#85B8FF" />
            <rect x="1" y="5" width="17" height="18" rx="4.5" fill={`url(#${frontId})`} />
            <path d="M5.5 11h8M5.5 14.5h8M5.5 18h4.5" stroke="#FFFFFF" strokeWidth="2" strokeLinecap="round" />
        </svg>
    );
}

/** A single page without its own emoji: the flat companion of `DocsIcon`. */
export function DocPageIcon({ className }: { className?: string }) {
    return (
        <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
            <rect x="3" y="2" width="18" height="20" rx="5" fill="var(--brand-400)" />
            <path d="M8 8h8M8 12h8M8 16h4" stroke="#FFFFFF" strokeWidth="2" strokeLinecap="round" />
        </svg>
    );
}
