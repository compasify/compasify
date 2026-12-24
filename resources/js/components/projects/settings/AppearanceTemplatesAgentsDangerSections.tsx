import { Link, router } from '@inertiajs/react';
import { Archive, ArchiveRestore, BookmarkPlus, Bot, Check, ExternalLink, SquareTerminal, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { ProjectIssueTemplatesPanel } from '@/components/issues/IssueTemplateSelector';
import { AgentRuntimePreference, type AgentRuntimeSetting } from '@/components/settings/AgentRuntimePreference';
import {
    SettingsBody,
    SettingsCard,
    SettingsField,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { isValidHexColor, PROJECT_BACKGROUND_PRESETS } from '@/components/shell/projectViews';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { IssueTemplateDto, IssueTypeDto, PriorityDto } from '@/types/issue';
import type { Project } from '@/types/org';

export function AppearanceSettingsSection({ project, canAdminister }: { project: Project; canAdminister: boolean }) {
    const { t } = useTranslation();
    const [customBgHex, setCustomBgHex] = useState(
        project.background && project.background.startsWith('#') ? project.background : '#0C66E4',
    );
    const [savingBg, setSavingBg] = useState(false);

    const applyBackground = (background: string | null) => {
        if (!canAdminister || savingBg) return;
        setSavingBg(true);
        router.patch(
            `/projects/${project.id}/settings`,
            { background },
            {
                preserveScroll: true,
                onSuccess: () => toast.success(t('projects.background.saved')),
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
                },
                onFinish: () => setSavingBg(false),
            },
        );
    };

    const submitCustomBackground = (e: React.FormEvent) => {
        e.preventDefault();
        if (!isValidHexColor(customBgHex)) {
            toast.error(t('projects.background.invalidHex'));
            return;
        }
        applyBackground(customBgHex.trim());
    };

    const tileClass = (selected: boolean) =>
        cn(
            'flex flex-col items-center gap-1.5 rounded-lg border p-2 text-xs transition-colors focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none',
            selected
                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]',
            canAdminister ? 'cursor-pointer' : 'opacity-60',
        );

    return (
        <SettingsCard title={t('projects.background.title')} data-testid="project-settings-background-card">
            <SettingsBody>
                <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4 md:grid-cols-6">
                    <button
                        type="button"
                        disabled={!canAdminister || savingBg}
                        aria-pressed={!project.background}
                        onClick={() => applyBackground(null)}
                        data-testid="settings-bg-preset-none"
                        className={tileClass(!project.background)}
                    >
                        <span className="h-8 w-full rounded border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)]" />
                        <span className="w-full truncate text-center">{t('projects.background.none')}</span>
                    </button>

                    {PROJECT_BACKGROUND_PRESETS.map((preset) => {
                        const selected = project.background === preset.key;
                        return (
                            <button
                                key={preset.key}
                                type="button"
                                disabled={!canAdminister || savingBg}
                                aria-pressed={selected}
                                onClick={() => applyBackground(preset.key)}
                                data-testid={`settings-bg-preset-${preset.key}`}
                                className={tileClass(selected)}
                            >
                                <span
                                    className="relative flex h-8 w-full items-center justify-center rounded border border-[var(--border-default)]"
                                    style={{ background: preset.swatch }}
                                >
                                    {selected && <Check className="size-3.5 text-white drop-shadow" />}
                                </span>
                                <span className="w-full truncate text-center">{t(preset.labelKey)}</span>
                            </button>
                        );
                    })}
                </div>
            </SettingsBody>

            {canAdminister && (
                <form onSubmit={submitCustomBackground} className="border-t border-[var(--border-subtle)] px-5 py-4">
                    <SettingsField id="settings-bg-hex" label={t('projects.background.customHex')} className="max-w-sm">
                        <div className="flex items-center gap-2">
                            <span
                                className="size-9 shrink-0 rounded-md border border-[var(--border-default)]"
                                style={{
                                    backgroundColor: isValidHexColor(customBgHex) ? customBgHex : 'transparent',
                                }}
                            />
                            <Input
                                id="settings-bg-hex"
                                value={customBgHex}
                                onChange={(e) => setCustomBgHex(e.target.value)}
                                placeholder={t('projects.background.customHexPlaceholder')}
                                className="font-mono"
                                data-testid="settings-bg-hex-input"
                            />
                            <Button
                                type="submit"
                                variant="outline"
                                disabled={savingBg}
                                data-testid="settings-bg-hex-submit"
                            >
                                {t('projects.background.applyCustom')}
                            </Button>
                        </div>
                    </SettingsField>
                </form>
            )}
        </SettingsCard>
    );
}

