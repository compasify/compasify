import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Combobox } from '@/components/ui/combobox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import type { Project } from '@/types/org';

/** Asks which project the issues made from notes belong to. */
export function ConvertNotesDialog({
    projects,
    initialId,
    onConvert,
    onClose,
}: {
    projects: Project[];
    initialId: number | null;
    onConvert: (projectId: number) => void;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    const [projectId, setProjectId] = useState(
        String((projects.find((project) => project.id === initialId) ?? projects[0]).id),
    );
    return (
        <Dialog open onOpenChange={(open) => !open && onClose()}>
            <DialogContent className="max-w-sm">
                <DialogHeader>
                    <DialogTitle>{t('whiteboardHub.convertSticky')}</DialogTitle>
                    <DialogDescription>{t('whiteboardHub.convertHint')}</DialogDescription>
                </DialogHeader>
                <div className="mt-4 space-y-4">
                    <Combobox
                        options={projects.map((project) => ({
                            value: String(project.id),
                            label: `${project.name} (${project.key})`,
                            keywords: project.key,
                        }))}
                        value={projectId}
                        onValueChange={(value) => value && setProjectId(value)}
                        placeholder={t('docs.convert.project')}
                        searchPlaceholder={t('common.search')}
                        emptyText={t('common.noResults')}
                    />
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="ghost" onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="button" onClick={() => onConvert(Number(projectId))}>
                            {t('whiteboardHub.convertSticky')}
                        </Button>
                    </div>
                </div>
            </DialogContent>
        </Dialog>
    );
}
