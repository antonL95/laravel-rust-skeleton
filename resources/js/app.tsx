import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';

import { initializeTheme } from './hooks/use-appearance';

const appName = import.meta.env.VITE_APP_NAME || 'Laravel';

void createInertiaApp({
    title: (title) => (title ? `${title} - ${appName}` : appName),
    serverHead: true,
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
