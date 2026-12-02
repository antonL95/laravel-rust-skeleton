import { router } from '@inertiajs/react';
import { startRegistration, type PublicKeyCredentialCreationOptionsJSON } from '@simplewebauthn/browser';
import { KeyRound, LoaderCircle, Trash2 } from 'lucide-react';
import { useState } from 'react';

import HeadingSmall from '@/components/heading-small';
import InputError from '@/components/input-error';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { isAlreadyRegistered, isCancelled, usePasskeySupport } from '@/hooks/use-passkey-support';
import { useTranslation } from '@/hooks/use-translation';
import { sendJson } from '@/lib/http';

export interface PasskeyItem {
    id: string;
    name: string;
    authenticator: string | null;
    last_used_at: string | null;
    created_at: string;
}

interface Options {
    publicKey: PublicKeyCredentialCreationOptionsJSON;
}

interface Failure {
    message?: string;
}

const CONFIRMATION_REQUIRED = 423;
const TOO_MANY_REQUESTS = 429;
const PAGE_EXPIRED = 419;
const INVALID = 422;

function day(timestamp: string): string {
    return timestamp.slice(0, 10);
}

export default function PasskeysSection({ passkeys }: { passkeys: PasskeyItem[] }) {
    const t = useTranslation();
    const supported = usePasskeySupport();
    const [name, setName] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [confirmingId, setConfirmingId] = useState<string | null>(null);

    const failure = (status: number, data: Failure | null, fallback: string): string => {
        if (status === TOO_MANY_REQUESTS) {
            return t('settings.passkeys.error_too_many');
        }

        if (status === PAGE_EXPIRED) {
            return t('settings.passkeys.error_expired');
        }

        return status === INVALID && data?.message ? data.message : fallback;
    };

    const add = async () => {
        const trimmed = name.trim();

        if (trimmed === '') {
            setError(t('settings.passkeys.error_name'));

            return;
        }

        setBusy(true);
        setError(null);

        try {
            const options = await sendJson<Options & Failure>('/settings/passkeys/options', 'POST');

            if (options.status === CONFIRMATION_REQUIRED) {
                router.visit('/settings/security');

                return;
            }

            if (options.redirectedTo) {
                router.visit(options.redirectedTo);

                return;
            }

            if (!options.ok || !options.data?.publicKey) {
                setError(failure(options.status, options.data, t('settings.passkeys.error_generic')));

                return;
            }

            const credential = await startRegistration({ optionsJSON: options.data.publicKey });
            const stored = await sendJson<Failure>('/settings/passkeys', 'POST', { name: trimmed, credential });

            if (stored.status === CONFIRMATION_REQUIRED) {
                router.visit('/settings/security');

                return;
            }

            if (stored.redirectedTo) {
                router.visit(stored.redirectedTo);

                return;
            }

            if (!stored.ok) {
                setError(failure(stored.status, stored.data, t('settings.passkeys.error_generic')));

                return;
            }

            setName('');
            router.reload({ only: ['passkeys'] });
        } catch (caught) {
            if (isAlreadyRegistered(caught)) {
                setError(t('settings.passkeys.error_already_registered'));
            } else if (!isCancelled(caught)) {
                setError(t('settings.passkeys.error_generic'));
            }
        } finally {
            setBusy(false);
        }
    };

    const remove = async (id: string) => {
        setBusy(true);
        setError(null);

        try {
            const result = await sendJson<Failure>(`/settings/passkeys/${id}`, 'DELETE');

            if (result.status === CONFIRMATION_REQUIRED) {
                router.visit('/settings/security');

                return;
            }

            if (result.redirectedTo) {
                router.visit(result.redirectedTo);

                return;
            }

            if (!result.ok) {
                setError(failure(result.status, result.data, t('settings.passkeys.error_delete')));

                return;
            }

            setConfirmingId(null);
            router.reload({ only: ['passkeys'] });
        } finally {
            setBusy(false);
        }
    };

    return (
        <div className="space-y-6">
            <HeadingSmall title={t('settings.passkeys.title')} description={t('settings.passkeys.description')} />

            {passkeys.length === 0 ? (
                <p className="text-sm text-muted-foreground">{t('settings.passkeys.empty')}</p>
            ) : (
                <ul className="divide-y rounded-lg border">
                    {passkeys.map((passkey) => (
                        <li key={passkey.id} className="flex items-center justify-between gap-4 p-4">
                            <div className="flex min-w-0 items-center gap-3">
                                <KeyRound className="h-4 w-4 shrink-0 text-muted-foreground" />
                                <div className="min-w-0">
                                    <p className="truncate text-sm font-medium">{passkey.name}</p>
                                    <p className="text-xs text-muted-foreground">
                                        {passkey.last_used_at
                                            ? t('settings.passkeys.last_used_on', { date: day(passkey.last_used_at) })
                                            : t('settings.passkeys.never_used')}
                                    </p>
                                </div>
                            </div>

                            {confirmingId === passkey.id ? (
                                <div className="flex items-center gap-2">
                                    <Button
                                        variant="destructive"
                                        size="sm"
                                        disabled={busy}
                                        onClick={() => remove(passkey.id)}
                                    >
                                        {t('settings.passkeys.confirm_delete')}
                                    </Button>
                                    <Button variant="ghost" size="sm" onClick={() => setConfirmingId(null)}>
                                        {t('settings.passkeys.cancel_button')}
                                    </Button>
                                </div>
                            ) : (
                                <Button
                                    variant="ghost"
                                    size="sm"
                                    disabled={busy}
                                    onClick={() => setConfirmingId(passkey.id)}
                                >
                                    <Trash2 />
                                    {t('settings.passkeys.delete_button')}
                                </Button>
                            )}
                        </li>
                    ))}
                </ul>
            )}

            {supported ? (
                <div className="grid max-w-md gap-2">
                    <Label htmlFor="passkey-name">{t('settings.passkeys.name_label')}</Label>
                    <div className="flex gap-2">
                        <Input
                            id="passkey-name"
                            value={name}
                            maxLength={100}
                            placeholder={t('settings.passkeys.name_placeholder')}
                            onChange={(event) => setName(event.target.value)}
                        />
                        <Button disabled={busy} onClick={add}>
                            {busy ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <KeyRound />}
                            {t('settings.passkeys.add_button')}
                        </Button>
                    </div>
                </div>
            ) : (
                <p className="text-sm text-muted-foreground">{t('settings.passkeys.not_supported')}</p>
            )}

            <InputError message={error ?? undefined} />
        </div>
    );
}
