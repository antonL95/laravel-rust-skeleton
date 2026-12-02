import { Form, Head, router } from '@inertiajs/react';
import { REGEXP_ONLY_DIGITS } from 'input-otp';
import { useState } from 'react';

import InputError from '@/components/input-error';
import StatusMessage from '@/components/status-message';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { InputOTP, InputOTPGroup, InputOTPSlot } from '@/components/ui/input-otp';
import { useTranslation } from '@/hooks/use-translation';
import { OTP_MAX_LENGTH } from '@/hooks/use-two-factor-auth';
import AuthLayout from '@/layouts/auth-layout';

const linkButtonClass =
    'cursor-pointer text-foreground underline decoration-neutral-300 underline-offset-4 transition-colors duration-300 ease-out hover:decoration-current! dark:decoration-neutral-500';

export default function TwoFactorChallenge() {
    const t = useTranslation();
    const [useRecoveryCode, setUseRecoveryCode] = useState(false);
    const [code, setCode] = useState('');

    const mode = useRecoveryCode ? 'recovery_code' : 'authentication_code';

    const toggle = (clearErrors: () => void) => {
        setUseRecoveryCode(!useRecoveryCode);
        setCode('');
        clearErrors();
    };

    return (
        <AuthLayout title={t(`auth.two_factor.${mode}.title`)} description={t(`auth.two_factor.${mode}.description`)}>
            <Head title={t('auth.two_factor.page_title')} />

            <StatusMessage />

            <div className="space-y-6">
                <Form
                    action="/two-factor-challenge"
                    method="post"
                    className="space-y-4"
                    resetOnError
                    onError={() => setCode('')}
                >
                    {({ errors, processing, clearErrors }) => (
                        <>
                            {useRecoveryCode ? (
                                <>
                                    <Input
                                        name="recovery_code"
                                        type="text"
                                        autoComplete="off"
                                        placeholder={t('auth.two_factor.recovery_code.placeholder')}
                                        autoFocus
                                        required
                                    />
                                    <InputError message={errors.recovery_code} />
                                </>
                            ) : (
                                <div className="flex flex-col items-center justify-center space-y-3 text-center">
                                    <InputOTP
                                        name="code"
                                        maxLength={OTP_MAX_LENGTH}
                                        value={code}
                                        onChange={setCode}
                                        disabled={processing}
                                        pattern={REGEXP_ONLY_DIGITS}
                                        autoComplete="one-time-code"
                                        autoFocus
                                    >
                                        <InputOTPGroup>
                                            {Array.from({ length: OTP_MAX_LENGTH }, (_, index) => (
                                                <InputOTPSlot key={index} index={index} />
                                            ))}
                                        </InputOTPGroup>
                                    </InputOTP>
                                    <InputError message={errors.code} />
                                </div>
                            )}

                            <Button type="submit" className="w-full" disabled={processing}>
                                {t('auth.two_factor.submit')}
                            </Button>

                            <div className="text-center text-sm text-muted-foreground">
                                <span>{t('auth.two_factor.or_you_can')}</span>
                                <button type="button" className={linkButtonClass} onClick={() => toggle(clearErrors)}>
                                    {t(
                                        `auth.two_factor.${useRecoveryCode ? 'authentication_code' : 'recovery_code'}.toggle_text`,
                                    )}
                                </button>
                            </div>
                        </>
                    )}
                </Form>

                <div className="text-center text-sm text-muted-foreground">
                    <button
                        type="button"
                        className={linkButtonClass}
                        onClick={() => router.delete('/two-factor-challenge')}
                    >
                        {t('auth.two_factor.back_to_login')}
                    </button>
                </div>
            </div>
        </AuthLayout>
    );
}
