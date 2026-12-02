import { router } from '@inertiajs/react';
import { startAuthentication, type PublicKeyCredentialRequestOptionsJSON } from '@simplewebauthn/browser';
import { KeyRound, LoaderCircle } from 'lucide-react';
import { useState } from 'react';

import InputError from '@/components/input-error';
import { Button } from '@/components/ui/button';
import { isCancelled } from '@/hooks/use-passkey-support';
import { useTranslation } from '@/hooks/use-translation';
import { sendJson } from '@/lib/http';

interface Options {
    publicKey: PublicKeyCredentialRequestOptionsJSON;
}

interface Signed {
    redirect: string;
}

const PAGE_EXPIRED = 419;
const TOO_MANY_REQUESTS = 429;

export default function PasskeyLoginButton() {
    const t = useTranslation();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const failureMessage = (status: number): string => {
        if (status === TOO_MANY_REQUESTS) {
            return t('auth.login.passkey_too_many');
        }

        return status === PAGE_EXPIRED ? t('auth.login.passkey_expired') : t('auth.login.passkey_error');
    };

    const signIn = async () => {
        setBusy(true);
        setError(null);

        try {
            const options = await sendJson<Options>('/passkeys/login/options', 'POST');

            if (options.redirectedTo) {
                router.visit(options.redirectedTo);

                return;
            }

            if (!options.ok || !options.data) {
                setError(failureMessage(options.status));

                return;
            }

            const credential = await startAuthentication({ optionsJSON: options.data.publicKey });
            const signed = await sendJson<Signed>('/passkeys/login', 'POST', credential);

            if (signed.redirectedTo) {
                router.visit(signed.redirectedTo);

                return;
            }

            if (!signed.ok || !signed.data) {
                setError(failureMessage(signed.status));

                return;
            }

            router.visit(signed.data.redirect);
        } catch (caught) {
            if (!isCancelled(caught)) {
                setError(t('auth.login.passkey_error'));
            }
        } finally {
            setBusy(false);
        }
    };

    return (
        <div className="grid gap-2">
            <Button type="button" variant="outline" className="w-full" disabled={busy} onClick={signIn}>
                {busy ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <KeyRound className="h-4 w-4" />}
                {t('auth.login.passkey_button')}
            </Button>
            <InputError message={error ?? undefined} className="text-center" />
        </div>
    );
}
