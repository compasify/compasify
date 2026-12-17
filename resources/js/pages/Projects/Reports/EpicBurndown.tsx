import type { Project } from '@/types/org';
import { type ScopedBurndownReport, ScopedBurndownView } from './ReleaseBurndown';

export default function EpicBurndownPage({ project, report }: { project: Project; report: ScopedBurndownReport }) {
    return (
        <ScopedBurndownView
            project={project}
            report={report}
            routeSlug="epic-burndown"
            queryParam="epic_id"
            titleKey="agile.reports.epicBurndownTitle"
            selectLabelKey="agile.reports.selectEpic"
        />
    );
}
