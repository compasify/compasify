import type { TranslationKey } from '@/i18n';

export interface AutomationTemplateDef {
    id: string;
    category: 'manual' | 'event';
    titleKey: TranslationKey;
    descKey: TranslationKey;
    triggerType: string;
    triggerConfig?: {
        button_label?: string;
        placement?: 'issue_card' | 'board' | 'both';
        cql_condition?: string;
    };
    defaultNameEn: string;
    defaultNameVi: string;
    defaultDescriptionEn: string;
    defaultDescriptionVi: string;
    conditions: Record<string, unknown>[];
    branches: Record<string, unknown>[];
    actions: Record<string, unknown>[];
}

export const AUTOMATION_TEMPLATES: readonly AutomationTemplateDef[] = [
    {
        id: 'manual-create-qa-subtask',
        category: 'manual',
        titleKey: 'projects.automation.tplManualQaTitle',
        descKey: 'projects.automation.tplManualQaDesc',
        triggerType: 'manual_button',
        triggerConfig: {
            button_label: 'Create QA subtask',
            placement: 'issue_card',
        },
        defaultNameEn: 'Manual: Create QA verification subtask',
        defaultNameVi: 'Thủ công: Tạo công việc con kiểm thử QA',
        defaultDescriptionEn: 'Creates a QA verification subtask and logs a comment on the parent issue.',
        defaultDescriptionVi: 'Tạo công việc con kiểm thử QA và thêm bình luận xác nhận trên công việc cha.',
        conditions: [],
        branches: [],
        actions: [
            {
                type: 'create_subtasks',
                subtasks: [{ summary: 'QA verification for {{issue.key}}: {{issue.summary}}' }],
            },
            {
                type: 'add_comment',
                body: 'QA verification subtask created for {{issue.key}}.',
            },
        ],
    },
    {
        id: 'manual-escalate-high',
        category: 'manual',
        titleKey: 'projects.automation.tplManualEscalateTitle',
        descKey: 'projects.automation.tplManualEscalateDesc',
        triggerType: 'manual_button',
        triggerConfig: {
            button_label: 'Escalate issue',
            placement: 'issue_card',
        },
        defaultNameEn: 'Manual: Escalate priority & label',
        defaultNameVi: 'Thủ công: Leo thang ưu tiên & gắn nhãn',
        defaultDescriptionEn: 'Raises issue priority to High, adds an escalated label, and leaves an audit comment.',
        defaultDescriptionVi: 'Nâng độ ưu tiên lên Cao, gắn nhãn escalated và ghi bình luận theo dõi.',
        conditions: [],
        branches: [],
        actions: [
            {
                type: 'edit_issue',
                fields: {
                    priority: 'High',
                    labels: ['escalated'],
                },
            },
            {
                type: 'add_comment',
                body: '{{issue.key}} has been escalated to High priority.',
            },
        ],
    },
    {
        id: 'manual-request-review',
        category: 'manual',
        titleKey: 'projects.automation.tplManualReviewTitle',
        descKey: 'projects.automation.tplManualReviewDesc',
        triggerType: 'manual_button',
        triggerConfig: {
            button_label: 'Request review',
            placement: 'issue_card',
        },
        defaultNameEn: 'Manual: Assign reviewer & request review',
        defaultNameVi: 'Thủ công: Phân công reviewer & yêu cầu duyệt',
        defaultDescriptionEn: 'Assigns the issue using balanced workload and posts a review request comment.',
        defaultDescriptionVi: 'Phân công người duyệt theo tải cân bằng và gửi bình luận yêu cầu review.',
        conditions: [],
        branches: [],
        actions: [
            {
                type: 'assign',
                mode: 'balanced_workload',
            },
            {
                type: 'add_comment',
                body: '{{issue.key}} is ready for review.',
            },
        ],
    },
    {
        id: 'auto-assign-lead',
        category: 'event',
        titleKey: 'projects.automation.tplAutoAssignTitle',
        descKey: 'projects.automation.tplAutoAssignDesc',
        triggerType: 'issue_created',
        defaultNameEn: 'Auto-assign new issues (Round-robin)',
        defaultNameVi: 'Tự động phân công công việc mới (Xoay vòng)',
        defaultDescriptionEn: 'Automatically distributes newly created unassigned issues across team members.',
        defaultDescriptionVi: 'Tự động phân bổ các công việc mới chưa có người phụ trách theo vòng tròn.',
        conditions: [{ type: 'cql', cql: 'assignee is EMPTY' }],
        branches: [],
        actions: [{ type: 'assign', mode: 'round_robin' }],
    },
    {
        id: 'close-parent-subtasks',
        category: 'event',
        titleKey: 'projects.automation.tplCloseParentTitle',
        descKey: 'projects.automation.tplCloseParentDesc',
        triggerType: 'issue_transitioned',
        defaultNameEn: 'Update parent when subtasks complete',
        defaultNameVi: 'Cập nhật công việc cha khi xong công việc con',
        defaultDescriptionEn: 'Adds a progress update or transitions the parent issue when a subtask moves to Done.',
        defaultDescriptionVi: 'Tự động cập nhật công việc cha khi công việc con chuyển sang Hoàn thành.',
        conditions: [{ type: 'cql', cql: 'statusCategory = Done' }],
        branches: [
            {
                relation: 'parent',
                conditions: [],
                actions: [
                    {
                        type: 'add_comment',
                        body: 'Subtask {{issue.key}} was completed.',
                    },
                ],
            },
        ],
        actions: [],
    },
    {
        id: 'notify-high-priority',
        category: 'event',
        titleKey: 'projects.automation.tplNotifyUrgentTitle',
        descKey: 'projects.automation.tplNotifyUrgentDesc',
        triggerType: 'issue_created',
        defaultNameEn: 'Flag urgent & high-priority issues',
        defaultNameVi: 'Cảnh báo công việc ưu tiên cao / khẩn cấp',
        defaultDescriptionEn: 'Adds an immediate triage note whenever a High or Highest priority issue is created.',
        defaultDescriptionVi: 'Tự động ghi chú triage ngay khi phát sinh công việc có độ ưu tiên Cao hoặc Khẩn cấp.',
        conditions: [{ type: 'cql', cql: 'priority in (Highest, High)' }],
        branches: [],
        actions: [
            {
                type: 'add_comment',
                body: 'High-priority issue {{issue.key}} created — needs prompt triage.',
            },
        ],
    },
];

export function findAutomationTemplate(id: string | null | undefined): AutomationTemplateDef | null {
    if (!id) return null;
    return AUTOMATION_TEMPLATES.find((tpl) => tpl.id === id) ?? null;
}
