import { REGEXP_ONLY_DIGITS } from 'input-otp';
import { Check, Copy, ScanLine } from 'lucide-react';
import { type FormEvent, useEffect, useState } from 'react';

import AlertError from '@/components/alert-error';
import InputError from '@/components/input-error';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { InputOTP, InputOTPGroup, InputOTPSlot } from '@/components/ui/input-otp';
import { Spinner } from '@/components/ui/spinner';
import { useClipboard } from '@/hooks/use-clipboard';
import { useTranslation } from '@/hooks/use-translation';
import { type ConfirmOutcome, OTP_MAX_LENGTH } from '@/hooks/use-two-factor-auth';

interface TwoFactorSetupModalProps {
    isOpen: boolean;
    qrCodeDataUrl: string | null;
    manualSetupKey: string | null;
    errorKeys: string[];
    onClose: () => void;
    onConfirmed: () => void;
    fetchSetupData: () => Promise<void>;
    confirm: (code: string) => Promise<ConfirmOutcome>;
}

function GridScanIcon() {
    return (
        <div className="mb-3 rounded-full border border-border bg-card p-0.5 shadow-sm">
            <div className="relative overflow-hidden rounded-full border border-border bg-muted p-2.5">
                <ScanLine className="relative z-20 size-6 text-foreground" />
            </div>
        </div>
    );
}

function SetupStep({
    qrCodeDataUrl,
    manualSetupKey,
    errorKeys,
    onNext,
}: {
    qrCodeDataUrl: string | null;
    manualSetupKey: string | null;
    errorKeys: string[];
    onNext: () => void;
}) {
    const t = useTranslation();
    const [copiedText, copy] = useClipboard();
    const CopyIcon = copiedText === manualSetupKey ? Check : Copy;

    if (errorKeys.length > 0) {
        return <AlertError errors={errorKeys.map((key) => t(key))} title={t('settings.two_factor.error_title')} />;
    }

    return (
        <>
            <div className="mx-auto aspect-square w-64 rounded-lg border border-border">
                <div className="flex h-full w-full items-center justify-center bg-white p-5">
                    {qrCodeDataUrl ? (
                        <img src={qrCodeDataUrl} alt={t('settings.two_factor.qr_alt')} className="size-full" />
                    ) : (
                        <Spinner />
                    )}
                </div>
            </div>

            <Button className="w-full" onClick={onNext} disabled={!qrCodeDataUrl}>
                {t('settings.two_factor.continue_button')}
            </Button>

            <div className="relative flex w-full items-center justify-center">
                <div className="absolute inset-0 top-1/2 h-px w-full bg-border" />
                <span className="relative bg-background px-2 py-1">{t('settings.two_factor.manual_divider')}</span>
            </div>

            <div className="flex w-full items-stretch overflow-hidden rounded-xl border border-border">
                {manualSetupKey ? (
                    <>
                        <input
                            type="text"
                            readOnly
                            value={manualSetupKey}
                            className="h-full w-full bg-background p-3 text-foreground outline-none"
                        />
                        <button
                            type="button"
                            onClick={() => copy(manualSetupKey)}
                            className="border-l border-border px-3 hover:bg-muted"
                        >
                            <CopyIcon className="w-4" />
                        </button>
                    </>
                ) : (
                    <div className="flex h-full w-full items-center justify-center bg-muted p-3">
                        <Spinner />
                    </div>
                )}
            </div>
        </>
    );
}

function VerificationStep({
    confirm,
    onBack,
    onConfirmed,
}: {
    confirm: (code: string) => Promise<ConfirmOutcome>;
    onBack: () => void;
    onConfirmed: () => void;
}) {
    const t = useTranslation();
    const [code, setCode] = useState('');
    const [error, setError] = useState<string | null>(null);
    const [processing, setProcessing] = useState(false);

    const submit = async (event: FormEvent) => {
        event.preventDefault();
        setProcessing(true);

        try {
            const result = await confirm(code);

            if (result.outcome === 'confirmed') {
                onConfirmed();
            } else if (result.outcome === 'failed') {
                setError(result.error.startsWith('settings.') ? t(result.error) : result.error);
                setCode('');
            }
        } finally {
            setProcessing(false);
        }
    };

    return (
        <form onSubmit={submit} className="w-full space-y-3">
            <div className="flex w-full flex-col items-center space-y-3 py-2">
                <InputOTP
                    maxLength={OTP_MAX_LENGTH}
                    value={code}
                    onChange={setCode}
                    disabled={processing}
                    pattern={REGEXP_ONLY_DIGITS}
                    autoFocus
                >
                    <InputOTPGroup>
                        {Array.from({ length: OTP_MAX_LENGTH }, (_, index) => (
                            <InputOTPSlot key={index} index={index} />
                        ))}
                    </InputOTPGroup>
                </InputOTP>
                <InputError message={error ?? undefined} />
            </div>

            <div className="flex w-full space-x-5">
                <Button type="button" variant="outline" className="flex-1" onClick={onBack} disabled={processing}>
                    {t('settings.two_factor.back_button')}
                </Button>
                <Button type="submit" className="flex-1" disabled={processing || code.length < OTP_MAX_LENGTH}>
                    {t('settings.two_factor.confirm_button')}
                </Button>
            </div>
        </form>
    );
}

export default function TwoFactorSetupModal({
    isOpen,
    qrCodeDataUrl,
    manualSetupKey,
    errorKeys,
    onClose,
    onConfirmed,
    fetchSetupData,
    confirm,
}: TwoFactorSetupModalProps) {
    const t = useTranslation();
    const [verifying, setVerifying] = useState(false);

    useEffect(() => {
        if (isOpen && !qrCodeDataUrl) {
            void fetchSetupData();
        }
    }, [isOpen, qrCodeDataUrl, fetchSetupData]);

    const close = () => {
        setVerifying(false);
        onClose();
    };

    const confirmed = () => {
        setVerifying(false);
        onConfirmed();
    };

    return (
        <Dialog open={isOpen} onOpenChange={(open) => !open && close()}>
            <DialogContent className="sm:max-w-md">
                <DialogHeader className="flex items-center justify-center">
                    <GridScanIcon />
                    <DialogTitle>
                        {verifying ? t('settings.two_factor.verify_title') : t('settings.two_factor.setup_title')}
                    </DialogTitle>
                    <DialogDescription className="text-center">
                        {verifying
                            ? t('settings.two_factor.verify_description')
                            : t('settings.two_factor.setup_description')}
                    </DialogDescription>
                </DialogHeader>

                <div className="flex flex-col items-center space-y-5">
                    {verifying ? (
                        <VerificationStep
                            confirm={confirm}
                            onBack={() => setVerifying(false)}
                            onConfirmed={confirmed}
                        />
                    ) : (
                        <SetupStep
                            qrCodeDataUrl={qrCodeDataUrl}
                            manualSetupKey={manualSetupKey}
                            errorKeys={errorKeys}
                            onNext={() => setVerifying(true)}
                        />
                    )}
                </div>
            </DialogContent>
        </Dialog>
    );
}
