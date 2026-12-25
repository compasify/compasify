import type { Project } from '@/types/org';
import { type ScopedBurndownReport, ScopedBurndownView } from './ReleaseBurndown';

export default function EpicBurndownPage({ project, report }: { project: Project; report: ScopedBurndownReport }) {
    return <ScopedBurndownView project={project} report={report} slug="epic-burndown" />;
}
