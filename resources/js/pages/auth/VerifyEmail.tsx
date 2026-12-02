import { Form, Head, usePage } from '@inertiajs/react';
import { LoaderCircle } from 'lucide-react';

import StatusMessage from '@/components/status-message';
import TextLink from '@/components/text-link';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/hooks/use-translation';
import AuthLayout from '@/layouts/auth-layout';
import { type SharedData } from '@/types';

export default function VerifyEmail() {
    const t = useTranslation();
    const { status } = usePage<SharedData>().props;

    return (
        <AuthLayout title={t('auth.verify_email.title')} description={t('auth.verify_email.description')}>
            <Head title={t('auth.verify_email.page_title')} />

            {status === 'verification-link-sent' ? (
                <StatusMessage message={t('auth.verify_email.link_sent')} />
            ) : (
                <StatusMessage />
            )}

            <Form action="/verify-email" method="post" className="space-y-6 text-center">
                {({ processing }) => (
                    <>
                        <Button disabled={processing} variant="secondary">
                            {processing && <LoaderCircle className="h-4 w-4 animate-spin" />}
                            {t('auth.verify_email.resend')}
                        </Button>

                        <TextLink href="/logout" method="post" as="button" className="mx-auto block text-sm">
                            {t('auth.verify_email.log_out')}
                        </TextLink>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}
