import { usePage } from '@inertiajs/react';
import { createContext, useContext, useEffect, useState, type ReactNode } from 'react';
import { EMPTY_FILTERS, type BoardFilters } from '@/components/boards/boardView';
import { initialSharedFilters, sharedQuery, type BoardFilterSnapshot } from '@/lib/views/sharedFilters';
import { useProjectFilterPreferences } from './useProjectPreferences';

const QueryContext = createContext('');
const PublishContext = createContext<(value: string) => void>(() => {});
type PublishedBoardFilters = BoardFilterSnapshot & { hasUnappliedJql: boolean };
const BoardFiltersContext = createContext<PublishedBoardFilters | undefined>(undefined);
const PublishBoardFiltersContext = createContext<(value: PublishedBoardFilters | undefined) => void>(() => {});
const emptyQuery = sharedQuery(EMPTY_FILTERS);

export function SharedFilterProvider({ children }: { children: ReactNode }) {
    const [query, setQuery] = useState('');
    const [boardFilters, setBoardFilters] = useState<PublishedBoardFilters>();
    return (
        <QueryContext.Provider value={query}>
            <PublishContext.Provider value={setQuery}>
                <BoardFiltersContext.Provider value={boardFilters}>
                    <PublishBoardFiltersContext.Provider value={setBoardFilters}>
                        {children}
                    </PublishBoardFiltersContext.Provider>
                </BoardFiltersContext.Provider>
            </PublishContext.Provider>
        </QueryContext.Provider>
    );
}

export function useTabQuery() {
    return useContext(QueryContext);
}

export function useBoardFilterSnapshot() {
    return useContext(BoardFiltersContext);
}

export function usePublishBoardFilterSnapshot(snapshot: PublishedBoardFilters | undefined) {
    const publish = useContext(PublishBoardFiltersContext);
    useEffect(() => {
        publish(snapshot);
        return () => publish(undefined);
    }, [publish, snapshot]);
}

export function usePublishFilters(projectId: number, filters: BoardFilters) {
    const publish = useContext(PublishContext);
    const { filters: saved } = useProjectFilterPreferences(projectId);
    const query = sharedQuery(filters);
    const { url } = usePage();
    const explicit = Boolean(saved) || new URLSearchParams(url.split('?')[1]).has('shared');
    useEffect(() => {
        publish(explicit || query !== emptyQuery ? query : '');
        return () => publish('');
    }, [query, explicit, publish]);
}

export function useInitialSharedFilters(projectId: number) {
    const { filters } = useProjectFilterPreferences(projectId);
    const { url } = usePage();
    return initialSharedFilters(url, filters);
}
