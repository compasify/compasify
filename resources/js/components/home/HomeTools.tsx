import * as TabsPrimitive from '@radix-ui/react-tabs';
import { ArrowUpRight } from 'lucide-react';
import agentImage from '../../../images/home/tool-agent.webp';
import boardImage from '../../../images/home/tool-board.webp';
import chatImage from '../../../images/home/tool-chat.webp';
import dashboardImage from '../../../images/home/tool-dashboard.webp';
import databaseImage from '../../../images/home/tool-database.webp';
import docsImage from '../../../images/home/tool-docs.webp';
import interfaceImage from '../../../images/home/tool-interface.webp';
import posterImage from '../../../images/home/tool-poster.webp';
import presentationImage from '../../../images/home/tool-presentation.webp';
import spreadsheetImage from '../../../images/home/tool-spreadsheet.webp';
import timelineImage from '../../../images/home/tool-timeline.webp';
import whiteboardImage from '../../../images/home/tool-whiteboard.webp';
import type { guideLink } from '@/lib/guides';
import { useTranslation } from '@/i18n';

const TOOLS = [
    { id: 'board', image: boardImage, guide: 'work-management/agile-boards-and-sprints/' },
    { id: 'timeline', image: timelineImage, guide: 'planning-and-views/timeline-gantt-and-plans/' },
    { id: 'docs', image: docsImage, guide: 'native-docs/knowledge-base/' },
    { id: 'database', image: databaseImage, guide: 'native-docs/databases-and-blocks/' },
    { id: 'poster', image: posterImage, guide: 'native-docs/designs/' },
    { id: 'interface', image: interfaceImage, guide: 'native-docs/interface-designs/' },
    { id: 'chat', image: chatImage, guide: 'work-management/chat/' },
    { id: 'whiteboard', image: whiteboardImage, guide: 'native-docs/whiteboards/' },
    { id: 'spreadsheet', image: spreadsheetImage, guide: 'native-docs/spreadsheets/' },
    { id: 'presentation', image: presentationImage, guide: 'native-docs/presentations/' },
    { id: 'dashboard', image: dashboardImage, guide: 'work-management/filters-and-dashboards/' },
    { id: 'agent', image: agentImage, guide: 'automation-and-ai/ai-agents-platform/' },
] as const;

export function HomeTools({
    appName,
    guideProps,
}: {
    appName: string;
    guideProps: (slug: string) => ReturnType<typeof guideLink>;
}) {
    const { t } = useTranslation();

    return (
        <section id="tools" className="scroll-mt-16 bg-[var(--bg-surface)]">
            <div className="mx-auto max-w-7xl px-4 py-20 sm:px-6 sm:py-28 lg:px-8">
                <h2 className="max-w-4xl text-balance text-4xl font-bold leading-[1.14] tracking-[-0.03em] sm:text-6xl sm:leading-[1.14]">
                    {t('home.tools.title')}
                </h2>
                <p className="mt-5 max-w-2xl text-lg leading-relaxed text-[var(--text-secondary)]">
                    {t('home.tools.subtitle')}
                </p>

                <TabsPrimitive.Root
                    defaultValue="board"
                    orientation="vertical"
                    className="mt-12 grid gap-6 lg:grid-cols-12 lg:gap-10"
                >
                    <TabsPrimitive.List
                        aria-label={t('home.tools.listLabel')}
                        className="-mx-4 flex gap-1 overflow-x-auto px-4 pb-2 sm:-mx-6 sm:px-6 lg:col-span-3 lg:mx-0 lg:flex-col lg:overflow-visible lg:p-0"
                    >
                        {TOOLS.map(({ id }) => (
                            <TabsPrimitive.Trigger
                                key={id}
                                value={id}
                                className="min-h-11 shrink-0 cursor-pointer whitespace-nowrap rounded-lg px-4 text-left text-base font-semibold text-[var(--text-secondary)] transition-colors duration-150 hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--focus-ring)] data-[state=active]:bg-[var(--brand-500)] data-[state=active]:text-white"
                            >
                                {t(`home.tools.${id}`)}
                            </TabsPrimitive.Trigger>
                        ))}
                    </TabsPrimitive.List>

                    {TOOLS.map(({ id, image, guide }) => (
                        <TabsPrimitive.Content
                            key={id}
                            value={id}
                            className="min-w-0 rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:ring-offset-4 focus-visible:ring-offset-[var(--bg-surface)] lg:col-span-9"
                        >
                            <img
                                src={image}
                                alt={t('home.tools.screenshotAlt', { tool: t(`home.tools.${id}`), app: appName })}
                                width={1600}
                                height={1000}
                                loading="lazy"
                                className="aspect-[8/5] w-full rounded-xl bg-[var(--bg-subtle)] shadow-[var(--shadow-lg)]"
                            />
                            <div className="mt-6 flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between sm:gap-10">
                                <p className="max-w-2xl text-pretty text-lg leading-relaxed sm:min-h-[3.7rem]">
                                    {t(`home.tools.${id}Text`)}
                                </p>
                                <a
                                    {...guideProps(guide)}
                                    className="inline-flex min-h-11 shrink-0 items-center gap-1 font-semibold text-[var(--accent-fg)] underline-offset-4 hover:underline sm:min-h-0 sm:py-1"
                                >
                                    {t('home.tools.guide')}
                                    <ArrowUpRight aria-hidden="true" className="size-4" />
                                </a>
                            </div>
                        </TabsPrimitive.Content>
                    ))}
                </TabsPrimitive.Root>
            </div>
        </section>
    );
}
