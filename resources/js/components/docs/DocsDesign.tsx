import { useCallback, useEffect, useState } from 'react';
import type { PageFileAction } from '@/components/docs/PageHeader';
import type { SyncStatus } from '@/components/docs/PresenceSyncBar';
import { DesignEditor } from '@/components/design/DesignEditor';
import { EmptyState } from '@/components/empty/EmptyState';
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';
import { DesignEngine, fontsOf } from '@/lib/design/engine';
import type { DesignPayload } from '@/lib/design/useDesign';
import { docsRequest } from '@/lib/docsApi';
import type { DesignBrand } from '@/types/design';

interface Loaded {
    engine: DesignEngine;
    payload: DesignPayload;
}

/** The design of a docs page: the engine, the fonts and the document are fetched before it opens. */
export function DocsDesign({
    pageId,
    isSlides,
    editable,
    canExport,
    aiEnabled,
    onStatusChange,
    onFileActions,
}: {
    pageId: number;
    /** The page is a presentation, whose slides are the pages of a design. */
    isSlides: boolean;
    editable: boolean;
    canExport: boolean;
    aiEnabled: boolean;
    onStatusChange: (status: SyncStatus) => void;
    onFileActions: (actions: PageFileAction[]) => void;
}) {
    const { t } = useTranslation();
    const [loaded, setLoaded] = useState<Loaded | null>(null);
    const [brand, setBrand] = useState<DesignBrand | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);

    const reloadBrand = useCallback(async () => {
        const answer = await docsRequest<DesignBrand>('GET', '/design/brand');
        if (!answer.data) return;
        if (loaded) loaded.engine.fonts = answer.data.fonts;
        setBrand(answer.data);
    }, [loaded]);

    useEffect(() => {
        let active = true;
        setError(null);
        const open = async () => {
            const [brandAnswer, design] = await Promise.all([
                docsRequest<DesignBrand>('GET', '/design/brand'),
                docsRequest<DesignPayload>('GET', `/docs/${pageId}/design`),
            ]);
            if (!brandAnswer.data || !design.data) throw new Error(design.message ?? brandAnswer.message ?? '');
            const engine = await DesignEngine.open(brandAnswer.data.fonts, `/docs/${pageId}/assets/`);
            await engine.needFonts(fontsOf(design.data.document));
            if (!active) return;
            setBrand(brandAnswer.data);
            setLoaded({ engine, payload: design.data });
        };
        open().catch((cause: unknown) => active && setError(cause instanceof Error ? cause.message : String(cause)));
        return () => {
            active = false;
        };
    }, [pageId, attempt]);

    if (loaded && brand) {
        return (
            <DesignEditor
                engine={loaded.engine}
                pageId={pageId}
                isSlides={isSlides}
                payload={loaded.payload}
                brand={brand}
                reloadBrand={reloadBrand}
                editable={editable}
                canExport={canExport}
                aiEnabled={aiEnabled}
                onStatus={onStatusChange}
                onFileActions={onFileActions}
            />
        );
    }
    if (error !== null) {
        return (
            <EmptyState
                variant="board"
                title={t('errors.serverErrorTitle')}
                description={error}
                actionLabel={t('docs.blocked.retry')}
                onAction={() => setAttempt(attempt + 1)}
            />
        );
    }
    return <Skeleton className="min-h-0 w-full flex-1 rounded-none" />;
}
