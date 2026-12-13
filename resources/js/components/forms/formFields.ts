import type { CustomFieldDto, CustomFieldType } from '@/types/search';

export function isPeopleField(type: CustomFieldType): boolean {
    return type === 'user_picker' || type === 'multi_user_picker';
}

export function isApplicableFormField(field: CustomFieldDto, projectId: number, issueTypeId: number): boolean {
    if (!field.contexts?.length) return true;
    return field.contexts.some((context) => {
        const projects = context.project_ids?.filter(Number.isSafeInteger);
        const types = context.issue_type_ids?.filter(Number.isSafeInteger);
        return (!projects?.length || projects.includes(projectId)) && (!types?.length || types.includes(issueTypeId));
    });
}

export function formDate(value: unknown): string {
    if (typeof value !== 'string') return '';
    const date = value.trim();
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) return '';
    const [year, month, day] = date.split('-').map(Number);
    const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
    const daysPerMonth = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    return day >= 1 && day <= daysPerMonth[month - 1] ? date : '';
}
