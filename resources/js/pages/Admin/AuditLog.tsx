import { Head, router } from '@inertiajs/react';
import { ChevronLeft, ChevronRight, Search, ShieldCheck } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import type { PaginatedResult } from '@/types/search';
import type { AuditLogDto } from '@/types/automation';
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
        <OrgAdminLayout>
            <Head title={t('platform.auditLog.title')} />
            <div className="mx-auto max-w-6xl space-y-5 p-6" data-testid="admin-audit-log-page">
                <div>
                    <h1 className="flex items-center gap-2 text-xl font-bold text-[var(--text-primary)]">
                        <ShieldCheck className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('platform.auditLog.title')}</span>
                    </h1>
                    <p className="mt-1 text-sm text-[var(--text-muted)]">{t('platform.auditLog.subtitle')}</p>
                </div>

                <form onSubmit={submit} className="flex flex-wrap items-center gap-3">
                    <div className="w-48">
                        <Select
                            value={category}
                            onValueChange={(val) => {
                                setCategory(val);
                                applyFilters(val, query, 1);
                            }}
                        >
                            <SelectTrigger aria-label={t('platform.auditLog.category')}>
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {CATEGORIES.map((cat) => (
                                    <SelectItem key={cat} value={cat}>
                                        {cat === 'all' ? t('platform.auditLog.allCategories') : cat}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                    <div className="relative flex-1 min-w-[220px] max-w-md">
                        <Search className="pointer-events-none absolute left-2.5 top-2.5 h-4 w-4 text-[var(--text-muted)]" />
                        <Input
                            value={query}
                            onChange={(e) => setQuery(e.target.value)}
                            placeholder={t('platform.auditLog.searchPlaceholder')}
                            className="pl-8"
                        />
                    </div>
                    <Button type="submit" variant="secondary">
                        {t('common.filter')}
                    </Button>
                </form>

                {logs.data.length === 0 ? (
                    <EmptyState
                        variant="audit"
                        title={t('platform.auditLog.empty')}
                        description={t('empty.audit.description')}
                    />
                ) : (
                    <Card>
                        <CardContent className="p-0">
                            <div className="max-h-[70vh] overflow-auto">
                                <table className="w-full text-left text-sm">
                                    <thead className="sticky top-0 z-10 border-b border-[var(--border-default)] bg-[var(--bg-subtle)] text-xs uppercase text-[var(--text-muted)]">
                                        <tr>
                                            <th className="px-4 py-2.5">{t('platform.auditLog.timestamp')}</th>
                                            <th className="px-4 py-2.5">{t('platform.auditLog.actor')}</th>
                                            <th className="px-4 py-2.5">{t('platform.auditLog.category')}</th>
                                            <th className="px-4 py-2.5">{t('platform.auditLog.action')}</th>
                                            <th className="px-4 py-2.5">{t('platform.auditLog.summary')}</th>
                                            <th className="px-4 py-2.5">{t('platform.auditLog.ip')}</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-default)]">
                                        {logs.data.map((entry) => (
                                            <tr key={entry.id} className="hover:bg-[var(--bg-subtle)]/40">
                                                <td
                                                    className="whitespace-nowrap px-4 font-mono text-xs text-[var(--text-muted)]"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    {new Date(entry.created_at).toLocaleString()}
                                                </td>
                                                <td
                                                    className="whitespace-nowrap px-4 text-xs text-[var(--text-primary)]"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    {entry.actor ? entry.actor.name : t('common.system')}
                                                </td>
                                                <td
                                                    className="whitespace-nowrap px-4"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    <Badge variant="outline" className="text-[11px]">
                                                        {entry.category}
                                                    </Badge>
                                                </td>
                                                <td
                                                    className="whitespace-nowrap px-4 font-mono text-xs text-[var(--text-primary)]"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    {entry.action}
                                                </td>
                                                <td
                                                    className="px-4 text-xs text-[var(--text-primary)]"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    <div>{entry.summary}</div>
                                                    {entry.target_type && (
                                                        <div className="font-mono text-[10px] text-[var(--text-muted)]">
                                                            {entry.target_type}
                                                            {entry.target_id ? ` #${entry.target_id}` : ''}
                                                        </div>
                                                    )}
                                                </td>
                                                <td
                                                    className="whitespace-nowrap px-4 font-mono text-xs text-[var(--text-muted)]"
                                                    style={{ paddingBlock: 'var(--density-row-py)' }}
                                                >
                                                    {entry.ip_address ?? '—'}
                                                </td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        </CardContent>
                    </Card>
                )}

                {logs.last_page > 1 && (
                    <div className="flex items-center justify-between text-xs text-[var(--text-muted)]">
                        <span>
                            {t('common.pageOf', {
                                page: logs.current_page,
                                total: logs.last_page,
                                count: logs.total,
                            })}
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
                                {t('common.previous')}
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={logs.current_page >= logs.last_page}
                                onClick={() => applyFilters(category, query, logs.current_page + 1)}
                            >
                                {t('common.next')}
                                <ChevronRight className="h-4 w-4" />
                            </Button>
                        </div>
                    </div>
                )}
            </div>
        </OrgAdminLayout>
    );
}
