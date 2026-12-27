import { Zap } from 'lucide-react';
import { IssueTypeIcon, ProjectAvatar } from '@/components/icons/JiraIcons';
import { ALL_PROJECT_VIEWS } from '@/components/shell/projectViews';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { ProjectTemplate } from '@/types/auth';
import type { BlueprintWorkflowStatusDto, ProjectTemplateBlueprintDto } from '@/types/org';
import { TemplateIllustration } from './TemplateIllustration';

const CARDS_PER_COLUMN = [2, 1, 1];
const TITLE_WIDTHS = ['w-4/5', 'w-3/5', 'w-2/3', 'w-1/2'];

const STATUS_DOT: Record<BlueprintWorkflowStatusDto['category'], string> = {
    to_do: 'bg-[var(--text-muted)]',
    in_progress: 'bg-[var(--accent-primary)]',
    done: 'bg-[var(--status-done-fg)]',
};

/** Projects made only for documents or designs have no board to choose or show. */
export function hasBoard(blueprint: ProjectTemplateBlueprintDto) {
    const views = blueprint.enabled_views;
    return views.includes('board') || !(views.includes('docs') || views.includes('designs'));
}

export function ProjectBoardPreview({
    blueprint,
    name,
    projectKey,
    color,
    template,
}: {
    blueprint: ProjectTemplateBlueprintDto;
    name: string;
    projectKey: string;
    color: string;
    template: ProjectTemplate;
}) {
    const { t } = useTranslation();
    const key = projectKey || 'KEY';
    const standardTypes = blueprint.issue_types.filter((it) => !it.is_subtask);
    const cardTypes = standardTypes.filter((it) => it.hierarchy_level === 1);
    const types = cardTypes.length > 0 ? cardTypes : standardTypes;
    let issueNumber = 0;
    const withBoard = hasBoard(blueprint);
    const tabs = ALL_PROJECT_VIEWS.filter((view) => blueprint.enabled_views.includes(view.key))
        .sort((a, b) => blueprint.enabled_views.indexOf(a.key) - blueprint.enabled_views.indexOf(b.key))
        .map((view) => t(view.defaultLabelKey))
        .join(' · ');

    return (
        <div className="space-y-4" data-testid="template-preview-panel">
            <div
                className="overflow-hidden rounded-xl border border-[var(--border-subtle)] p-4 sm:p-5"
                style={{
                    backgroundColor: 'var(--bg-surface)',
                    backgroundImage: 'radial-gradient(var(--border-default) 1px, transparent 1px)',
                    backgroundSize: '14px 14px',
                }}
            >
                <div className="overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] shadow-[var(--shadow-md)]">
                    <div className="flex items-center gap-2.5 border-b border-[var(--border-subtle)] px-4 py-3">
                        <ProjectAvatar projectKey={projectKey || '?'} color={color} size="sm" />
                        <div className="min-w-0">
                            <p
                                className={cn(
                                    'truncate text-sm font-semibold',
                                    name ? 'text-[var(--text-primary)]' : 'text-[var(--text-muted)]',
                                )}
                            >
                                {name || t('templates.untitledProject')}
                            </p>
                            <p className="text-xs text-[var(--text-muted)]">
                                {!withBoard
                                    ? tabs
                                    : template === 'scrum'
                                      ? t('templates.previewSprintBoard')
                                      : t('templates.previewBoard')}
                            </p>
                        </div>
                    </div>

                    {withBoard ? (
                        <div className="flex gap-2 overflow-x-auto p-3 [scrollbar-width:thin]">
                            {blueprint.board.columns.map((column, colIdx) => {
                                const cards = CARDS_PER_COLUMN[colIdx] ?? 0;
                                return (
                                    <div
                                        key={column.name}
                                        className="flex min-w-32 flex-1 shrink-0 flex-col gap-1.5 rounded-md bg-[var(--bg-subtle)] p-1.5"
                                    >
                                        <div className="flex items-center justify-between gap-1 px-1.5 py-1">
                                            <span className="truncate text-xs font-semibold text-[var(--text-secondary)]">
                                                {column.name}
                                            </span>
                                            {column.max_wip !== null && (
                                                <span className="shrink-0 text-[11px] text-[var(--text-muted)]">
                                                    {t('templates.wipMaxOnly', { max: column.max_wip })}
                                                </span>
                                            )}
                                        </div>
                                        {Array.from({ length: cards }, (_, i) => {
                                            issueNumber += 1;
                                            const type = types[(issueNumber - 1) % Math.max(types.length, 1)];
                                            return (
                                                <div
                                                    key={i}
                                                    className="space-y-2 rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-2 shadow-[var(--shadow-sm)]"
                                                >
                                                    <div className="space-y-1">
                                                        <div
                                                            className={cn(
                                                                'h-1.5 rounded-full bg-[var(--border-default)]',
                                                                TITLE_WIDTHS[issueNumber % TITLE_WIDTHS.length],
                                                            )}
                                                        />
                                                        <div className="h-1.5 w-2/5 rounded-full bg-[var(--bg-subtle)]" />
                                                    </div>
                                                    <div className="flex items-center gap-1.5">
                                                        {type && (
                                                            <IssueTypeIcon
                                                                slug={type.slug}
                                                                icon={type.icon}
                                                                color={type.color}
                                                                size={12}
                                                            />
                                                        )}
                                                        <span className="truncate font-mono text-[11px] text-[var(--text-muted)]">
                                                            {key}-{issueNumber}
                                                        </span>
                                                    </div>
                                                </div>
                                            );
                                        })}
                                        {cards === 0 && <div className="h-12" />}
                                    </div>
                                );
                            })}
                        </div>
                    ) : (
                        <TemplateIllustration blueprint={blueprint} />
                    )}
                </div>
            </div>

            {withBoard && (
                <dl className="space-y-3 text-sm">
                    <div className="grid gap-1.5 sm:grid-cols-[10rem_1fr]">
                        <dt className="text-[var(--text-muted)]">{t('templates.workflowLabel')}</dt>
                        <dd className="flex flex-wrap gap-x-3 gap-y-1">
                            {blueprint.workflow.statuses.map((status) => (
                                <span
                                    key={status.slug}
                                    className="inline-flex items-center gap-1.5 text-[var(--text-primary)]"
                                >
                                    <span className={cn('h-2 w-2 rounded-full', STATUS_DOT[status.category])} />
                                    {status.name}
                                </span>
                            ))}
                        </dd>
                    </div>
                    {blueprint.issue_types.length > 0 && (
                        <div className="grid gap-1.5 sm:grid-cols-[10rem_1fr]">
                            <dt className="text-[var(--text-muted)]">{t('templates.issueTypesLabel')}</dt>
                            <dd className="flex flex-wrap gap-x-3 gap-y-1">
                                {blueprint.issue_types.map((it) => (
                                    <span
                                        key={it.slug}
                                        className="inline-flex items-center gap-1.5 text-[var(--text-primary)]"
                                    >
                                        <IssueTypeIcon slug={it.slug} icon={it.icon} color={it.color} size={14} />
                                        {it.name}
                                    </span>
                                ))}
                            </dd>
                        </div>
                    )}
                    {blueprint.custom_fields.length > 0 && (
                        <div className="grid gap-1.5 sm:grid-cols-[10rem_1fr]">
                            <dt className="text-[var(--text-muted)]">{t('templates.customFieldsLabel')}</dt>
                            <dd className="text-[var(--text-primary)]">
                                {blueprint.custom_fields.map((cf) => cf.name).join(', ')}
                            </dd>
                        </div>
                    )}
                    {blueprint.automation_presets.length > 0 && (
                        <div className="grid gap-1.5 sm:grid-cols-[10rem_1fr]">
                            <dt className="text-[var(--text-muted)]">{t('templates.automationLabel')}</dt>
                            <dd className="space-y-1">
                                {blueprint.automation_presets.map((rule) => (
                                    <p key={rule.name} className="flex items-start gap-1.5 text-[var(--text-primary)]">
                                        <Zap className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                        <span>{rule.name}</span>
                                    </p>
                                ))}
                            </dd>
                        </div>
                    )}
                </dl>
            )}
        </div>
    );
}
