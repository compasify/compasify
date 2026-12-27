import { useEffect, useMemo, useState } from 'react';
import { Combobox } from '@/components/ui/combobox';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { docsProjectName, docsRequest, GENERAL_DOCS_KEY } from '@/lib/docsApi';
import type { PageSpaceDto, PageTreeItem } from '@/types/docs';
import type { ConfluenceUpdateMode } from '@/types/enterprise-integrations';

const PROJECT_SPACE = 'project';
const NO_PARENT = 'none';

export interface ConfluenceImportTarget {
    spaceId: number | null;
    parentPageId: number | null;
}

export function ConfluenceUpdateModeSelect({
    value,
    onChange,
    className,
}: {
    value: ConfluenceUpdateMode;
    onChange: (mode: ConfluenceUpdateMode) => void;
    className?: string;
}) {
    const { t } = useTranslation();
    return (
        <Select value={value} onValueChange={(next) => onChange(next as ConfluenceUpdateMode)}>
            <SelectTrigger
                className={className ?? 'h-9 text-xs'}
                aria-label={t('enterpriseIntegrations.confluence.updateModeLabel')}
                data-testid="confluence-update-mode-select"
            >
                <SelectValue />
            </SelectTrigger>
            <SelectContent>
                <SelectItem value="skip">{t('enterpriseIntegrations.confluence.updateModeSkip')}</SelectItem>
                <SelectItem value="unedited">{t('enterpriseIntegrations.confluence.updateModeUnedited')}</SelectItem>
                <SelectItem value="overwrite">{t('enterpriseIntegrations.confluence.updateModeOverwrite')}</SelectItem>
            </SelectContent>
        </Select>
    );
}

/** Picks the Docs space and parent page that imported pages go to. */
export function ConfluenceTargetFields({
    projectId,
    value,
    onChange,
}: {
    projectId: number;
    value: ConfluenceImportTarget;
    onChange: (target: ConfluenceImportTarget) => void;
}) {
    const { t } = useTranslation();
    const [spaces, setSpaces] = useState<PageSpaceDto[]>([]);
    const [pages, setPages] = useState<PageTreeItem[]>([]);

    useEffect(() => {
        let isActive = true;
        void docsRequest<{ projects: PageSpaceDto[] }>('GET', '/docs/projects').then((res) => {
            if (isActive && res.ok && res.data) setSpaces(res.data.projects.filter((place) => !place.project_id));
        });
        return () => {
            isActive = false;
        };
    }, []);

    useEffect(() => {
        let isActive = true;
        const url = value.spaceId ? `/docs/projects/${GENERAL_DOCS_KEY}` : `/projects/${projectId}/docs`;
        setPages([]);
        void docsRequest<{ tree: PageTreeItem[] }>('GET', url).then((res) => {
            if (isActive && res.ok && res.data?.tree) setPages(res.data.tree);
        });
        return () => {
            isActive = false;
        };
    }, [projectId, value.spaceId]);

    const parentOptions = useMemo(
        () => [
            { value: NO_PARENT, label: t('enterpriseIntegrations.confluence.targetTopLevel') },
            ...pages.map((page) => ({ value: String(page.id), label: page.title })),
        ],
        [pages, t],
    );

    return (
        <div className="grid gap-3 sm:grid-cols-2">
            <div className="min-w-0 space-y-1">
                <Label>{t('enterpriseIntegrations.confluence.targetSpaceLabel')}</Label>
                <Select
                    value={value.spaceId ? String(value.spaceId) : PROJECT_SPACE}
                    onValueChange={(next) =>
                        onChange({ spaceId: next === PROJECT_SPACE ? null : Number(next), parentPageId: null })
                    }
                >
                    <SelectTrigger className="h-9 text-xs" data-testid="confluence-target-space-select">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value={PROJECT_SPACE}>
                            {t('enterpriseIntegrations.confluence.targetProjectDocs')}
                        </SelectItem>
                        {spaces.map((space) => (
                            <SelectItem key={space.id} value={String(space.id)}>
                                {docsProjectName(space, t)}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            </div>
            <div className="min-w-0 space-y-1">
                <Label>{t('enterpriseIntegrations.confluence.targetParentLabel')}</Label>
                <Combobox
                    options={parentOptions}
                    value={value.parentPageId ? String(value.parentPageId) : NO_PARENT}
                    onValueChange={(next) =>
                        onChange({ ...value, parentPageId: !next || next === NO_PARENT ? null : Number(next) })
                    }
                    aria-label={t('enterpriseIntegrations.confluence.targetParentLabel')}
                    data-testid="confluence-target-parent-select"
                    className="text-xs"
                />
            </div>
        </div>
    );
}
