import { Form, Head } from '@inertiajs/react';
import { LoaderCircle } from 'lucide-react';

import InputError from '@/components/input-error';
import PasskeyLoginButton from '@/components/passkey-login-button';
import StatusMessage from '@/components/status-message';
import TextLink from '@/components/text-link';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { usePasskeySupport } from '@/hooks/use-passkey-support';
import { useTranslation } from '@/hooks/use-translation';
import AuthLayout from '@/layouts/auth-layout';

interface LoginProps {
    canResetPassword: boolean;
    googleEnabled: boolean;
}

export default function Login({ canResetPassword, googleEnabled }: LoginProps) {
    const t = useTranslation();
    const passkeysSupported = usePasskeySupport();

    return (
        <AuthLayout title={t('auth.login.title')} description={t('auth.login.description')}>
            <Head title={t('auth.login.page_title')} />

            <StatusMessage />

            <Form action="/login" method="post" resetOnSuccess={['password']} className="flex flex-col gap-6">
                {({ processing, errors }) => (
                    <>
                        <div className="grid gap-6">
                            <div className="grid gap-2">
                                <Label htmlFor="email">{t('auth.login.email_label')}</Label>
                                <Input
                                    id="email"
                                    type="email"
                                    name="email"
                                    required
                                    autoFocus
                                    autoComplete="email"
                                    placeholder={t('auth.login.email_placeholder')}
                                />
                                <InputError message={errors.email} />
                            </div>

                            <div className="grid gap-2">
                                <div className="flex items-center">
                                    <Label htmlFor="password">{t('auth.login.password_label')}</Label>
                                    {canResetPassword && (
                                        <TextLink href="/forgot-password" className="ml-auto text-sm">
                                            {t('auth.login.forgot_password')}
                                        </TextLink>
                                    )}
                                </div>
                                <Input
                                    id="password"
                                    type="password"
                                    name="password"
                                    required
                                    autoComplete="current-password"
                                    placeholder={t('auth.login.password_placeholder')}
                                />
                                <InputError message={errors.password} />
                            </div>

                            <div className="flex items-center space-x-3">
                                <Checkbox id="remember" name="remember" />
                                <Label htmlFor="remember">{t('auth.login.remember_me')}</Label>
                            </div>

                            <Button type="submit" className="mt-4 w-full" disabled={processing}>
                                {processing && <LoaderCircle className="h-4 w-4 animate-spin" />}
                                {t('auth.login.submit')}
                            </Button>
                        </div>

                        <div className="text-center text-sm text-muted-foreground">
                            {t('auth.login.no_account')} <TextLink href="/register">{t('auth.login.sign_up')}</TextLink>
                        </div>
                    </>
                )}
            </Form>

            {(passkeysSupported || googleEnabled) && (
                <div className="flex flex-col gap-4">
                    <div className="relative text-center text-sm text-muted-foreground after:absolute after:inset-x-0 after:top-1/2 after:-z-10 after:h-px after:bg-border">
                        <span className="bg-background px-2">{t('auth.login.or')}</span>
                    </div>
                    {passkeysSupported && <PasskeyLoginButton />}
                    {googleEnabled && (
                        <Button variant="outline" className="w-full" asChild>
                            <a href="/auth/google/redirect">{t('auth.login.google_button')}</a>
                        </Button>
                    )}
                </div>
            )}
        </AuthLayout>
    );
}
