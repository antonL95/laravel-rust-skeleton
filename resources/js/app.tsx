import '../css/app.css';
import { createInertiaApp, router, socketId } from '@inertiajs/react';
import { configureEcho, echo } from '@laravel/echo-react';

import { initializeTheme } from './hooks/use-appearance';
import ToastLayout from './layouts/toast-layout';

const realtimeEnabled = typeof window !== 'undefined' && Boolean(import.meta.env.VITE_REVERB_APP_KEY);

configureEcho({
    broadcaster: realtimeEnabled ? 'reverb' : 'null',
    namespace: false,
});

if (realtimeEnabled) {
    socketId.resolveUsing(() => echo().socketId());
}

const appName = import.meta.env.VITE_APP_NAME || 'Laravel';

void createInertiaApp({
    title: (title) => (title ? `${title} - ${appName}` : appName),
    serverHead: true,
    layout: () => ToastLayout,
    progress: {
        color: '#4B5563',
    },
    defaults: {
        visitOptions: () => ({ viewTransition: true }),
    },
});

initializeTheme();

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
