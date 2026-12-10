import { Head, router } from '@inertiajs/react';
import { ChevronLeft, ChevronRight, Search, ShieldCheck } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { PaginatedResult } from '@/types/m3';
import type { AuditLogDto } from '@/types/m4';
import type { Organization } from '@/types/org';

const CATEGORIES = [
    'all',
    'permissions',
    'projects',
    'workflows',
    'security',
    'automation',
    'integrations',
    'importer',
    'webhooks',
];

export default function AdminAuditLog({
    logs,
    filters,
}: {
    organization: Organization;
    logs: PaginatedResult<AuditLogDto>;
    filters: { category: string; q: string };
}) {
    const { t } = useTranslation();
    const [category, setCategory] = useState(filters.category || 'all');
    const [query, setQuery] = useState(filters.q || '');

    const applyFilters = (nextCategory: string, nextQuery: string, page = 1) => {
        router.get(
            '/admin/audit-log',
            {
                ...(nextCategory !== 'all' ? { category: nextCategory } : {}),
                ...(nextQuery.trim() ? { q: nextQuery.trim() } : {}),
                page,
            },
            { preserveState: true, preserveScroll: true },
        );
    };

    const submit = (e: FormEvent) => {
        e.preventDefault();
        applyFilters(category, query, 1);
    };

    return (
        <AppShell>
            <Head title={t('m4.auditLog.title')} />
            <div className="mx-auto max-w-6xl space-y-5 p-6" data-testid="admin-audit-log-page">
                <div>
                    <h1 className="flex items-center gap-2 text-xl font-bold text-[var(--text-primary)]">
                        <ShieldCheck className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('m4.auditLog.title')}</span>
                    </h1>
                    <p className="mt-1 text-sm text-[var(--text-muted)]">{t('m4.auditLog.subtitle')}</p>
                </div>

                <form onSubmit={submit} className="flex flex-wrap items-center gap-3">
                    <select
                        aria-label={t('m4.auditLog.category')}
                        value={category}
                        onChange={(e) => {
                            const val = e.target.value;
                            setCategory(val);
                            applyFilters(val, query, 1);
                        }}
                        className="h-9 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 text-sm text-[var(--text-primary)]"
                    >
                        {CATEGORIES.map((cat) => (
                            <option key={cat} value={cat}>
                                {cat === 'all' ? 'All Categories' : cat}
                            </option>
                        ))}
                    </select>
                    <div className="relative flex-1 min-w-[220px] max-w-md">
                        <Search className="pointer-events-none absolute left-2.5 top-2.5 h-4 w-4 text-[var(--text-muted)]" />
                        <Input
                            value={query}
                            onChange={(e) => setQuery(e.target.value)}
                            placeholder="Search summary or action..."
                            className="pl-8"
                        />
                    </div>
                    <Button type="submit" variant="secondary">
                        Filter
                    </Button>
                </form>

                <Card>
                    <CardContent className="p-0">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-subtle)] text-xs uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">Timestamp</th>
                                        <th className="px-4 py-2.5">{t('m4.auditLog.actor')}</th>
                                        <th className="px-4 py-2.5">{t('m4.auditLog.category')}</th>
                                        <th className="px-4 py-2.5">{t('m4.auditLog.action')}</th>
                                        <th className="px-4 py-2.5">{t('m4.auditLog.summary')}</th>
                                        <th className="px-4 py-2.5">IP</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-default)]">
                                    {logs.data.length === 0 ? (
                                        <tr>
                                            <td colSpan={6} className="px-4 py-10 text-center text-[var(--text-muted)]">
                                                No audit events recorded matching your filters.
                                            </td>
                                        </tr>
                                    ) : (
                                        logs.data.map((entry) => (
                                            <tr key={entry.id} className="hover:bg-[var(--bg-subtle)]/40">
                                                <td className="whitespace-nowrap px-4 py-2.5 font-mono text-xs text-[var(--text-muted)]">
                                                    {new Date(entry.created_at).toLocaleString()}
                                                </td>
                                                <td className="whitespace-nowrap px-4 py-2.5 text-xs text-[var(--text-primary)]">
                                                    {entry.actor ? entry.actor.name : 'System'}
                                                </td>
                                                <td className="whitespace-nowrap px-4 py-2.5">
                                                    <Badge variant="outline" className="text-[11px]">
                                                        {entry.category}
                                                    </Badge>
                                                </td>
                                                <td className="whitespace-nowrap px-4 py-2.5 font-mono text-xs text-[var(--text-primary)]">
                                                    {entry.action}
                                                </td>
                                                <td className="px-4 py-2.5 text-xs text-[var(--text-primary)]">
                                                    <div>{entry.summary}</div>
                                                    {entry.target_type && (
                                                        <div className="font-mono text-[10px] text-[var(--text-muted)]">
                                                            {entry.target_type}
                                                            {entry.target_id ? ` #${entry.target_id}` : ''}
                                                        </div>
                                                    )}
                                                </td>
                                                <td className="whitespace-nowrap px-4 py-2.5 font-mono text-xs text-[var(--text-muted)]">
                                                    {entry.ip_address ?? '—'}
                                                </td>
                                            </tr>
                                        ))
                                    )}
                                </tbody>
                            </table>
                        </div>
                    </CardContent>
                </Card>

                {logs.last_page > 1 && (
                    <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
                        <span>
                            Page {logs.current_page} of {logs.last_page} ({logs.total} events)
                        </span>
                        <div className="flex items-center gap-2">
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={logs.current_page <= 1}
                                onClick={() => applyFilters(category, query, logs.current_page - 1)}
                            >
                                <ChevronLeft className="h-4 w-4" />
                                Prev
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={logs.current_page >= logs.last_page}
                                onClick={() => applyFilters(category, query, logs.current_page + 1)}
                            >
                                Next
                                <ChevronRight className="h-4 w-4" />
                            </Button>
                        </div>
                    </div>
                )}
            </div>
        </AppShell>
    );
}
