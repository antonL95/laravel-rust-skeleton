import { browserSupportsWebAuthn } from '@simplewebauthn/browser';
import { useSyncExternalStore } from 'react';

const subscribe = () => () => {};

export function usePasskeySupport(): boolean {
    return useSyncExternalStore(subscribe, browserSupportsWebAuthn, () => false);
}

export function isCancelled(error: unknown): boolean {
    return error instanceof Error && (error.name === 'NotAllowedError' || error.name === 'AbortError');
}

export function isAlreadyRegistered(error: unknown): boolean {
    return error instanceof Error && error.name === 'InvalidStateError';
}
