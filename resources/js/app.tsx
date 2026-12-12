import '../css/app.css';
import { createInertiaApp, router, socketId } from '@inertiajs/react';
import { echo as liveEcho } from '@inertiajs/react/echo';
import { configureEcho, echo, echoIsConfigured } from '@laravel/echo-react';

if (typeof window !== 'undefined') {
    const reverbKey = import.meta.env.VITE_REVERB_APP_KEY || 'compasify-key';
    configureEcho({
        broadcaster: 'reverb',
        namespace: false,
        key: reverbKey,
        wsHost: import.meta.env.VITE_REVERB_HOST || window.location.hostname || 'localhost',
        wsPort: Number(import.meta.env.VITE_REVERB_PORT || 8080),
        wssPort: Number(import.meta.env.VITE_REVERB_PORT || 8080),
        forceTLS: (import.meta.env.VITE_REVERB_SCHEME || 'http') === 'https',
        enabledTransports: ['ws', 'wss'],
    });

    socketId.resolveUsing(() => (echoIsConfigured() ? echo().socketId() : undefined));
}

const appName = import.meta.env.VITE_APP_NAME || 'Compasify';

type PageModule = { default?: React.ComponentType } & Record<string, unknown>;
const pageModules = import.meta.glob<PageModule>('./pages/**/*.tsx', { eager: false });

void createInertiaApp({
    serverHead: true,
    title: (title) => (title ? `${title} — ${appName}` : appName),
    resolve: async (name) => {
        const loader = pageModules[`./pages/${name}.tsx`];
        if (!loader) {
            throw new Error(`Page not found: ${name}`);
        }
        const mod = await loader();
        return (mod.default ?? mod) as never;
    },
    ...(typeof window !== 'undefined' ? { live: liveEcho() } : {}),
    progress: {
        color: '#0C66E4',
    },
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