export function TemplatesSettingsSection({
    project,
    issueTemplates,
    issueTypes,
    priorities,
    canAdminister,
    onOpenSaveTemplate,
}: {
    project: Project;
    issueTemplates?: IssueTemplateDto[];
    issueTypes: IssueTypeDto[];
    priorities: PriorityDto[];
    canAdminister: boolean;
    onOpenSaveTemplate: () => void;
}) {
    const { t } = useTranslation();

    return (
        <div className="space-y-6">
            <ProjectIssueTemplatesPanel
                project={project}
                initialTemplates={issueTemplates}
                issueTypes={issueTypes}
                priorities={priorities}
                canManage={canAdminister}
            />

            {canAdminister && (
                <SettingsCard
                    title={t('projects.settingsHeaders.blueprintCardTitle')}
                    description={t('projects.settingsHeaders.blueprintCardDesc')}
                    action={
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={onOpenSaveTemplate}
                            data-testid="save-as-template-btn"
                        >
                            <BookmarkPlus className="size-4" />
                            {t('templates.saveAsTemplate')}
                        </Button>
                    }
                />
            )}
        </div>
    );
}

export function AgentsSettingsSection({
    project,
    agentRuntime,
    canAdminister,
    canManageAgents,
}: {
    project: Project;
    agentRuntime?: AgentRuntimeSetting;
    canAdminister: boolean;
    canManageAgents: boolean;
}) {
    const { t } = useTranslation();

    return (
        <div className="space-y-6">
            {agentRuntime && (
                <AgentRuntimePreference
                    key={String(agentRuntime.enabled)}
                    setting={agentRuntime}
                    scope="project"
                    endpoint={`/projects/${project.id}/settings/agent-runtime`}
                    canEdit={canAdminister}
                />
            )}

            {canAdminister && (agentRuntime?.available || canManageAgents) && (
                <SettingsCard>
                    <SettingsRows className="border-t-0">
                        {agentRuntime?.available && (
                            <SettingsRow
                                icon={SquareTerminal}
                                title={t('agentConsole.title')}
                                description={t('agentConsole.subtitle')}
                                actions={
                                    <OpenLink
                                        href={`/projects/${project.id}/agent-runs`}
                                        name={t('agentConsole.title')}
                                    />
                                }
                            />
                        )}
                        {canManageAgents && (
                            <SettingsRow
                                icon={Bot}
                                title={t('projects.agents.title')}
                                description={t('projects.agents.description')}
                                actions={
                                    <OpenLink
                                        href={`/projects/${project.id}/agents`}
                                        name={t('projects.agents.title')}
                                    />
                                }
                            />
                        )}
                    </SettingsRows>
                </SettingsCard>
            )}
        </div>
    );
}

function OpenLink({ href, name }: { href: string; name: string }) {
    const { t } = useTranslation();
    return (
        <Button variant="outline" size="sm" asChild>
            <Link href={href} aria-label={`${t('projects.apps.openApp')}: ${name}`}>
                {t('projects.apps.openApp')}
                <ExternalLink className="size-3.5" />
            </Link>
        </Button>
    );
}

export function DangerZoneSection({
    project,
    canAdminister,
    onToggleArchive,
    onOpenDelete,
}: {
    project: Project;
    canAdminister: boolean;
    onToggleArchive: () => void;
    onOpenDelete: () => void;
}) {
    const { t } = useTranslation();

    return (
        <div className="space-y-6">
            <SettingsCard
                title={t('projects.settingsHeaders.archiveCardTitle')}
                description={t('projects.settingsHeaders.archiveCardDesc')}
                action={
                    canAdminister && (
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={onToggleArchive}
                            data-testid="archive-project-btn"
                        >
                            {project.archived_at ? (
                                <ArchiveRestore className="size-4" />
                            ) : (
                                <Archive className="size-4" />
                            )}
                            {project.archived_at ? t('projects.restoreProject') : t('projects.archiveProject')}
                        </Button>
                    )
                }
            />

            {canAdminister && (
                <SettingsCard
                    danger
                    data-testid="project-danger-zone"
                    title={t('projects.deleteDialog.title')}
                    description={t('projects.deleteDialog.cardDesc')}
                    action={
                        <Button
                            type="button"
                            variant="destructive"
                            size="sm"
                            onClick={onOpenDelete}
                            data-testid="settings-delete-project-btn"
                        >
                            <Trash2 className="size-4" />
                            {t('projects.menu.deleteProject')}
                        </Button>
                    }
                />
            )}
        </div>
    );
}
