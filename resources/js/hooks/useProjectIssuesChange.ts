import { useEcho } from '@laravel/echo-react';
import { useEffect, useRef } from 'react';

/**
 * Calls `onChange` after issues of the project change in another tab, for another person or through the API.
 * A bulk change sends one event per issue, so a burst counts as one change.
 */
export function useProjectIssuesChange(projectId: number, onChange: () => void) {
    const latest = useRef(onChange);
    useEffect(() => {
        latest.current = onChange;
    });
    const timer = useRef<number | undefined>(undefined);
    useEcho(`projects.${projectId}.board`, ['BoardCardMoved', 'ProjectIssuesChanged', 'SprintUpdated'], () => {
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => latest.current(), 300);
    });
    useEffect(() => () => window.clearTimeout(timer.current), []);
}
