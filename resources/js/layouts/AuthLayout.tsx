import { usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { LocaleToggle } from '@/components/shell/LocaleToggle';
import { ThemeToggle } from '@/components/shell/ThemeToggle';
import { useTheme } from '@/hooks/useTheme';
import type { SharedPageProps } from '@/types/auth';

export function AuthLayout({ children }: { children: ReactNode }) {
    useTheme();
    const { props } = usePage<SharedPageProps>();

    return (
        <div className="min-h-screen flex flex-col bg-[var(--bg-surface)] text-[var(--text-primary)]">
            <header className="flex items-center justify-between px-6 py-4">
                <div className="flex items-center gap-2.5">
                    <span className="flex h-8 w-8 items-center justify-center rounded-md bg-[var(--accent-primary)] text-xs font-extrabold text-white">
                        JC
                    </span>
                    <span className="text-base font-bold tracking-tight">{props.appName || 'Compasify'}</span>
                </div>
                <div className="flex items-center gap-1.5">
                    <LocaleToggle />
                    <ThemeToggle />
                </div>
            </header>

            <main className="flex flex-1 items-center justify-center px-4 py-8">
                <div className="w-full max-w-md rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-7 shadow-sm">
                    {props.status && (
                        <div
                            role="status"
                            className="mb-4 rounded-md border border-[var(--border-default)] bg-[var(--accent-subtle)] px-3.5 py-2.5 text-xs font-medium text-[var(--accent-fg)]"
                        >
                            {props.status}
                        </div>
                    )}
                    {children}
                </div>
            </main>
        </div>
    );
}
