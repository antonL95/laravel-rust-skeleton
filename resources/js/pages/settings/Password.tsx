import { Form, Head } from '@inertiajs/react';

import HeadingSmall from '@/components/heading-small';
import InputError from '@/components/input-error';
import StatusMessage from '@/components/status-message';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/hooks/use-translation';
import AppLayout from '@/layouts/app-layout';
import SettingsLayout from '@/layouts/settings/layout';
import { type BreadcrumbItem } from '@/types';

export default function Password({ hasPassword }: { hasPassword: boolean }) {
    const t = useTranslation();

    const breadcrumbs: BreadcrumbItem[] = [{ title: t('settings.password.page_title'), href: '/settings/password' }];

    return (
        <AppLayout breadcrumbs={breadcrumbs}>
            <Head title={t('settings.password.page_title')} />

            <SettingsLayout>
                <div className="space-y-6">
                    <HeadingSmall
                        title={hasPassword ? t('settings.password.heading') : t('settings.password.set_heading')}
                        description={
                            hasPassword ? t('settings.password.description') : t('settings.password.set_description')
                        }
                    />

                    <StatusMessage />

                    <Form
                        action="/settings/password"
                        method="put"
                        options={{ preserveScroll: true }}
                        resetOnError={['password', 'password_confirmation', 'current_password']}
                        resetOnSuccess
                        className="space-y-6"
                    >
                        {({ errors, processing, recentlySuccessful }) => (
                            <>
                                {hasPassword && (
                                    <div className="grid gap-2">
                                        <Label htmlFor="current_password">
                                            {t('settings.password.current_password_label')}
                                        </Label>

                                        <Input
                                            id="current_password"
                                            name="current_password"
                                            type="password"
                                            className="mt-1 block w-full"
                                            autoComplete="current-password"
                                            placeholder={t('settings.password.current_password_placeholder')}
                                        />

                                        <InputError message={errors.current_password} />
                                    </div>
                                )}

                                <div className="grid gap-2">
                                    <Label htmlFor="password">{t('settings.password.new_password_label')}</Label>

                                    <Input
                                        id="password"
                                        name="password"
                                        type="password"
                                        className="mt-1 block w-full"
                                        autoComplete="new-password"
                                        placeholder={t('settings.password.new_password_placeholder')}
                                    />

                                    <InputError message={errors.password} />
                                </div>

                                <div className="grid gap-2">
                                    <Label htmlFor="password_confirmation">
                                        {t('settings.password.password_confirmation_label')}
                                    </Label>

                                    <Input
                                        id="password_confirmation"
                                        name="password_confirmation"
                                        type="password"
                                        className="mt-1 block w-full"
                                        autoComplete="new-password"
                                        placeholder={t('settings.password.password_confirmation_placeholder')}
                                    />

                                    <InputError message={errors.password_confirmation} />
                                </div>

                                <div className="flex items-center gap-4">
                                    <Button disabled={processing}>{t('settings.password.save_button')}</Button>

                                    {recentlySuccessful && (
                                        <p className="text-sm text-neutral-600">{t('settings.common.saved')}</p>
                                    )}
                                </div>
                            </>
                        )}
                    </Form>
                </div>
            </SettingsLayout>
        </AppLayout>
    );
}
