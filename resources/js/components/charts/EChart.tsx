import type { EChartsOption } from 'echarts';
import { BarChart, LineChart, PieChart, ScatterChart } from 'echarts/charts';
import { DatasetComponent, GridComponent, LegendComponent, TitleComponent, TooltipComponent } from 'echarts/components';
import * as echarts from 'echarts/core';
import { CanvasRenderer } from 'echarts/renderers';
import { useEffect, useRef, useState } from 'react';

echarts.use([
    BarChart,
    LineChart,
    PieChart,
    ScatterChart,
    DatasetComponent,
    GridComponent,
    LegendComponent,
    TitleComponent,
    TooltipComponent,
    CanvasRenderer,
]);

export function EChart({
    option,
    height = 360,
    className = '',
    testId,
}: {
    option: EChartsOption;
    height?: number;
    className?: string;
    testId?: string;
}) {
    const containerRef = useRef<HTMLDivElement | null>(null);
    const chartRef = useRef<echarts.ECharts | null>(null);
    const [isDark, setIsDark] = useState(() =>
        typeof document !== 'undefined' ? document.documentElement.classList.contains('dark') : false,
    );

    useEffect(() => {
        if (typeof document === 'undefined') return;
        const observer = new MutationObserver(() => {
            setIsDark(document.documentElement.classList.contains('dark'));
        });
        observer.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
        return () => observer.disconnect();
    }, []);

    useEffect(() => {
        const el = containerRef.current;
        if (!el) return;

        if (chartRef.current) {
            chartRef.current.dispose();
        }
        const chart = echarts.init(el, isDark ? 'dark' : undefined);
        chartRef.current = chart;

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
            className={`w-full ${className}`}
            style={{ height: `${height}px` }}
        />
    );
}
