import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins } from 'vite-plus';

const enableInertiaSsr = process.env.INERTIA_SSR === 'true' || process.argv.includes('--ssr');

export default defineConfig({
    lint: {
        ignorePatterns: ['public/**', 'bootstrap/ssr/**', 'storage/**', 'target/**', '**/target/**'],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', 'resources/views/**', '**/target/**', 'public/**', 'storage/**'],
    },
    plugins: lazyPlugins(() => [
        laravel({
            input: 'resources/js/app.tsx',
            refresh: ['resources/views/**'],
            // The Rust server uses HTTP by default.
            detectTls: false,
        }),
        inertia(enableInertiaSsr ? undefined : { ssr: false }),
        react(),
        tailwindcss(),
    ]),
    server: {
        host: process.env.DOCKER_DEV === 'true' ? '0.0.0.0' : 'localhost',
        ...(process.env.DOCKER_DEV === 'true' && {
            cors: true,
            origin: `http://localhost:${process.env.VITE_DEV_PORT || '5173'}`,
            hmr: { host: 'localhost', clientPort: Number(process.env.VITE_DEV_PORT || '5173') },
            strictPort: true,
        }),
        // The app writes to storage/ and Cargo to target/ (and crates/*/target): none of these are frontend sources.
        watch: {
            ignored: [
                /(^|[\\/])(\.agents|\.cargo|\.git|\.idea|crates|database|docs|node_modules|public[\\/]build|src|storage|target|tests)([\\/]|$)/,
            ],
            ...(process.env.DOCKER_DEV === 'true' && {
                usePolling: true,
                interval: 1000,
                binaryInterval: 3000,
            }),
        },
    },
});
