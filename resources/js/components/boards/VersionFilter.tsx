import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { BoardIssueDto, BoardMetadata } from '@/types/board';

export type VersionSelection = 'all' | 'none' | number;

export function useVersionSelection(saved: VersionSelection, persist: (value: VersionSelection) => Promise<boolean>) {
    const [pending, setPending] = useState<{ value: VersionSelection; write: Promise<boolean> }>();
    function changeVersion(value: VersionSelection) {
        const write = persist(value);
        setPending({ value, write });
        void write.then(() => setPending((current) => (current?.write === write ? undefined : current)));
    }
    return [pending?.value ?? saved, changeVersion] as const;
}

export function matchesVersion(issue: BoardIssueDto, selected: VersionSelection) {
    if (selected === 'all') return true;
    if (selected === 'none') return issue.fix_versions.length === 0;
    return issue.fix_versions.some((version) => version.id === selected);
}

export function VersionFilter({
    versions,
    value,
    onChange,
}: {
    versions: BoardMetadata['versions'];
    value: VersionSelection;
    onChange: (value: VersionSelection) => void;
}) {
    const { t } = useTranslation();
    if (!versions.length) return null;
    return (
        <Select
            value={String(value)}
            onValueChange={(next) => onChange(next === 'all' || next === 'none' ? next : Number(next))}
        >
            <SelectTrigger className="h-8 max-w-48 text-xs" aria-label={t('issues.fixVersions')}>
                <SelectValue />
            </SelectTrigger>
            <SelectContent>
                <SelectItem value="all">{t('projectScheduling.allVersions')}</SelectItem>
                <SelectItem value="none">{t('projectScheduling.noVersion')}</SelectItem>
                {versions.map((version) => (
                    <SelectItem key={version.id} value={String(version.id)}>
                        {version.name}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}
import { useState } from 'react';
