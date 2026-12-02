import { fileURLToPath, URL } from 'node:url';
import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import { wgslVitePlugin } from '@vgpu/wgsl/loader-vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins, loadEnv, type ServerOptions } from 'vite-plus';

function containerServer(mode: string): ServerOptions {
    const origin = process.env.DEV_VITE_ORIGIN;
    const appUrl = loadEnv(mode, process.cwd(), 'APP_URL').APP_URL;

    if (!origin || !appUrl) {
        return { host: 'localhost' };
    }

    const url = new URL(origin);

    return {
        host: '0.0.0.0',
        port: 5173,
        strictPort: true,
        origin: url.origin,
        allowedHosts: [url.hostname],
        cors: { origin: new URL(appUrl).origin },
        hmr: { protocol: 'wss', host: url.hostname, clientPort: 443 },
    };
}

export default defineConfig(({ mode }) => ({
    lint: {
        ignorePatterns: ['public/**', 'bootstrap/ssr/**', 'storage/**', 'target/**'],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', 'resources/views/**', 'compose.dev.yaml', 'docker-compose.yaml', 'solo.yml'],
    },
    resolve: {
        alias: {
            '@': fileURLToPath(new URL('./resources/js', import.meta.url)),
        },
    },
    plugins: lazyPlugins(() => [
        laravel({
            input: 'resources/js/app.tsx',
            refresh: ['resources/views/**'],
            detectTls: false,
        }),
        inertia({ ssr: { host: '127.0.0.1' } }),
        react(),
        tailwindcss(),
        wgslVitePlugin(),
    ]),
    server: {
        ...containerServer(mode),
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
}));
