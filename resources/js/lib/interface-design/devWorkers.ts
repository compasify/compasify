/**
 * In development, scripts come from the dev server, and a browser starts workers only from the page's own
 * address. A small script made here may load the real one. Built files share the page's address.
 */
if (import.meta.env.DEV && typeof window !== 'undefined' && window.Worker) {
    window.Worker = class extends window.Worker {
        constructor(script: string | URL, options?: WorkerOptions) {
            const { href, origin, protocol } = new URL(script, window.location.href);
            const isElsewhere = protocol.startsWith('http') && origin !== window.location.origin;
            super(
                isElsewhere && options?.type === 'module'
                    ? URL.createObjectURL(new Blob([`import ${JSON.stringify(href)};`], { type: 'text/javascript' }))
                    : script,
                options,
            );
        }
    };
}
