import { Link } from '@inertiajs/react';
import {
    Activity,
    BookOpen,
    ExternalLink,
    GitBranch,
    KeyRound,
    Mail,
    MessageSquare,
    Plug,
    Puzzle,
    Shield,
} from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { SandboxedAppFrame } from './SandboxedAppFrame';
import { TestCasesPanel } from './TestCasesPanel';
import type { ExtensionSlotKind, UiSlotPayload } from '@/types/integrations';

export function PluginIcon({ icon, className = 'h-3.5 w-3.5' }: { icon?: string | null; className?: string }) {
    const key = (icon || '').toLowerCase();
    if (key.includes('book') || key.includes('wiki') || key.includes('doc')) {
        return <BookOpen className={className} />;
    }
    if (key.includes('git') || key.includes('scm') || key.includes('branch')) {
        return <GitBranch className={className} />;
    }
    if (key.includes('chat') || key.includes('message') || key.includes('slack')) {
        return <MessageSquare className={className} />;
    }
    if (key.includes('mail') || key.includes('email')) {
        return <Mail className={className} />;
    }
    if (key.includes('shield') || key.includes('oidc') || key.includes('ldap') || key.includes('auth')) {
        return <Shield className={className} />;
    }
    if (key.includes('key') || key.includes('oauth')) {
        return <KeyRound className={className} />;
    }
    if (key.includes('monitor') || key.includes('activity') || key.includes('sentry')) {
        return <Activity className={className} />;
    }
    if (key.includes('plug')) {
        return <Plug className={className} />;
    }
    return <Puzzle className={className} />;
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

function isInternalUrl(url: string): boolean {
    return url.startsWith('/') && !url.startsWith('//');
}

export function PluginIssueActionItems({ slots }: { slots: UiSlotPayload[] }) {
    const actionSlots = slots.filter((s) => s.kind === 'issue_action_item');
    if (actionSlots.length === 0) return null;

    return (
        <>
            {actionSlots.map((slot) => {
                const targetUrl = slot.action_url || slot.items[0]?.url;
                if (!targetUrl) return null;

                return (
                    <Button
                        key={`${slot.plugin_id}:${slot.slot_id}`}
                        type="button"
                        variant="outline"
                        size="sm"
                        asChild
                        data-testid={`plugin-action-${slot.plugin_id}-${slot.slot_id}`}
                        className="h-8 gap-1.5 text-xs"
                    >
                        {isInternalUrl(targetUrl) ? (
                            <Link href={targetUrl}>
                                <PluginIcon icon={slot.icon} className="h-3.5 w-3.5" />
                                <span>{slot.title}</span>
                            </Link>
                        ) : (
                            <a href={targetUrl} target="_blank" rel="noreferrer">
                                <PluginIcon icon={slot.icon} className="h-3.5 w-3.5" />
                                <span>{slot.title}</span>
                                <ExternalLink className="h-3 w-3 opacity-70" />
                            </a>
                        )}
                    </Button>
                );
            })}
        </>
    );
}

type IssueContext = {
    issue: number;
    actor: number;
    organization: number;
    project: number;
    canEdit: boolean;
};

export function PluginIssueDetailPanels({ slots, context }: { slots: UiSlotPayload[]; context?: IssueContext }) {
    const sandboxedSlots = slots.filter(
        (s) =>
            (s.kind === 'issue_detail_panel' || s.kind === 'interactive_tool_ui') &&
            typeof s.metadata?.resource_uri === 'string' &&
            s.metadata.resource_uri.length > 0,
    );
    const legacySlots = slots.filter((s) => !sandboxedSlots.includes(s));

    return (
        <>
            <LegacyIssuePanels slots={legacySlots} />
            {context && sandboxedSlots.length > 0 && (
                <div className="space-y-3 pt-2" data-testid="sandboxed-issue-detail-panels">
                    {sandboxedSlots.map((slot) => (
                        <SandboxedAppFrame
                            key={`${slot.plugin_id}:${slot.slot_id}`}
                            appId={slot.plugin_id}
                            title={slot.title}
                            slot={slot.kind as ExtensionSlotKind}
                            resourceUri={
                                typeof slot.metadata?.resource_uri === 'string' ? slot.metadata.resource_uri : ''
                            }
                            srcDoc={typeof slot.metadata?.src_doc === 'string' ? slot.metadata.src_doc : undefined}
                            context={{
                                organizationId: context.organization,
                                projectId: context.project,
                                issueId: context.issue,
                                actorId: context.actor,
                                canEdit: context.canEdit,
                            }}
                        />
                    ))}
                </div>
            )}
            {context && (
                <TestCasesPanel
                    key={[context.organization, context.project, context.issue, context.actor, context.canEdit].join(
                        ':',
                    )}
                    issue={context.issue}
                    actor={context.actor}
                    canEdit={context.canEdit}
                />
            )}
        </>
    );
}

function LegacyIssuePanels({ slots }: { slots: UiSlotPayload[] }) {
    const { t } = useTranslation();
    const panelSlots = slots.filter((s) => s.kind === 'issue_detail_panel');
    if (panelSlots.length === 0) return null;

    return (
        <div className="space-y-4" data-testid="plugin-issue-detail-panels">
            {panelSlots.map((slot) => (
                <div
                    key={`${slot.plugin_id}:${slot.slot_id}`}
                    className="border-t border-[var(--border-subtle)] pt-3 space-y-2.5"
                    data-testid={`plugin-panel-${slot.plugin_id}-${slot.slot_id}`}
                >
                    <div className="flex items-center justify-between gap-2">
                        <span className="flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                            <PluginIcon icon={slot.icon} className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                            <span>{slot.title}</span>
                        </span>
                        <div className="flex items-center gap-1.5">
                            {slot.badge && (
                                <Badge variant="outline" className="text-[10px]">
                                    {slot.badge}
                                </Badge>
                            )}
                            {slot.action_url &&
                                (isInternalUrl(slot.action_url) ? (
                                    <Link
                                        href={slot.action_url}
                                        className="text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                                    >
                                        {t('integrations.slots.openExternal')}
                                    </Link>
                                ) : (
                                    <a
                                        href={slot.action_url}
                                        target="_blank"
                                        rel="noreferrer"
                                        className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                                    >
                                        <span>{t('integrations.slots.openExternal')}</span>
                                        <ExternalLink className="h-3 w-3" />
                                    </a>
                                ))}
                        </div>
                    </div>

                    {slot.items.length === 0 ? (
                        <p className="text-xs text-[var(--text-muted)]">
                            {slot.empty_message || t('integrations.slots.noIssuePanels')}
                        </p>
                    ) : (
                        <div className="space-y-1.5 text-xs">
                            {slot.items.map((item) => {
                                const content = (
                                    <div className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 hover:bg-[var(--bg-hover)]">
                                        <div className="min-w-0">
                                            <p className="truncate font-medium text-[var(--text-primary)]">
                                                {item.label}
                                            </p>
                                            {item.sublabel && (
                                                <p className="truncate text-[11px] text-[var(--text-muted)]">
                                                    {item.sublabel}
                                                </p>
                                            )}
                                        </div>
                                        <div className="flex shrink-0 items-center gap-1.5">
                                            {item.badge && (
                                                <Badge
                                                    variant={mapBadgeVariant(item.badge_variant)}
                                                    className="text-[10px]"
                                                >
                                                    {item.badge}
                                                </Badge>
                                            )}
                                            {item.url && !isInternalUrl(item.url) && (
                                                <ExternalLink className="h-3 w-3 text-[var(--text-muted)]" />
                                            )}
                                        </div>
                                    </div>
                                );

                                if (!item.url) {
                                    return <div key={item.id}>{content}</div>;
                                }
                                return isInternalUrl(item.url) ? (
                                    <Link key={item.id} href={item.url} className="block">
                                        {content}
                                    </Link>
                                ) : (
                                    <a key={item.id} href={item.url} target="_blank" rel="noreferrer" className="block">
                                        {content}
                                    </a>
                                );
                            })}
                        </div>
                    )}
                </div>
            ))}
        </div>
    );
}
