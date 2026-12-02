import { usePage } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import { useEffect, useRef } from 'react';
import { toast } from 'sonner';

import { Toaster } from '@/components/ui/sonner';
import { type FlashData, type SharedData } from '@/types';

const toastTypes = ['success', 'error', 'info'] as const;

function isFlashData(value: unknown): value is FlashData {
    if (typeof value !== 'object' || value === null) {
        return false;
    }

    const { type, title, description } = value as Record<string, unknown>;

    return (
        typeof type === 'string' &&
        (toastTypes as readonly string[]).includes(type) &&
        typeof title === 'string' &&
        (description === undefined || description === null || typeof description === 'string')
    );
}

function showToast({ type, title, description }: FlashData) {
    toast[type](title, { description: description ?? undefined });
}

function FlashToasts() {
    const { toast: flashed } = usePage().flash;
    const shown = useRef<unknown>(null);

    useEffect(() => {
        if (flashed === shown.current) {
            return;
        }

        shown.current = flashed;

        if (isFlashData(flashed)) {
            showToast(flashed);
        }
    }, [flashed]);

    return null;
}

function UserToasts({ userId }: { userId: number }) {
    useEcho<unknown>(`users.${userId}`, 'FlashMessage', (event) => {
        if (isFlashData(event)) {
            showToast(event);
        }
    });

    return null;
}

export default function Toast() {
    const { auth } = usePage<SharedData>().props;

    return (
        <>
            <Toaster />
            <FlashToasts />
            {auth?.user ? <UserToasts userId={auth.user.id} /> : null}
        </>
    );
}
