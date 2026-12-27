import type { ReactNode } from 'react';
import posterImage from '../../../images/home/art-poster.webp';
import phoneImage from '../../../images/home/art-phone-tonight.webp';
import slideImage from '../../../images/home/art-slide.webp';
import boardImage from '../../../images/home/tool-board.webp';
import { useTranslation } from '@/i18n';

export function HomeHero({ appName, actions }: { appName: string; actions: ReactNode }) {
    const { t } = useTranslation();

    return (
        <section className="overflow-hidden bg-[var(--brand-500)] text-white">
            <div className="mx-auto grid max-w-7xl items-center gap-12 px-4 py-14 sm:px-6 sm:py-20 lg:min-h-[min(48rem,calc(100dvh-4rem))] lg:grid-cols-12 lg:gap-8 lg:px-8 lg:py-12">
                <div className="lg:col-span-5">
                    <h1 className="text-balance text-[clamp(3.5rem,7.4vw,6.5rem)] font-bold leading-[1.1] tracking-[-0.04em]">
                        {t('home.hero.title')}
                    </h1>
                    <p className="mt-6 max-w-[34rem] text-pretty text-lg leading-relaxed sm:text-xl sm:leading-relaxed">
                        {t('home.hero.subtitle')}
                    </p>
                    <div className="mt-9 flex flex-wrap items-center gap-3">{actions}</div>
                </div>

                <div className="relative aspect-[10/9] lg:col-span-7">
                    <img
                        src={boardImage}
                        alt={t('home.hero.boardAlt')}
                        width={1600}
                        height={1000}
                        className="home-rise absolute left-[14%] top-[2%] w-[118%] max-w-none rounded-xl shadow-[var(--home-shadow)]"
                    />
                    <img
                        src={posterImage}
                        alt={t('home.hero.posterAlt', { app: appName })}
                        width={720}
                        height={900}
                        className="home-rise absolute left-0 top-[27%] w-[41%] rounded-lg shadow-[var(--home-shadow)] [animation-delay:120ms]"
                    />
                    <img
                        src={slideImage}
                        alt={t('home.hero.slideAlt', { app: appName })}
                        width={1016}
                        height={567}
                        className="home-rise absolute left-[36%] top-[69%] w-[47%] rounded-lg shadow-[var(--home-shadow)] [animation-delay:200ms]"
                    />
                    <img
                        src={phoneImage}
                        alt={t('home.hero.phoneAlt', { app: appName })}
                        width={390}
                        height={854}
                        className="home-rise absolute left-[75%] top-[33%] w-[25%] rounded-[11.5%/5.3%] shadow-[var(--home-shadow)] [animation-delay:280ms]"
                    />
                </div>
            </div>
        </section>
    );
}
