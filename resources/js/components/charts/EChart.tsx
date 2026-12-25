import type { EChartsOption } from 'echarts';
import { BarChart, LineChart, PieChart, ScatterChart } from 'echarts/charts';
import {
    DatasetComponent,
    GridComponent,
    LegendComponent,
    MarkLineComponent,
    TitleComponent,
    TooltipComponent,
} from 'echarts/components';
import * as echarts from 'echarts/core';
import { CanvasRenderer } from 'echarts/renderers';
import { useEffect, useRef } from 'react';
import { useIsDark } from './chartPalette';

echarts.use([
    BarChart,
    LineChart,
    PieChart,
    ScatterChart,
    DatasetComponent,
    GridComponent,
    LegendComponent,
    MarkLineComponent,
    TitleComponent,
    TooltipComponent,
    CanvasRenderer,
]);

export function EChart({
    option,
    height = 360,
    className = '',
    testId,
    label,
    onSelect,
}: {
    option: EChartsOption;
    height?: number;
    className?: string;
    testId?: string;
    /** Describes the chart to people who cannot see it. */
    label?: string;
    onSelect?: (dataIndex: number, seriesIndex: number) => void;
}) {
    const containerRef = useRef<HTMLDivElement | null>(null);
    const chartRef = useRef<echarts.ECharts | null>(null);
    const isDark = useIsDark();
    const onSelectRef = useRef(onSelect);
    useEffect(() => {
        onSelectRef.current = onSelect;
    }, [onSelect]);

    useEffect(() => {
        const el = containerRef.current;
        if (!el) return;

        if (chartRef.current) {
            chartRef.current.dispose();
        }
        const chart = echarts.init(el, isDark ? 'dark' : undefined);
        chartRef.current = chart;
        chart.on('click', (event) => {
            if (event.componentType === 'series') onSelectRef.current?.(event.dataIndex, event.seriesIndex ?? 0);
        });

        const ro = new ResizeObserver(() => {
            chart.resize();
        });
        ro.observe(el);

        return () => {
            ro.disconnect();
            chart.dispose();
            chartRef.current = null;
        };
    }, [isDark]);

    useEffect(() => {
        if (!chartRef.current) return;
        chartRef.current.setOption(
            {
                backgroundColor: 'transparent',
                ...option,
            },
            { notMerge: true },
        );
    }, [option, isDark]);

    return (
        <div
            ref={containerRef}
            data-testid={testId}
            data-echart
            role={label ? 'img' : undefined}
            aria-label={label}
            className={`w-full ${className}`}
            style={{ height: `${height}px` }}
        />
    );
}

/** Saves every chart inside `container` as a PNG. */
export function downloadChartImages(container: HTMLElement, filename: string) {
    const charts = [...container.querySelectorAll<HTMLElement>('[data-echart]')].flatMap(
        (element) => echarts.getInstanceByDom(element) ?? [],
    );
    charts.forEach((chart, index) => {
        const link = document.createElement('a');
        link.href = chart.getDataURL({
            type: 'png',
            pixelRatio: 2,
            backgroundColor: getComputedStyle(document.documentElement).getPropertyValue('--bg-elevated').trim(),
        });
        link.download = `${filename}${charts.length > 1 ? `-${index + 1}` : ''}.png`;
        link.click();
    });
}
