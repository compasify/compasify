import { createContext, type ReactNode, use, useEffect, useReducer, useRef, useState } from 'react';
import { ReactiveEffect } from 'vue';
import type { InterfaceSession } from '@/lib/interface-design/session';

export const InterfaceContext = createContext<InterfaceSession | null>(null);

export function useSession(): InterfaceSession {
    const session = use(InterfaceContext);
    if (!session) throw new Error('This needs an open interface design.');
    return session;
}

export function useInterfaceEditor() {
    return useSession().editor;
}

/** Keeps engine logic (a `use…` function of `@open-pencil/vue`) running for as long as the component is shown. */
export function useEngine<T>(logic: () => T): T {
    const session = useSession();
    const [running] = useState(() => session.setup(logic));
    useEffect(() => running.stop, [running]);
    return running.value;
}

/** A component that is drawn again when engine state it read while drawing changes. */
export function observed<P extends object>(draw: (props: P) => ReactNode) {
    function Observed(props: P): ReactNode {
        const [, redraw] = useReducer((count: number) => count + 1, 0);
        const watching = useRef<ReactiveEffect<ReactNode> | null>(null);
        const live = useRef(true);
        if (!watching.current) {
            const effect = new ReactiveEffect<ReactNode>(() => null);
            let queued = false;
            effect.scheduler = () => {
                if (queued) return;
                queued = true;
                queueMicrotask(() => {
                    queued = false;
                    if (live.current) redraw();
                });
            };
            watching.current = effect;
        }
        useEffect(() => {
            live.current = true;
            return () => {
                live.current = false;
                watching.current?.stop();
                watching.current = null;
            };
        }, []);
        watching.current.fn = () => draw(props);
        return watching.current.run();
    }
    Observed.displayName = `Observed(${draw.name})`;
    return Observed;
}
