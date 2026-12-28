import fs from 'node:fs';
import { fileURLToPath } from 'node:url';
import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import type { Plugin } from 'vite';
import { defineConfig, lazyPlugins } from 'vite-plus';

const isTest = process.env.VITEST === 'true';
const isSsrBuild = process.argv.includes('--ssr');
const enableInertiaSsr = process.env.INERTIA_SSR === 'true' || isSsrBuild;
const projectRootPattern = fileURLToPath(new URL('.', import.meta.url))
    .replace(/[\\/]+$/, '')
    .split(/[\\/]/)
    .map((segment) => segment.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
    .join('[\\\\/]');
const rootIgnoredDirs = new RegExp(
    `^(?:${projectRootPattern}[\\\\/])?(?:crates|database|docs|public[\\\\/]build|src|storage|tests)(?:[\\\\/]|$)`,
    'i',
);

function splitMermaidParserPlugin(): Plugin {
    const VIRTUAL_BASE_ID = 'virtual:mermaid-parser-base';
    const RESOLVED_VIRTUAL_BASE_ID = `\0${VIRTUAL_BASE_ID}`;
    const TARGET_SUFFIX = '@mermaid-js/parser/dist/chunks/mermaid-parser.core/chunk-NGNAAXSQ.mjs';
    let cachedBaseCode: string | null = null;

    const splitSource = (code: string): { baseCode: string; tailCode: string } | null => {
        const marker = '\n// ../../node_modules/.pnpm/chevrotain-allstar';
        const splitOffset = code.indexOf(marker);
        if (splitOffset === -1) return null;

        const partA = code.slice(0, splitOffset);
        const partB = code.slice(splitOffset + 1);
        const declNames = new Set<string>();
        const declRegex = /^(?:var|let|const|function|class)\s+([A-Za-z_$][A-Za-z0-9_$]*)/gm;
        let m: RegExpExecArray | null;
        while ((m = declRegex.exec(partA)) !== null) {
            declNames.add(m[1]);
        }
        const usedInB = [...declNames].filter((name) => new RegExp(`\\b${name}\\b`).test(partB));
        if (usedInB.length === 0) return null;

        const exportClause = usedInB.join(', ');
        return {
            baseCode: `${partA}\nexport { ${exportClause} };\n`,
            tailCode: `import { ${exportClause} } from '${VIRTUAL_BASE_ID}';\n${partB}`,
        };
    };

    return {
        name: 'split-mermaid-parser-chunk',
        enforce: 'pre',
        resolveId(id) {
            if (id === VIRTUAL_BASE_ID) return RESOLVED_VIRTUAL_BASE_ID;
            return null;
        },
        load(id) {
            if (id === RESOLVED_VIRTUAL_BASE_ID) {
                return cachedBaseCode;
            }
            const normalized = id.replace(/\\/g, '/');
            if (normalized.endsWith(TARGET_SUFFIX)) {
                const raw = fs.readFileSync(id, 'utf8');
                const split = splitSource(raw);
                if (!split) return null;
                cachedBaseCode = split.baseCode;
                return split.tailCode;
            }
            return null;
        },
    };
}

function elkWorkerShimPlugin(): Plugin {
    const shimPath = fileURLToPath(new URL('./resources/js/lib/elkWorkerShim.ts', import.meta.url));
    return {
        name: 'elk-worker-shim',
        // Keep the ?url Web Worker shim scoped to production client builds:
        // Vite's dev dependency optimizer (Rolldown) does not run the ?url asset loader.
        apply: 'build',
        config() {
            return {
                resolve: {
                    alias: {
                        'elkjs/lib/elk.bundled.js': shimPath,
                    },
                },
            };
        },
    };
}

const engine = (names: string[]) => names.map((name) => `@open-pencil/${name}`);

export default defineConfig({
    define: {
        __VUE_OPTIONS_API__: 'false',
        __VUE_PROD_DEVTOOLS__: 'false',
        __VUE_PROD_HYDRATION_MISMATCH_DETAILS__: 'false',
    },
    // The interface design engine finds its workers, WebAssembly and fonts next to its own files, so
    // the dev server must not bundle it. Its CommonJS dependencies still have to be, and so do those
    // made of hundreds of small files, which the browser would otherwise fetch one by one.
    optimizeDeps: {
        exclude: engine([
            'canvaskit',
            'comark',
            'core',
            'design-jsx',
            'dom-css',
            'drawio',
            'emit',
            'fig',
            'html-engine',
            'kiwi',
            'mermaid',
            'pen',
            'scene-graph',
            'sketch',
            'std',
            'taffy',
            'vue',
        ]),
        include: engine([
            'comark > comark',
            'comark > comark/plugins/attributes',
            'comark > comark/plugins/components',
            'comark > comark/plugins/task-list',
            'comark > comark/utils',
            'core > @iconify/utils',
            'core > @noble/hashes/sha2.js',
            'core > @noble/hashes/utils.js',
            'core > @xmldom/xmldom',
            'core > comark/auto-close',
            'core > comark/core',
            'core > comark/plugins/frontmatter',
            'core > comark/plugins/html',
            'core > comark/plugins/linkify',
            'core > comark/render',
            'core > culori',
            'core > diff',
            'core > elkjs/lib/elk-api.js',
            'core > elkjs/lib/elk.bundled.js',
            'core > entities',
            'core > es-toolkit',
            'core > es-toolkit/array',
            'core > es-toolkit/function',
            'core > es-toolkit/math',
            'core > es-toolkit/object',
            'core > es-toolkit/predicate',
            'core > es-toolkit/promise',
            'core > es-toolkit/string',
            'core > file-type',
            'core > pixelmatch',
            'core > pptxgenjs',
            'core > property-information',
            'core > svgpath',
            'core > unifont',
            'core > whatwg-mimetype',
            'design-jsx > sucrase',
            'dom-css > @acemir/cssom',
            'dom-css > css-tree',
            'dom-css > cssesc',
            'dom-css > postcss-value-parser',
            'dom-css > twirlwind',
            'emit > jsesc',
            'mermaid > yaml',
            'scene-graph > @noble/hashes/legacy.js',
            'scene-graph > bidi-js',
            'scene-graph > image-size',
            'vue > @nanostores/i18n',
            'vue > @nanostores/vue',
            'vue > @tanstack/hotkeys',
            'vue > @vueuse/core',
            'vue > motion-dom',
            'vue > motion-v',
            'vue > nanostores',
            'vue > reka-ui',
        ]),
    },
    lint: {
        ignorePatterns: [
            '.agents/**',
            '.claude/**',
            'public/**',
            'bootstrap/ssr/**',
            'storage/**',
            'target/**',
            'target-tests/**',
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
            'target-tests/**',
            'public/**',
            'storage/**',
            // CPK signed inputs are canonical compact JSON. CI checks the raw
            // bytes, hashes and migrations in scripts/app-profile-bytes.test.mjs.
            'crates/test-cases/compasify-app.json',
            'crates/test-cases/compasify-app-v2.json',
            'crates/test-cases/examples/http-probe/compasify-app.json',
            'crates/test-cases/migrations/1.json',
            'crates/test-cases/migrations/2.json',
            'crates/compasify-apps/src/actions/apps/host/profiles/v1.json',
            'crates/compasify-apps/src/actions/apps/host/profiles/v2.json',
            'crates/compasify-apps/src/actions/apps/host/profiles/http-probe.json',
            'crates/compasify-apps/src/actions/apps/host/profiles/1.json',
            'crates/compasify-apps/src/actions/apps/host/profiles/2.json',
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
                                name: 'vendor-collab',
                                test: /[\\/]node_modules[\\/](yjs|y-prosemirror|y-protocols|lib0)[\\/]/,
                                priority: 30,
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
                                name: 'vendor-mermaid-parser-base',
                                test: /virtual:mermaid-parser-base/,
                                priority: 35,
                            },
                            {
                                name: 'vendor-langium',
                                test: /[\\/]node_modules[\\/]langium[\\/]/,
                                priority: 25,
                            },
                            {
                                name: 'vendor-chevrotain',
                                test: /[\\/]node_modules[\\/](chevrotain|@chevrotain)[\\/]/,
                                priority: 25,
                            },
                            {
                                name: 'vendor-lodash',
                                test: /[\\/]node_modules[\\/]lodash-es[\\/]/,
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
        !isTest && !isSsrBuild && elkWorkerShimPlugin(),
        !isTest && !isSsrBuild && splitMermaidParserPlugin(),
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
                /(^|[\\/])(\.agents|\.cargo|\.git|\.idea|node_modules|target|target-tests)([\\/]|$)/,
                rootIgnoredDirs,
            ],
            ...(process.env.DOCKER_DEV === 'true' && {
                usePolling: true,
                interval: 1000,
                binaryInterval: 3000,
            }),
        },
    },
});
