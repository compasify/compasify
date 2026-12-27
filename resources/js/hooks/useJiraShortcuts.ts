import { router, usePage } from '@inertiajs/react';
import { useEffect, useRef } from 'react';
import type { SharedPageProps } from '@/types/auth';

function isEditableTarget(target: EventTarget | null): boolean {
    const el = target as HTMLElement | null;
    if (!el) return false;
    const tag = el.tagName?.toLowerCase();
    if (tag === 'input' || tag === 'textarea' || tag === 'select') return true;
    if (el.isContentEditable) return true;
    if (el.closest?.('[contenteditable="true"], [role="textbox"], .ProseMirror')) return true;
    return false;
}

function getActiveProjectIdFromUrl(url: string, fallbackProjectId?: number): number | undefined {
    const match = url.match(/\/projects\/(\d+)(?:\/|$|\?)/);
    if (match) return Number(match[1]);
    return fallbackProjectId;
}

export interface JiraShortcutHandlers {
    onOpenCommandPalette: () => void;
    onOpenCreate: () => void;
    onOpenShortcuts: () => void;
    enabled?: boolean;
}

export function useJiraShortcuts({
    onOpenCommandPalette,
    onOpenCreate,
    onOpenShortcuts,
    enabled = true,
}: JiraShortcutHandlers) {
    const { url, props } = usePage<SharedPageProps>();
    const chordRef = useRef<{ key: string; expiresAt: number } | null>(null);

    useEffect(() => {
        if (!enabled) return;

        const handleKeyDown = (e: KeyboardEvent) => {
            if (typeof e.key !== 'string') return;
            const keyLower = e.key.toLowerCase();

            // Cmd/Ctrl + K always opens Command Palette (even inside inputs)
            if ((e.metaKey || e.ctrlKey) && !e.altKey && keyLower === 'k') {
                e.preventDefault();
                chordRef.current = null;
                onOpenCommandPalette();
                return;
            }

            // Cmd/Ctrl + / always opens Keyboard Shortcuts (even inside inputs)
            if ((e.metaKey || e.ctrlKey) && !e.altKey && (e.key === '/' || e.code === 'Slash')) {
                e.preventDefault();
                chordRef.current = null;
                onOpenShortcuts();
                return;
            }

            // Never fire single-key or chord shortcuts inside editable elements
            if (isEditableTarget(e.target)) {
                return;
            }

            // Ignore if any system modifier is held (except Shift for '?')
            if (e.metaKey || e.ctrlKey || e.altKey) {
                return;
            }

            // A drawing editor uses the plain letters for its tools.
            if (e.key !== '?' && document.querySelector('[data-own-keys]')) return;

            const now = Date.now();
            const activeChord = chordRef.current && chordRef.current.expiresAt > now ? chordRef.current : null;

            if (activeChord?.key === 'g') {
                chordRef.current = null;
                const fallbackId = props.navProjects?.[0]?.id;
                const projectId = getActiveProjectIdFromUrl(url, fallbackId);

                if (keyLower === 'b') {
                    e.preventDefault();
                    router.visit(projectId ? `/projects/${projectId}/board` : '/projects');
                    return;
                }
                if (keyLower === 'l') {
                    e.preventDefault();
                    router.visit(projectId ? `/projects/${projectId}/backlog` : '/projects');
                    return;
                }
                if (keyLower === 'i') {
                    e.preventDefault();
                    router.visit('/issues');
                    return;
                }
                if (keyLower === 'w') {
                    e.preventDefault();
                    router.visit('/your-work');
                    return;
                }
                if (keyLower === 'p') {
                    e.preventDefault();
                    router.visit('/projects');
                    return;
                }
                if (keyLower === 'd') {
                    e.preventDefault();
                    router.visit('/dashboards');
                    return;
                }
            }

            if (keyLower === 'g' && !e.shiftKey) {
                chordRef.current = { key: 'g', expiresAt: now + 800 };
                return;
            }

            chordRef.current = null;

            if (e.key === '/') {
                e.preventDefault();
                onOpenCommandPalette();
                return;
            }

            if (e.key === '?') {
                e.preventDefault();
                onOpenShortcuts();
                return;
            }

            if (keyLower === 'c' && !e.shiftKey) {
                e.preventDefault();
                onOpenCreate();
            }
        };

        window.addEventListener('keydown', handleKeyDown);
        return () => window.removeEventListener('keydown', handleKeyDown);
    }, [enabled, onOpenCommandPalette, onOpenCreate, onOpenShortcuts, props.navProjects, url]);
}
