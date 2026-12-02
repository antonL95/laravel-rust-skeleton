import { Eye, EyeOff, LockKeyhole, RefreshCw } from 'lucide-react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/hooks/use-translation';

interface TwoFactorRecoveryCodesProps {
    recoveryCodes: string[];
    fetchRecoveryCodes: () => Promise<boolean>;
    regenerateRecoveryCodes: () => Promise<void>;
}

export default function TwoFactorRecoveryCodes({
    recoveryCodes,
    fetchRecoveryCodes,
    regenerateRecoveryCodes,
}: TwoFactorRecoveryCodesProps) {
    const t = useTranslation();
    const [visible, setVisible] = useState(false);
    const [busy, setBusy] = useState(false);

    const toggle = async () => {
        if (!visible && recoveryCodes.length === 0 && !(await fetchRecoveryCodes())) {
            return;
        }

        setVisible(!visible);
    };

    const regenerate = async () => {
        setBusy(true);

        try {
            await regenerateRecoveryCodes();
        } finally {
            setBusy(false);
        }
    };

    const ToggleIcon = visible ? EyeOff : Eye;

    return (
        <Card>
            <CardHeader>
                <CardTitle className="flex gap-3">
                    <LockKeyhole className="size-4" aria-hidden="true" />
                    {t('settings.two_factor.recovery_title')}
                </CardTitle>
                <CardDescription>{t('settings.two_factor.recovery_description')}</CardDescription>
            </CardHeader>
            <CardContent>
                <div className="flex flex-col gap-3 select-none sm:flex-row sm:items-center sm:justify-between">
                    <Button
                        onClick={toggle}
                        className="w-fit"
                        aria-expanded={visible}
                        aria-controls="recovery-codes-section"
                    >
                        <ToggleIcon className="size-4" aria-hidden="true" />
                        {visible ? t('settings.two_factor.hide_codes') : t('settings.two_factor.view_codes')}
                    </Button>

                    {visible && recoveryCodes.length > 0 && (
                        <Button variant="secondary" disabled={busy} onClick={regenerate}>
                            <RefreshCw /> {t('settings.two_factor.regenerate_codes')}
                        </Button>
                    )}
                </div>

                {visible && (
                    <div id="recovery-codes-section" className="mt-3 space-y-3">
                        <div
                            className="grid gap-1 rounded-lg bg-muted p-4 font-mono text-sm"
                            role="list"
                            aria-label={t('settings.two_factor.recovery_list_label')}
                        >
                            {recoveryCodes.map((code) => (
                                <div key={code} role="listitem" className="select-text">
                                    {code}
                                </div>
                            ))}
                        </div>

                        <p className="text-xs text-muted-foreground select-none">
                            {t('settings.two_factor.recovery_hint')}
                        </p>
                    </div>
                )}
            </CardContent>
        </Card>
    );
}
