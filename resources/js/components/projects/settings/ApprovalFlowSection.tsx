import { Lock } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { FlowPicker } from '@/components/approvals/FlowPicker';
import { useApprovalFlow } from '@/components/approvals/useApprovalFlow';
import { SettingsBody, SettingsCard, SettingsNote, SettingsSaveBar } from '@/components/settings/SettingsPrimitives';
import { useTranslation } from '@/i18n';

/** Who approves what is sent from this project. */
export function ApprovalFlowSection({ projectId, canAdminister }: { projectId: number; canAdminister: boolean }) {
    const { t } = useTranslation();
    const form = useApprovalFlow(canAdminister ? `/projects/${projectId}/approval-flow` : null);
    const [saving, setSaving] = useState(false);

    const save = async (event: React.FormEvent) => {
        event.preventDefault();
        if (saving) return;
        setSaving(true);
        const saved = await form.save();
        setSaving(false);
        if (saved) toast.success(t('approvalFlow.savedToast'));
        else toast.error(t('approvalFlow.notSaved'));
    };

    if (!canAdminister) {
        return <SettingsNote icon={Lock}>{t('approvalFlow.projectAdminsOnly')}</SettingsNote>;
    }
    return (
        <form onSubmit={(event) => void save(event)}>
            <SettingsCard>
                <SettingsBody className="pt-5">
                    <FlowPicker form={form} subject="project" />
                </SettingsBody>
                <SettingsSaveBar dirty={form.dirty} processing={saving} data-testid="approval-flow-save" />
            </SettingsCard>
        </form>
    );
}
