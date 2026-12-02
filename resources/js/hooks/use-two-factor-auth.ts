import { router } from '@inertiajs/react';
import { useCallback, useState } from 'react';

import { jsonFetch } from '@/lib/http';

export const OTP_MAX_LENGTH = 6;

const CONFIRMATION_REQUIRED = 423;
const TOO_MANY_REQUESTS = 429;

interface Result<T> {
    ok: boolean;
    status: number;
    confirmationRequired: boolean;
    data: T | null;
}

export type ConfirmOutcome =
    | { outcome: 'confirmed' }
    | { outcome: 'redirected' }
    | { outcome: 'failed'; error: string };

async function send<T>(url: string, method = 'GET', body?: unknown): Promise<Result<T>> {
    try {
        const response = await jsonFetch(url, {
            method,
            body: body === undefined ? undefined : JSON.stringify(body),
        });

        const data = response.status === 204 ? null : ((await response.json().catch(() => null)) as T | null);

        return {
            ok: response.ok,
            status: response.status,
            confirmationRequired: response.status === CONFIRMATION_REQUIRED,
            data,
        };
    } catch {
        return { ok: false, status: 0, confirmationRequired: false, data: null };
    }
}

function redirectWhenConfirmationRequired(...results: Result<unknown>[]): boolean {
    if (!results.some((result) => result.confirmationRequired)) {
        return false;
    }

    router.visit('/settings/security');

    return true;
}

function failureKey(result: Result<unknown>, fallback: string): string {
    return result.status === TOO_MANY_REQUESTS ? 'settings.two_factor.error_too_many' : fallback;
}

export function useTwoFactorAuth() {
    const [qrCodeDataUrl, setQrCodeDataUrl] = useState<string | null>(null);
    const [manualSetupKey, setManualSetupKey] = useState<string | null>(null);
    const [recoveryCodes, setRecoveryCodes] = useState<string[]>([]);
    const [setupErrorKeys, setSetupErrorKeys] = useState<string[]>([]);
    const [errorKey, setErrorKey] = useState<string | null>(null);

    const clearSetupData = useCallback(() => {
        setQrCodeDataUrl(null);
        setManualSetupKey(null);
        setSetupErrorKeys([]);
    }, []);

    const clearError = useCallback(() => setErrorKey(null), []);

    const enable = useCallback(async (): Promise<boolean> => {
        const result = await send('/user/two-factor-authentication', 'POST');

        if (redirectWhenConfirmationRequired(result)) {
            return false;
        }

        setErrorKey(result.ok ? null : failureKey(result, 'settings.two_factor.error_setup'));

        if (result.ok) {
            setRecoveryCodes([]);
        }

        return result.ok;
    }, []);

    const fetchSetupData = useCallback(async (): Promise<void> => {
        setSetupErrorKeys([]);

        const [qr, key] = await Promise.all([
            send<{ svg: string }>('/user/two-factor-qr-code'),
            send<{ secretKey: string }>('/user/two-factor-secret-key'),
        ]);

        if (redirectWhenConfirmationRequired(qr, key)) {
            return;
        }

        setQrCodeDataUrl(qr.ok ? (qr.data?.svg ?? null) : null);
        setManualSetupKey(key.ok ? (key.data?.secretKey ?? null) : null);
        setSetupErrorKeys([
            ...(qr.ok ? [] : [failureKey(qr, 'settings.two_factor.error_qr')]),
            ...(key.ok ? [] : [failureKey(key, 'settings.two_factor.error_key')]),
        ]);
    }, []);

    const confirm = useCallback(async (code: string): Promise<ConfirmOutcome> => {
        const result = await send<{ errors?: { code?: string[] } }>(
            '/user/confirmed-two-factor-authentication',
            'POST',
            {
                code,
            },
        );

        if (redirectWhenConfirmationRequired(result)) {
            return { outcome: 'redirected' };
        }

        if (result.ok) {
            return { outcome: 'confirmed' };
        }

        return {
            outcome: 'failed',
            error:
                result.status === TOO_MANY_REQUESTS
                    ? 'settings.two_factor.error_too_many'
                    : (result.data?.errors?.code?.[0] ?? 'settings.two_factor.error_invalid_code'),
        };
    }, []);

    const fetchRecoveryCodes = useCallback(async (): Promise<boolean> => {
        const result = await send<{ recoveryCodes: string[] }>('/user/two-factor-recovery-codes');

        if (redirectWhenConfirmationRequired(result)) {
            return false;
        }

        if (result.ok) {
            setRecoveryCodes(result.data?.recoveryCodes ?? []);
        }

        setErrorKey(result.ok ? null : failureKey(result, 'settings.two_factor.error_recovery'));

        return result.ok;
    }, []);

    const regenerateRecoveryCodes = useCallback(async (): Promise<void> => {
        const result = await send<{ recoveryCodes: string[] }>('/user/two-factor-recovery-codes', 'POST');

        if (redirectWhenConfirmationRequired(result)) {
            return;
        }

        if (result.ok) {
            setRecoveryCodes(result.data?.recoveryCodes ?? []);
        }

        setErrorKey(result.ok ? null : failureKey(result, 'settings.two_factor.error_regenerate'));
    }, []);

    const disable = useCallback(async (): Promise<boolean> => {
        const result = await send('/user/two-factor-authentication', 'DELETE');

        if (redirectWhenConfirmationRequired(result)) {
            return false;
        }

        setErrorKey(result.ok ? null : failureKey(result, 'settings.two_factor.error_disable'));

        if (result.ok) {
            setRecoveryCodes([]);
        }

        return result.ok;
    }, []);

    return {
        qrCodeDataUrl,
        manualSetupKey,
        recoveryCodes,
        setupErrorKeys,
        errorKey,
        clearError,
        clearSetupData,
        enable,
        fetchSetupData,
        confirm,
        fetchRecoveryCodes,
        regenerateRecoveryCodes,
        disable,
    };
}
