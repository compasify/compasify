import { Head, router } from '@inertiajs/react';
import { ChevronLeft, ChevronRight, FileCode2, Search } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsFooter,
    SettingsPageHeader,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { type TranslationKey, useTranslation } from '@/i18n';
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
    const { t, locale } = useTranslation();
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

    const categoryLabel = (value: string) => {
        const key = `platform.auditLog.categories.${value}`;
        const label = t(key as TranslationKey);
        return label === key ? value : label;
    };

    const submit = (e: FormEvent) => {
        e.preventDefault();
        applyFilters(category, query, 1);
    };

    return (
        <OrgAdminLayout>
            <Head title={t('platform.auditLog.title')} />
            <div data-testid="admin-audit-log-page">
                <SettingsPageHeader
                    icon={FileCode2}
                    title={t('platform.auditLog.title')}
                    subtitle={t('platform.auditLog.subtitle')}
                />

                <SettingsCard>
                    <form onSubmit={submit} className="flex flex-wrap items-center gap-2 px-5 py-4">
                        <div className="w-full sm:w-48">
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
                                            {cat === 'all' ? t('platform.auditLog.allCategories') : categoryLabel(cat)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="relative min-w-0 flex-1 basis-40">
                            <Search className="pointer-events-none absolute top-2.5 left-2.5 h-4 w-4 text-[var(--text-muted)]" />
                            <Input
                                value={query}
                                onChange={(e) => setQuery(e.target.value)}
                                placeholder={t('platform.auditLog.searchPlaceholder')}
                                aria-label={t('platform.auditLog.searchPlaceholder')}
                                className="pl-8"
                            />
                        </div>
                        <Button type="submit" variant="secondary">
                            {t('common.filter')}
                        </Button>
                    </form>

                    {logs.data.length === 0 ? (
                        <SettingsEmpty data-testid="empty-state-audit">{t('platform.auditLog.empty')}</SettingsEmpty>
                    ) : (
                        <SettingsTable className="max-h-[70vh] overflow-y-auto [&_table]:min-w-[40rem] [&_td]:py-[var(--density-row-py)] [&_td]:align-top [&_td]:text-xs [&_thead]:sticky [&_thead]:top-0 [&_thead]:z-10">
                            <table>
                                <thead>
                                    <tr>
                                        <th>{t('platform.auditLog.timestamp')}</th>
                                        <th>{t('platform.auditLog.actor')}</th>
                                        <th>{t('platform.auditLog.category')}</th>
                                        <th>{t('platform.auditLog.summary')}</th>
                                        <th>{t('platform.auditLog.ip')}</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {logs.data.map((entry) => (
                                        <tr key={entry.id}>
                                            <td className="whitespace-nowrap text-[var(--text-muted)] tabular-nums">
                                                {new Date(entry.created_at).toLocaleString(locale)}
                                            </td>
                                            <td className="text-[var(--text-primary)]">
                                                {entry.actor ? entry.actor.name : t('common.system')}
                                            </td>
                                            <td className="whitespace-nowrap text-[var(--text-secondary)]">
                                                {categoryLabel(entry.category)}
                                            </td>
                                            <td className="min-w-48 text-[var(--text-primary)] wrap-anywhere">
                                                <div>{entry.summary}</div>
                                                <div className="mt-0.5 font-mono text-[11px] text-[var(--text-muted)]">
                                                    {entry.action}
                                                    {entry.target_type && ` · ${entry.target_type}`}
                                                    {entry.target_type && entry.target_id ? ` #${entry.target_id}` : ''}
                                                </div>
                                            </td>
                                            <td className="font-mono whitespace-nowrap text-[var(--text-muted)]">
                                                {entry.ip_address ?? '—'}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </SettingsTable>
                    )}

                    {logs.last_page > 1 && (
                        <SettingsFooter>
                            <span className="mr-auto text-xs text-[var(--text-muted)]">
                                {t('common.pageOf', {
                                    page: logs.current_page,
                                    total: logs.last_page,
                                    count: logs.total,
                                })}
                            </span>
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
                        </SettingsFooter>
                    )}
                </SettingsCard>
            </div>
        </OrgAdminLayout>
    );
}
