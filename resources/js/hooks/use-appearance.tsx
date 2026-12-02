import { useCallback, useEffect, useSyncExternalStore } from 'react';

export type Appearance = 'light' | 'dark' | 'system';

const prefersDark = () => {
    if (typeof window === 'undefined') {
        return false;
    }

    return window.matchMedia('(prefers-color-scheme: dark)').matches;
};

const setCookie = (name: string, value: string, days = 365) => {
    if (typeof document === 'undefined') {
        return;
    }

    const maxAge = days * 24 * 60 * 60;
    const secure = window.location.protocol === 'https:' ? ';Secure' : '';
    document.cookie = `${name}=${value};path=/;max-age=${maxAge};SameSite=Lax${secure}`;
};

const applyTheme = (appearance: Appearance) => {
    const isDark = appearance === 'dark' || (appearance === 'system' && prefersDark());

    document.documentElement.classList.toggle('dark', isDark);
    document.documentElement.style.colorScheme = isDark ? 'dark' : 'light';
};

const mediaQuery = () => {
    if (typeof window === 'undefined') {
        return null;
    }

    return window.matchMedia('(prefers-color-scheme: dark)');
};

const handleSystemThemeChange = () => {
    const currentAppearance = (localStorage.getItem('appearance') as Appearance | null) ?? 'system';
    applyTheme(currentAppearance);
};

export function initializeTheme() {
    if (typeof window === 'undefined') {
        return;
    }

    const savedAppearance = (localStorage.getItem('appearance') as Appearance | null) ?? 'system';
    applyTheme(savedAppearance);
    mediaQuery()?.addEventListener('change', handleSystemThemeChange);
}

const appearanceListeners = new Set<() => void>();

const subscribeToAppearance = (listener: () => void) => {
    appearanceListeners.add(listener);

    return () => {
        appearanceListeners.delete(listener);
    };
};

const readAppearance = (): Appearance => (localStorage.getItem('appearance') as Appearance | null) ?? 'system';

const readServerAppearance = (): Appearance => 'system';

export function useAppearance() {
    const appearance = useSyncExternalStore(subscribeToAppearance, readAppearance, readServerAppearance);

    const updateAppearance = useCallback((mode: Appearance) => {
        localStorage.setItem('appearance', mode);
        setCookie('appearance', mode);
        applyTheme(mode);
        appearanceListeners.forEach((listener) => listener());
    }, []);

    useEffect(() => {
        applyTheme(appearance);
        mediaQuery()?.addEventListener('change', handleSystemThemeChange);

        return () => mediaQuery()?.removeEventListener('change', handleSystemThemeChange);
    }, [appearance]);

    return { appearance, updateAppearance } as const;
}
