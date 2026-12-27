import type { ReactNode } from 'react';
import docsImage from '../../../images/home/art-docs.webp';
import reportImage from '../../../images/home/art-phone-report.webp';
import tonightImage from '../../../images/home/art-phone-tonight.webp';
import welcomeImage from '../../../images/home/art-phone-welcome.webp';
import posterImage from '../../../images/home/art-poster.webp';
import slideImage from '../../../images/home/art-slide.webp';
import whiteboardImage from '../../../images/home/art-whiteboard.webp';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

export function HomeStory({ appName }: { appName: string }) {
    const { t } = useTranslation();
    const phoneClass = 'w-[29%] rounded-[11.5%/5.3%] shadow-[var(--home-shadow)]';

    return (
        <section id="story" className="mx-auto max-w-7xl scroll-mt-16 px-4 py-20 sm:px-6 sm:py-28 lg:px-8">
            <h2 className="max-w-4xl text-balance text-4xl font-bold leading-[1.14] tracking-[-0.03em] sm:text-6xl sm:leading-[1.14]">
                {t('home.story.title')}
            </h2>
            <p className="mt-5 max-w-2xl text-pretty text-lg leading-relaxed text-[var(--text-secondary)]">
                {t('home.story.subtitle', { app: appName })}
            </p>

            <ol className="mt-12 space-y-6">
                <StoryPanel
                    className="bg-[var(--home-night)] text-white"
                    title={t('home.story.ideaTitle')}
                    text={t('home.story.ideaText')}
                >
                    <img
                        src={whiteboardImage}
                        alt={t('home.story.ideaAlt')}
                        width={1600}
                        height={1040}
                        loading="lazy"
                        className="w-full rounded-lg shadow-[var(--home-shadow)]"
                    />
                </StoryPanel>
                <StoryPanel
                    className="bg-[var(--home-dusk)] text-white"
                    title={t('home.story.specTitle')}
                    text={t('home.story.specText')}
                    alignTop
                >
                    <img
                        src={docsImage}
                        alt={t('home.story.specAlt')}
                        width={1480}
                        height={1320}
                        loading="lazy"
                        className="w-full rounded-lg shadow-[var(--home-shadow)]"
                    />
                </StoryPanel>
                <StoryPanel
                    className="bg-[var(--home-coral)] text-[var(--home-night)]"
                    title={t('home.story.designTitle')}
                    text={t('home.story.designText')}
                >
                    <div
                        role="img"
                        aria-label={t('home.story.designAlt')}
                        className="flex items-start justify-between lg:mx-auto lg:max-w-[42rem]"
                    >
                        <img src={welcomeImage} alt="" width={390} height={854} loading="lazy" className={phoneClass} />
                        <img
                            src={tonightImage}
                            alt=""
                            width={390}
                            height={854}
                            loading="lazy"
                            className={cn(phoneClass, 'mt-[7%]')}
                        />
                        <img src={reportImage} alt="" width={390} height={854} loading="lazy" className={phoneClass} />
                    </div>
                </StoryPanel>
                <StoryPanel
                    className="bg-[var(--home-sun)] text-[var(--home-night)]"
                    title={t('home.story.launchTitle')}
                    text={t('home.story.launchText')}
                >
                    <div role="img" aria-label={t('home.story.launchAlt')} className="flex items-end justify-between">
                        <img
                            src={posterImage}
                            alt=""
                            width={720}
                            height={900}
                            loading="lazy"
                            className="w-[43%] rounded-lg shadow-[var(--home-shadow)]"
                        />
                        <img
                            src={slideImage}
                            alt=""
                            width={1016}
                            height={567}
                            loading="lazy"
                            className="w-[54%] rounded-lg shadow-[var(--home-shadow)]"
                        />
                    </div>
                </StoryPanel>
            </ol>
        </section>
    );
}

function StoryPanel({
    className,
    title,
    text,
    alignTop = false,
    children,
}: {
    className: string;
    title: string;
    text: string;
    alignTop?: boolean;
    children: ReactNode;
}) {
    return (
        <li
            className={cn(
                'home-story-panel grid gap-10 overflow-hidden rounded-2xl p-6 sm:p-10 lg:grid-cols-12 lg:gap-12 lg:p-14',
                className,
            )}
        >
            <div className="self-center lg:col-span-4">
                <h3 className="text-balance text-3xl font-bold leading-[1.18] tracking-[-0.025em] sm:text-4xl sm:leading-[1.18]">
                    {title}
                </h3>
                <p className="mt-4 max-w-md text-pretty text-base leading-relaxed sm:text-lg sm:leading-relaxed">
                    {text}
                </p>
            </div>
            <div className={cn('min-w-0 lg:col-span-8', alignTop ? 'self-start' : 'self-center')}>{children}</div>
        </li>
    );
}
