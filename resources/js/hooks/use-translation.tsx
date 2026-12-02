import { usePage } from '@inertiajs/react';

import { type SharedData } from '@/types';

function replacePlaceholders(text: string, params: Record<string, string | number>): string {
    return Object.entries(params).reduce(
        (result, [key, value]) => result.replace(new RegExp(`:${key}`, 'g'), () => String(value)),
        text,
    );
}

export function useTranslation() {
    const { translations } = usePage<SharedData>().props;

    return <T = string,>(key: string, params?: Record<string, string | number>): T => {
        const messages = translations?.messages;

        if (!messages) {
            return key as unknown as T;
        }

        if (messages[key] !== undefined) {
            const flatValue = messages[key];
            if (typeof flatValue === 'string' && params) {
                return replacePlaceholders(flatValue, params) as unknown as T;
            }

            return flatValue as T;
        }

        let value: unknown = messages;

        for (const part of key.split('.')) {
            if (value === undefined || value === null || typeof value !== 'object') {
                return key as unknown as T;
            }

            value = (value as Record<string, unknown>)[part];
        }

        if (typeof value === 'string' && params) {
            return replacePlaceholders(value, params) as unknown as T;
        }

        return value !== undefined ? (value as T) : (key as unknown as T);
    };
}
