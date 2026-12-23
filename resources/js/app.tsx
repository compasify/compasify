import '../css/app.css';
import { createInertiaApp, router, socketId } from '@inertiajs/react';
import { echo as liveEcho } from '@inertiajs/react/echo';
import { configureEcho, echo, echoIsConfigured } from '@laravel/echo-react';
import { applySystemBranding } from '@/lib/branding';
import { resolveReverbEndpoint } from '@/lib/reverb';
import type { SharedPageProps } from '@/types/auth';

if (typeof window !== 'undefined') {
    const reverbKey = import.meta.env.VITE_REVERB_APP_KEY || 'compasify-key';
    configureEcho({
        broadcaster: 'reverb',
        namespace: false,
        key: reverbKey,
        ...resolveReverbEndpoint(
            {
                host: import.meta.env.VITE_REVERB_HOST,
                port: import.meta.env.VITE_REVERB_PORT,
                scheme: import.meta.env.VITE_REVERB_SCHEME,
            },
            window.location,
            import.meta.env.DEV,
        ),
        enabledTransports: ['ws', 'wss'],
    });

    socketId.resolveUsing(() => (echoIsConfigured() ? echo().socketId() : undefined));

    router.on('navigate', (event) => {
        const props = event.detail.page.props as unknown as Partial<SharedPageProps>;
        applySystemBranding(props.systemBranding, props.appName);
    });
}

function getLiveAppName(): string {
    if (typeof window !== 'undefined' && window.__COMPASIFY_APP_NAME__) {
        return window.__COMPASIFY_APP_NAME__;
    }
    return import.meta.env.VITE_APP_NAME || 'Compasify';
}

type PageModule = { default?: React.ComponentType } & Record<string, unknown>;
const pageModules = import.meta.glob<PageModule>('./pages/**/*.tsx', { eager: false });

void createInertiaApp({
    serverHead: true,
    title: (title) => {
        const name = getLiveAppName();
        return title ? `${title} — ${name}` : name;
    },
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
