import { useState } from 'react';
import { toast } from 'sonner';
import { FlowPicker } from '@/components/approvals/FlowPicker';
import { useApprovalFlow } from '@/components/approvals/useApprovalFlow';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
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
        return <p className="text-sm text-[var(--text-secondary)]">{t('approvalFlow.projectAdminsOnly')}</p>;
    }
    return (
        <Card>
            <CardContent className="p-5">
                <form onSubmit={(event) => void save(event)} className="space-y-4">
                    <FlowPicker form={form} subject="project" />
                    <div className="flex justify-end">
                        <Button
                            type="submit"
                            className="max-sm:h-11"
                            disabled={saving || !form.dirty}
                            data-testid="approval-flow-save"
                        >
                            {saving ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>
    );
}
