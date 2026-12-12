import { Head, Link } from '@inertiajs/react';
import { ExternalLink } from 'lucide-react';
import { EmptyState } from '@/components/empty/EmptyState';
import { PluginIcon } from '@/components/integrations/PluginUiSlotRenderer';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UiSlotPayload } from '@/types/integrations';
import type { Project } from '@/types/org';

function isInternalUrl(url: string): boolean {
    return url.startsWith('/') && !url.startsWith('//');
}

function mapBadgeVariant(
    variant?: string | null,
): 'default' | 'primary' | 'success' | 'warning' | 'danger' | 'outline' {
    switch ((variant || '').toLowerCase()) {
        case 'success':
            return 'success';
        case 'warning':
            return 'warning';
        case 'danger':
            return 'danger';
        case 'primary':
            return 'primary';
        case 'outline':
            return 'outline';
        default:
            return 'default';
    }
}

export default function ProjectPluginTab({
    project,
    pluginId,
    slotPayload = null,
}: {
    project: Project;
    pluginId?: string;
    slotPayload?: UiSlotPayload | null;
}) {
    const { t } = useTranslation();
    const title = slotPayload?.title || pluginId || t('integrations.slots.defaultAppTitle');

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${title}`} />
            <div
                className="space-y-5"
                data-testid={`project-plugin-tab-${slotPayload?.plugin_id ?? pluginId ?? 'app'}`}
            >
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex items-center gap-2.5">
                        <PluginIcon icon={slotPayload?.icon} className="h-5 w-5 text-[var(--accent-fg)]" />
                        <div>
                            <h1 className="text-xl font-bold text-[var(--text-primary)]">{title}</h1>
                            <p className="text-xs text-[var(--text-muted)]">
                                {project.key} · {project.name}
                            </p>
                        </div>
                        {slotPayload?.badge && (
                            <Badge variant="outline" className="text-xs">
                                {slotPayload.badge}
                            </Badge>
                        )}
                    </div>

                    {slotPayload?.action_url && (
                        <Button variant="outline" size="sm" asChild>
                            {isInternalUrl(slotPayload.action_url) ? (
                                <Link href={slotPayload.action_url}>{t('integrations.slots.openExternal')}</Link>
                            ) : (
                                <a href={slotPayload.action_url} target="_blank" rel="noreferrer">
                                    <span>{t('integrations.slots.openExternal')}</span>
                                    <ExternalLink className="ml-1.5 h-3.5 w-3.5" />
                                </a>
                            )}
                        </Button>
                    )}
                </div>

                {!slotPayload ? (
                    <EmptyState variant="generic" title={title} description={t('integrations.slots.pluginTabError')} />
                ) : slotPayload.items.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={title}
                        description={slotPayload.empty_message || t('integrations.slots.pluginTabEmpty')}
                    />
                ) : (
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-sm">{title}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-2">
                            {slotPayload.items.map((item) => {
                                const inner = (
                                    <div className="flex items-center justify-between gap-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5 hover:bg-[var(--bg-hover)]">
                                        <div className="min-w-0">
                                            <p className="truncate text-sm font-medium text-[var(--text-primary)]">
                                                {item.label}
                                            </p>
                                            {item.sublabel && (
                                                <p className="truncate text-xs text-[var(--text-muted)]">
                                                    {item.sublabel}
                                                </p>
                                            )}
                                        </div>
                                        <div className="flex shrink-0 items-center gap-2">
                                            {item.badge && (
                                                <Badge variant={mapBadgeVariant(item.badge_variant)}>
                                                    {item.badge}
                                                </Badge>
                                            )}
                                            {item.url && !isInternalUrl(item.url) && (
                                                <ExternalLink className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                            )}
                                        </div>
                                    </div>
                                );

                                if (!item.url) return <div key={item.id}>{inner}</div>;
                                return isInternalUrl(item.url) ? (
                                    <Link key={item.id} href={item.url} className="block">
                                        {inner}
                                    </Link>
                                ) : (
                                    <a key={item.id} href={item.url} target="_blank" rel="noreferrer" className="block">
                                        {inner}
                                    </a>
                                );
                            })}
                        </CardContent>
                    </Card>
                )}
            </div>
        </ProjectLayout>
    );
}
