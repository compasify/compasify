import { Tag } from 'lucide-react';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import type { BoardIssueDto, BoardMetadata } from '@/types/board';
import { ToolbarToggle } from './ToolbarToggle';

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
    const selectedName =
        value === 'all'
            ? undefined
            : value === 'none'
              ? t('projectScheduling.noVersion')
              : versions.find((version) => version.id === value)?.name;
    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <ToolbarToggle
                    icon={Tag}
                    label={t('issues.fixVersions')}
                    value={selectedName}
                    data-testid="version-filter-btn"
                />
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="max-h-80 w-56 overflow-y-auto">
                <DropdownMenuRadioGroup
                    value={String(value)}
                    onValueChange={(next) => onChange(next === 'all' || next === 'none' ? next : Number(next))}
                >
                    <DropdownMenuRadioItem value="all">{t('projectScheduling.allVersions')}</DropdownMenuRadioItem>
                    <DropdownMenuRadioItem value="none">{t('projectScheduling.noVersion')}</DropdownMenuRadioItem>
                    {versions.map((version) => (
                        <DropdownMenuRadioItem key={version.id} value={String(version.id)}>
                            {version.name}
                        </DropdownMenuRadioItem>
                    ))}
                </DropdownMenuRadioGroup>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
import { useState } from 'react';
