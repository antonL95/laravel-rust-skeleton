import { Head, router } from '@inertiajs/react';
import { ShieldBan, ShieldCheck } from 'lucide-react';
import { useState } from 'react';

import AlertError from '@/components/alert-error';
import HeadingSmall from '@/components/heading-small';
import StatusMessage from '@/components/status-message';
import TwoFactorRecoveryCodes from '@/components/two-factor-recovery-codes';
import TwoFactorSetupModal from '@/components/two-factor-setup-modal';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/hooks/use-translation';
import { useTwoFactorAuth } from '@/hooks/use-two-factor-auth';
import AppLayout from '@/layouts/app-layout';
import SettingsLayout from '@/layouts/settings/layout';
import { type BreadcrumbItem } from '@/types';

import PasskeysSection, { type PasskeyItem } from './partials/PasskeysSection';

interface SecurityProps {
    twoFactorEnabled: boolean;
    twoFactorPending: boolean;
    passkeys: PasskeyItem[];
}

export default function Security({ twoFactorEnabled, twoFactorPending, passkeys }: SecurityProps) {
    const t = useTranslation();
    const two = useTwoFactorAuth();
    const [showSetupModal, setShowSetupModal] = useState(false);
    const [busy, setBusy] = useState(false);

    const breadcrumbs: BreadcrumbItem[] = [{ title: t('settings.two_factor.page_title'), href: '/settings/security' }];

    const startSetup = async () => {
        setBusy(true);

        try {
            if (await two.enable()) {
                two.clearSetupData();
                setShowSetupModal(true);
            }
        } finally {
            setBusy(false);
        }
    };

    const closeSetup = () => {
        setShowSetupModal(false);
        two.clearSetupData();
        router.reload();
    };

    const disable = async () => {
        setBusy(true);

        try {
            if (await two.disable()) {
                router.reload();
            }
        } finally {
            setBusy(false);
        }
    };

    return (
        <AppLayout breadcrumbs={breadcrumbs}>
            <Head title={t('settings.two_factor.page_title')} />

            <SettingsLayout>
                <div className="space-y-6">
                    <HeadingSmall
                        title={t('settings.two_factor.heading')}
                        description={t('settings.two_factor.description')}
                    />

                    <StatusMessage />

                    {two.errorKey && (
                        <AlertError errors={[t(two.errorKey)]} title={t('settings.two_factor.error_title')} />
                    )}

                    {twoFactorEnabled ? (
                        <div className="flex flex-col items-start justify-start space-y-4">
                            <Badge variant="default">{t('settings.two_factor.enabled_badge')}</Badge>
                            <p className="text-muted-foreground">{t('settings.two_factor.enabled_paragraph')}</p>

                            <TwoFactorRecoveryCodes
                                recoveryCodes={two.recoveryCodes}
                                fetchRecoveryCodes={two.fetchRecoveryCodes}
                                regenerateRecoveryCodes={two.regenerateRecoveryCodes}
                            />

                            <Button variant="destructive" disabled={busy} onClick={disable}>
                                <ShieldBan /> {t('settings.two_factor.disable_button')}
                            </Button>
                        </div>
                    ) : (
                        <div className="flex flex-col items-start justify-start space-y-4">
                            <Badge variant="destructive">{t('settings.two_factor.disabled_badge')}</Badge>
                            <p className="text-muted-foreground">{t('settings.two_factor.disabled_paragraph')}</p>

                            {twoFactorPending ? (
                                <Button onClick={() => setShowSetupModal(true)}>
                                    <ShieldCheck />
                                    {t('settings.two_factor.continue_setup')}
                                </Button>
                            ) : (
                                <Button disabled={busy} onClick={startSetup}>
                                    <ShieldCheck />
                                    {t('settings.two_factor.enable_button')}
                                </Button>
                            )}
                        </div>
                    )}

                    <TwoFactorSetupModal
                        isOpen={showSetupModal}
                        qrCodeDataUrl={two.qrCodeDataUrl}
                        manualSetupKey={two.manualSetupKey}
                        errorKeys={two.setupErrorKeys}
                        onClose={closeSetup}
                        onConfirmed={closeSetup}
                        fetchSetupData={two.fetchSetupData}
                        confirm={two.confirm}
                    />

                    <PasskeysSection passkeys={passkeys} />
                </div>
            </SettingsLayout>
        </AppLayout>
    );
}
