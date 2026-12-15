import { Link, router } from '@inertiajs/react';
import { Archive, ArchiveRestore, BookmarkPlus, Bot, Check, ExternalLink, Palette, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { ProjectIssueTemplatesPanel } from '@/components/issues/IssueTemplateSelector';
import { AgentRuntimePreference, type AgentRuntimeSetting } from '@/components/settings/AgentRuntimePreference';
import { isValidHexColor, PROJECT_BACKGROUND_PRESETS } from '@/components/shell/projectViews';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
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

    return (
        <Card data-testid="project-settings-background-card">
            <CardHeader>
                <CardTitle className="flex items-center gap-2 text-base">
                    <Palette className="size-4 text-[var(--accent-fg)]" />
                    <span>{t('projects.background.title')}</span>
                </CardTitle>
                <CardDescription>{t('projects.background.desc')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-5">
                <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4 md:grid-cols-6">
                    <button
                        type="button"
                        disabled={!canAdminister || savingBg}
                        onClick={() => applyBackground(null)}
                        data-testid="settings-bg-preset-none"
                        className={`flex flex-col items-center gap-1.5 rounded-lg border p-2 text-xs transition-colors ${
                            !project.background
                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                                : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                        } ${canAdminister ? 'cursor-pointer' : 'opacity-60'}`}
                    >
                        <span className="h-8 w-full rounded border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)]" />
                        <span className="w-full truncate text-center text-[11px]">{t('projects.background.none')}</span>
                    </button>

                    {PROJECT_BACKGROUND_PRESETS.map((preset) => {
                        const selected = project.background === preset.key;
                        return (
                            <button
                                key={preset.key}
                                type="button"
                                disabled={!canAdminister || savingBg}
                                onClick={() => applyBackground(preset.key)}
                                data-testid={`settings-bg-preset-${preset.key}`}
                                className={`flex flex-col items-center gap-1.5 rounded-lg border p-2 text-xs transition-colors ${
                                    selected
                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                                        : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                                } ${canAdminister ? 'cursor-pointer' : 'opacity-60'}`}
                            >
                                <span
                                    className="relative flex h-8 w-full items-center justify-center rounded border border-black/10"
                                    style={{ background: preset.swatch }}
                                >
                                    {selected && <Check className="size-3.5 text-white drop-shadow" />}
                                </span>
                                <span className="w-full truncate text-center text-[11px]">{t(preset.labelKey)}</span>
                            </button>
                        );
                    })}
                </div>

                {canAdminister && (
                    <form
                        onSubmit={submitCustomBackground}
                        className="flex max-w-sm items-end gap-2 border-t border-[var(--border-subtle)] pt-4"
                    >
                        <div className="flex-1 space-y-1.5">
                            <Label htmlFor="settings-bg-hex" className="text-xs">
                                {t('projects.background.customHex')}
                            </Label>
                            <div className="flex items-center gap-2">
                                <span
                                    className="size-8 shrink-0 rounded-md border border-[var(--border-default)]"
                                    style={{
                                        backgroundColor: isValidHexColor(customBgHex) ? customBgHex : 'transparent',
                                    }}
                                />
                                <Input
                                    id="settings-bg-hex"
                                    value={customBgHex}
                                    onChange={(e) => setCustomBgHex(e.target.value)}
                                    placeholder={t('projects.background.customHexPlaceholder')}
                                    className="h-8 font-mono text-xs"
                                    data-testid="settings-bg-hex-input"
                                />
                            </div>
                        </div>
                        <Button
                            type="submit"
                            size="sm"
                            className="h-8"
                            disabled={savingBg}
                            data-testid="settings-bg-hex-submit"
                        >
                            {t('projects.background.applyCustom')}
                        </Button>
                    </form>
                )}
            </CardContent>
        </Card>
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
            {canAdminister && (
                <Card>
                    <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
                        <div className="space-y-1">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <BookmarkPlus className="size-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.settingsHeaders.blueprintCardTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('projects.settingsHeaders.blueprintCardDesc')}</CardDescription>
                        </div>
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            onClick={onOpenSaveTemplate}
                            data-testid="save-as-template-btn"
                            className="gap-1.5"
                        >
                            <BookmarkPlus className="size-4" />
                            <span>{t('templates.saveAsTemplate')}</span>
                        </Button>
                    </CardHeader>
                </Card>
            )}

            <ProjectIssueTemplatesPanel
                project={project}
                initialTemplates={issueTemplates}
                issueTypes={issueTypes}
                priorities={priorities}
                canManage={canAdminister}
            />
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
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Bot className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.agents.title')}</span>
                        </CardTitle>
                        <CardDescription>{t('projects.agents.description')}</CardDescription>
                    </CardHeader>
                    <CardContent className="flex flex-wrap items-center gap-2.5">
                        {agentRuntime?.available && (
                            <Button variant="outline" size="sm" asChild>
                                <Link href={`/projects/${project.id}/agent-runs`} className="gap-1.5">
                                    <span>{t('agentConsole.title')}</span>
                                    <ExternalLink className="size-3.5" />
                                </Link>
                            </Button>
                        )}
                        {canManageAgents && (
                            <Button variant="outline" size="sm" asChild>
                                <Link href={`/projects/${project.id}/agents`} className="gap-1.5">
                                    <span>{t('projects.agents.title')}</span>
                                    <ExternalLink className="size-3.5" />
                                </Link>
                            </Button>
                        )}
                    </CardContent>
                </Card>
            )}
        </div>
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
            <Card>
                <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
                    <div className="space-y-1">
                        <CardTitle className="flex items-center gap-2 text-base">
                            {project.archived_at ? (
                                <ArchiveRestore className="size-4 text-[var(--accent-fg)]" />
                            ) : (
                                <Archive className="size-4 text-[var(--warning-fg)]" />
                            )}
                            <span>{t('projects.settingsHeaders.archiveCardTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('projects.settingsHeaders.archiveCardDesc')}</CardDescription>
                    </div>
                    {canAdminister && (
                        <Button
                            type="button"
                            variant={project.archived_at ? 'outline' : 'secondary'}
                            size="sm"
                            onClick={onToggleArchive}
                            data-testid="archive-project-btn"
                            className="gap-1.5"
                        >
                            {project.archived_at ? (
                                <>
                                    <ArchiveRestore className="size-4" />
                                    <span>{t('projects.restoreProject')}</span>
                                </>
                            ) : (
                                <>
                                    <Archive className="size-4" />
                                    <span>{t('projects.archiveProject')}</span>
                                </>
                            )}
                        </Button>
                    )}
                </CardHeader>
            </Card>

            {canAdminister && (
                <Card className="border-[var(--danger-fg)]/40" data-testid="project-danger-zone">
                    <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-4">
                        <div className="space-y-1">
                            <CardTitle className="flex items-center gap-2 text-base text-[var(--danger-fg)]">
                                <Trash2 className="size-4" />
                                <span>{t('projects.deleteDialog.cardTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('projects.deleteDialog.cardDesc')}</CardDescription>
                        </div>
                        <Button
                            type="button"
                            variant="destructive"
                            size="sm"
                            onClick={onOpenDelete}
                            data-testid="settings-delete-project-btn"
                        >
                            <Trash2 className="size-4" />
                            <span>{t('projects.deleteDialog.submit')}</span>
                        </Button>
                    </CardHeader>
                </Card>
            )}
        </div>
    );
}
