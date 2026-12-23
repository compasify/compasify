import { useId } from 'react';
import { PreviewStatus } from '@/components/approvals/ApproverPreview';
import { hasSteps, withPreset } from '@/components/approvals/flow-draft';
import { FlowStepsEditor, type FlowSubject } from '@/components/approvals/FlowStepsEditor';
import type { ApprovalFlowForm } from '@/components/approvals/useApprovalFlow';
import { useTranslation } from '@/i18n';
import type { ApprovalPreset } from '@/types/approvals';

/** Chooses who approves things sent from a space or a project. The surrounding form saves it. */
export function FlowPicker({
    form,
    subject,
}: {
    form: Pick<ApprovalFlowForm, 'draft' | 'setDraft' | 'options' | 'error' | 'showProblems' | 'reload'>;
    subject: FlowSubject;
}) {
    const { t } = useTranslation();
    const name = useId();
    const { draft } = form;

    if (!draft) {
        return <PreviewStatus error={form.error} onRetry={() => void form.reload()} />;
    }

    const choices: { preset: ApprovalPreset; label: string; description: string }[] = [
        {
            preset: 'submitter_choice',
            label: t('approvalFlow.senderPicks'),
            description: t('approvalFlow.senderPicksDesc'),
        },
        { preset: 'team_lead', label: t('approvalFlow.teamLead'), description: t('approvalFlow.teamLeadDesc') },
        {
            preset: 'team_lead_then_admins',
            label: t('approvalFlow.teamLeadThenAdmin'),
            description:
                subject === 'space'
                    ? t('approvalFlow.teamLeadThenAdminSpaceDesc')
                    : t('approvalFlow.teamLeadThenAdminProjectDesc'),
        },
        { preset: 'fixed_approvers', label: t('approvalFlow.fixed'), description: t('approvalFlow.fixedDesc') },
        { preset: 'custom', label: t('approvalFlow.custom'), description: t('approvalFlow.customDesc') },
    ];

    return (
        <fieldset className="min-w-0 space-y-1.5" data-testid="approval-flow-picker">
            <legend className="mb-1.5 text-sm font-medium text-[var(--text-primary)]">
                {t('approvalFlow.question')}
            </legend>
            {choices.map(({ preset, label, description }) => {
                const active = draft.preset === preset;
                return (
                    <div
                        key={preset}
                        className={`min-w-0 rounded-md border ${
                            active ? 'border-[var(--accent-primary)]' : 'border-[var(--border-default)]'
                        }`}
                    >
                        <label
                            className={`flex cursor-pointer items-start gap-2.5 rounded-md px-3 py-2 hover:bg-[var(--bg-hover)] has-focus-visible:ring-2 has-focus-visible:ring-[var(--focus-ring)] ${
                                active ? 'bg-[var(--accent-subtle)]' : ''
                            }`}
                        >
                            <input
                                type="radio"
                                name={name}
                                value={preset}
                                checked={active}
                                onChange={() => form.setDraft(withPreset(draft, preset))}
                                className="mt-0.5 size-4 shrink-0 cursor-pointer accent-[var(--accent-primary)] outline-none"
                                data-testid={`approval-flow-${preset}`}
                            />
                            <span className="min-w-0">
                                <span className="block text-[13px] font-medium text-[var(--text-primary)]">
                                    {label}
                                </span>
                                <span className="block text-xs text-[var(--text-secondary)]">{description}</span>
                            </span>
                        </label>
                        {active && hasSteps(preset) && (
                            <div className="px-3 pt-2 pb-3">
                                <FlowStepsEditor
                                    steps={draft.steps}
                                    options={form.options}
                                    subject={subject}
                                    single={preset === 'fixed_approvers'}
                                    showProblems={form.showProblems}
                                    onChange={(steps) => form.setDraft({ ...draft, steps })}
                                />
                            </div>
                        )}
                    </div>
                );
            })}
            {form.error && (
                <p className="text-xs text-[var(--danger-fg)]" role="alert">
                    {form.error}
                </p>
            )}
            <p className="text-xs text-[var(--text-muted)]">{t('approvalFlow.openRequestsKeep')}</p>
        </fieldset>
    );
}
