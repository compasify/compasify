import { fileURLToPath } from 'node:url';
import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins } from 'vite-plus';

const isTest = process.env.VITEST === 'true';
const isSsrBuild = process.argv.includes('--ssr');
const enableInertiaSsr = process.env.INERTIA_SSR === 'true' || isSsrBuild;

export default defineConfig({
    lint: {
        ignorePatterns: [
            '.agents/**',
            '.claude/**',
            'public/**',
            'bootstrap/ssr/**',
            'storage/**',
            'target/**',
            '**/target/**',
        ],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: [
            '**/*.md',
            '.agents/**',
            '.claude/**',
            // Preserve provider wire fixtures and embedded GraphQL query text.
            'crates/sync-*/tests/fixtures/**',
            'crates/sync-*/src/**/*.graphql',
            'resources/views/**',
            '**/target/**',
            'public/**',
            'storage/**',
            // CPK signed inputs are canonical compact JSON. CI checks the raw
            // bytes, hashes and migrations in scripts/app-profile-bytes.test.mjs.
            'crates/test-cases/compasify-app.json',
            'crates/test-cases/compasify-app-v2.json',
            'crates/test-cases/examples/http-probe/compasify-app.json',
            'crates/test-cases/migrations/1.json',
            'crates/test-cases/migrations/2.json',
            'src/actions/apps/host/profiles/v1.json',
            'src/actions/apps/host/profiles/v2.json',
            'src/actions/apps/host/profiles/http-probe.json',
            'src/actions/apps/host/profiles/1.json',
            'src/actions/apps/host/profiles/2.json',
        ],
    },
    ...(!isSsrBuild && {
        build: {
            rolldownOptions: {
                output: {
                    codeSplitting: {
                        groups: [
                            {
                                name: 'vendor-react',
                                test: /[\\/]node_modules[\\/](react|react-dom|scheduler)[\\/]/,
                                priority: 40,
                            },
                            {
                                name: 'vendor-inertia',
                                test: /[\\/]node_modules[\\/]@inertiajs[\\/]/,
                                priority: 35,
                            },
                            {
                                name: 'vendor-realtime',
                                test: /[\\/]node_modules[\\/](@laravel[\\/]echo-react|laravel-echo|pusher-js)[\\/]/,
                                priority: 30,
                            },
                            {
                                name: 'vendor-prosemirror',
                                test: /[\\/]node_modules[\\/](prosemirror-|@tiptap[\\/]pm|orderedmap|rope-sequence|w3c-keyname)[\\/]/,
                                priority: 35,
                            },
                            {
                                name: 'vendor-tiptap',
                                test: /[\\/]node_modules[\\/](@tiptap|linkifyjs)[\\/]/,
                                priority: 30,
                            },
                            {
                                name: 'vendor-lowlight',
                                test: /[\\/]node_modules[\\/](lowlight|highlight\.js|hast-|fault|devlop|unist-)[\\/]/,
                                priority: 30,
                            },
                            {
                                name: 'vendor-echarts-zrender',
                                test: /[\\/]node_modules[\\/]zrender[\\/]/,
                                priority: 35,
                            },
                            {
                                name: 'vendor-echarts',
                                test: /[\\/]node_modules[\\/]echarts[\\/]/,
                                priority: 30,
                            },
                            {
                                name: 'vendor-dnd',
                                test: /[\\/]node_modules[\\/]@dnd-kit[\\/]/,
                                priority: 25,
                            },
                            {
                                name: 'vendor-radix',
                                test: /[\\/]node_modules[\\/](@radix-ui|@floating-ui|cmdk|sonner|aria-hidden|react-remove-scroll)[\\/]/,
                                priority: 25,
                            },
                            {
                                name: 'vendor-lucide',
                                test: /[\\/]node_modules[\\/]lucide-react[\\/]/,
                                priority: 25,
                            },
                            {
                                name: 'vendor-tanstack',
                                test: /[\\/]node_modules[\\/]@tanstack[\\/]/,
                                priority: 25,
                            },
                            {
                                name: 'i18n-en',
                                test: /[\\/]resources[\\/]js[\\/]i18n[\\/]en\.ts$/,
                                priority: 20,
                            },
                            {
                                name: 'i18n-vi',
                                test: /[\\/]resources[\\/]js[\\/]i18n[\\/]vi\.ts$/,
                                priority: 20,
                            },
                        ],
                    },
                },
            },
        },
    }),
    // Unit tests need the client alias, not Laravel's development HMR server.
    ...(isTest && { resolve: { alias: { '@': fileURLToPath(new URL('./resources/js', import.meta.url)) } } }),
    plugins: lazyPlugins(() => [
        !isTest &&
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
