import type { EChartsOption } from 'echarts';
import { useMemo, useSyncExternalStore } from 'react';

/** Canvas charts cannot read CSS variables, so these mirror the tokens in `app.css`. */
const LIGHT = {
    blue: '#0C66E4',
    green: '#22A06B',
    orange: '#E56910',
    neutral: '#8590A2',
    text: '#44546F',
    muted: '#626F86',
    grid: '#EBECF0',
    border: '#DFE1E6',
    surface: '#FFFFFF',
    /** For groups without a meaning of their own, always taken in this order. */
    series: ['#0C66E4', '#E56910', '#22A06B', '#8F5FD6', '#B08F00'],
};

export type ChartPalette = typeof LIGHT;

const DARK: ChartPalette = {
    blue: '#388BFF',
    green: '#2A9D6A',
    orange: '#D9630C',
    neutral: '#738496',
    text: '#B6C2CF',
    muted: '#8C9BAB',
    grid: '#38414A',
    border: '#38414A',
    surface: '#282E33',
    series: ['#388BFF', '#D9630C', '#2A9D6A', '#9F73E0', '#B08F00'],
};

function subscribe(onChange: () => void) {
    const observer = new MutationObserver(onChange);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
    return () => observer.disconnect();
}

export function useIsDark(): boolean {
    return useSyncExternalStore(
        subscribe,
        () => document.documentElement.classList.contains('dark'),
        () => false,
    );
}

export function useChartPalette(): ChartPalette {
    return useIsDark() ? DARK : LIGHT;
}

/** Shared look of every report chart: quiet axes, one tooltip style, legend at the bottom. */
export function chartFrame(palette: ChartPalette, { legend = true }: { legend?: boolean } = {}) {
    const axisLabel = { color: palette.muted, fontSize: 11 };
    return {
        base: {
            animationDuration: 300,
            textStyle: { fontFamily: 'Inter, sans-serif' },
            grid: { left: 8, right: 20, top: 24, bottom: legend ? 36 : 8, containLabel: true },
            legend: {
                show: legend,
                bottom: 0,
                icon: 'roundRect',
                itemWidth: 10,
                itemHeight: 10,
                itemGap: 20,
                textStyle: { color: palette.text, fontSize: 12 },
            },
            tooltip: {
                trigger: 'axis' as const,
                confine: true,
                backgroundColor: palette.surface,
                borderColor: palette.border,
                textStyle: { color: palette.text, fontSize: 12 },
                axisPointer: { type: 'line' as const, lineStyle: { color: palette.muted, width: 1 } },
            },
        } satisfies EChartsOption,
        category: {
            type: 'category' as const,
            axisLine: { lineStyle: { color: palette.border } },
            axisTick: { show: false },
            axisLabel: { ...axisLabel, hideOverlap: true },
        },
        value: {
            type: 'value' as const,
            min: 0,
            minInterval: 1,
            axisLabel,
            splitLine: { lineStyle: { color: palette.grid, width: 1 } },
        },
    };
}

export function useChartFrame(options?: { legend?: boolean }) {
    const palette = useChartPalette();
    const legend = options?.legend;
    return useMemo(() => ({ palette, ...chartFrame(palette, { legend }) }), [palette, legend]);
}

/** A dashed line across the plot that names its own value. */
export function referenceLines(palette: ChartPalette, lines: { label: string; value: number }[]) {
    return {
        silent: true,
        symbol: 'none',
        z: 6,
        lineStyle: { color: palette.muted, width: 1.5, type: [6, 4] },
        data: lines.map(({ label, value }) => ({
            yAxis: value,
            label: {
                formatter: () => label,
                position: 'insideEndTop' as const,
                color: palette.text,
                fontSize: 11,
                backgroundColor: palette.surface,
                padding: [2, 4],
                borderRadius: 3,
            },
        })),
    };
}

export function bar(color: string) {
    return { type: 'bar' as const, barMaxWidth: 24, itemStyle: { color, borderRadius: [4, 4, 0, 0] } };
}

export function line(color: string, { wash = false }: { wash?: boolean } = {}) {
    return {
        type: 'line' as const,
        symbol: 'circle',
        symbolSize: 8,
        showSymbol: false,
        lineStyle: { width: 2, color },
        itemStyle: { color },
        ...(wash ? { areaStyle: { color, opacity: 0.1 } } : {}),
    };
}
