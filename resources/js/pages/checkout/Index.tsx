import { Head } from '@inertiajs/react';
import type { Stripe, StripeEmbeddedCheckout } from '@stripe/stripe-js';
import { CheckIcon } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';

import AlertError from '@/components/alert-error';
import StatusMessage from '@/components/status-message';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Spinner } from '@/components/ui/spinner';
import { useTranslation } from '@/hooks/use-translation';
import AppLayout from '@/layouts/app-layout';
import { sendJson } from '@/lib/http';

interface Plan {
    id: number;
    name: string;
    description: string | null;
    price_id: string;
    price: number;
    currency: string;
    interval: string;
    interval_count: number;
    features: string[];
}

interface CheckoutProps {
    pricing: Plan[];
    stripeKey: string | null;
    currencyLocale: string;
}

interface SessionResponse {
    clientSecret?: string;
    redirect?: string;
}

interface Selection {
    plan: Plan;
    stripe: Stripe;
    attempt: number;
}

function createFormatter(locale: string, currency: string): Intl.NumberFormat {
    try {
        return new Intl.NumberFormat(locale, { style: 'currency', currency });
    } catch {
        return new Intl.NumberFormat('en', { style: 'currency', currency });
    }
}

function formatPrice(amount: number, currency: string, locale: string): string {
    const formatter = createFormatter(locale, currency);
    const digits = formatter.resolvedOptions().maximumFractionDigits ?? 2;

    return formatter.format(amount / 10 ** digits);
}

function EmbeddedCheckoutFrame({
    stripe,
    priceId,
    onReady,
    onFailed,
}: {
    stripe: Stripe;
    priceId: string;
    onReady: () => void;
    onFailed: () => void;
}) {
    const container = useRef<HTMLDivElement>(null);

    useEffect(() => {
        let active = true;
        let instance: StripeEmbeddedCheckout | null = null;

        const fetchClientSecret = async (): Promise<string> => {
            const result = await sendJson<SessionResponse>('/checkout/sessions', 'POST', { price_id: priceId });

            if (result.status === 409 && result.data?.redirect) {
                window.location.href = result.data.redirect;

                return new Promise<string>(() => undefined);
            }

            if (!result.ok || !result.data?.clientSecret) {
                throw new Error('Unable to start the checkout session');
            }

            return result.data.clientSecret;
        };

        stripe
            .createEmbeddedCheckoutPage({ fetchClientSecret })
            .then((checkout) => {
                if (!active) {
                    checkout.destroy();

                    return;
                }

                instance = checkout;

                if (container.current) {
                    checkout.mount(container.current);
                }

                onReady();
            })
            .catch(() => {
                if (active) {
                    onFailed();
                }
            });

        return () => {
            active = false;
            instance?.destroy();
        };
    }, [stripe, priceId, onReady, onFailed]);

    return <div ref={container} />;
}

function CheckoutDialog({
    selection,
    onClose,
    onFailed,
}: {
    selection: Selection | null;
    onClose: () => void;
    onFailed: (attempt: number) => void;
}) {
    const t = useTranslation();
    const [readyAttempt, setReadyAttempt] = useState<number | null>(null);
    const attempt = selection?.attempt ?? 0;
    const ready = readyAttempt === attempt;

    const handleReady = useCallback(() => setReadyAttempt(attempt), [attempt]);
    const handleFailed = useCallback(() => onFailed(attempt), [attempt, onFailed]);

    return (
        <Dialog
            open={selection !== null}
            onOpenChange={(open) => {
                if (!open && ready) {
                    onClose();
                }
            }}
        >
            <DialogContent
                className="max-h-[92vh] overflow-y-auto sm:max-w-2xl"
                onPointerDownOutside={(event) => event.preventDefault()}
                onInteractOutside={(event) => event.preventDefault()}
                onEscapeKeyDown={(event) => event.preventDefault()}
            >
                <DialogHeader>
                    <DialogTitle>{t('checkout.dialog_title', { plan: selection?.plan.name ?? '' })}</DialogTitle>
                    <DialogDescription>{t('checkout.dialog_description')}</DialogDescription>
                </DialogHeader>

                {selection ? (
                    <>
                        {ready ? null : (
                            <div className="flex justify-center py-8">
                                <Spinner />
                            </div>
                        )}
                        <EmbeddedCheckoutFrame
                            key={selection.attempt}
                            stripe={selection.stripe}
                            priceId={selection.plan.price_id}
                            onReady={handleReady}
                            onFailed={handleFailed}
                        />
                    </>
                ) : null}
            </DialogContent>
        </Dialog>
    );
}

export default function Index({ pricing, stripeKey, currencyLocale }: CheckoutProps) {
    const t = useTranslation();
    const title = t('checkout.page_title');

    const [selection, setSelection] = useState<Selection | null>(null);
    const [loading, setLoading] = useState(false);
    const [failed, setFailed] = useState(false);
    const stripe = useRef<Promise<Stripe | null> | null>(null);
    const attempt = useRef(0);

    const choose = async (plan: Plan) => {
        if (!stripeKey) {
            setFailed(true);

            return;
        }

        setLoading(true);
        setFailed(false);

        stripe.current ??= import('@stripe/stripe-js')
            .then(({ loadStripe }) => loadStripe(stripeKey))
            .catch(() => null);

        const loaded = await stripe.current;

        setLoading(false);

        if (!loaded) {
            stripe.current = null;
            setFailed(true);

            return;
        }

        attempt.current += 1;
        setSelection({ plan, stripe: loaded, attempt: attempt.current });
    };

    const handleFailed = useCallback((failedAttempt: number) => {
        if (failedAttempt !== attempt.current) {
            return;
        }

        setSelection(null);
        setFailed(true);
    }, []);

    const interval = (plan: Plan): string => {
        const unit = t(`pricing.interval.${plan.interval}.${plan.interval_count === 1 ? 'one' : 'other'}`);

        if (plan.interval_count === 1) {
            return `/${unit}`;
        }

        return ` ${t('pricing.every', { count: plan.interval_count, interval: unit })}`;
    };

    return (
        <AppLayout breadcrumbs={[{ title, href: '/checkout' }]}>
            <Head title={title} />

            <div className="mx-auto flex w-full max-w-6xl flex-1 flex-col gap-8 px-4 py-8">
                <div className="text-center">
                    <h1 className="text-3xl font-semibold tracking-tight text-balance">{t('pricing.heading')}</h1>
                    <p className="mt-3 text-muted-foreground">{t('pricing.description')}</p>
                </div>

                <StatusMessage />

                {failed ? <AlertError errors={[t('checkout.unavailable')]} title={t('checkout.error_title')} /> : null}

                {pricing.length === 0 ? (
                    <p className="text-center text-muted-foreground">{t('checkout.empty')}</p>
                ) : (
                    <div className="grid gap-6 md:grid-cols-2 lg:grid-cols-3">
                        {pricing.map((plan) => (
                            <div key={plan.id} className="flex flex-col rounded-2xl border border-border bg-card p-6">
                                <h2 className="text-lg font-semibold">{plan.name}</h2>
                                {plan.description ? (
                                    <p className="mt-2 text-sm text-muted-foreground">{plan.description}</p>
                                ) : null}

                                <p className="mt-6 flex items-baseline gap-x-1">
                                    <span className="text-3xl font-semibold tracking-tight">
                                        {formatPrice(plan.price, plan.currency, currencyLocale)}
                                    </span>
                                    <span className="text-sm font-semibold text-muted-foreground">
                                        {interval(plan)}
                                    </span>
                                </p>

                                <Button
                                    className="mt-6 w-full"
                                    disabled={loading || selection !== null}
                                    onClick={() => void choose(plan)}
                                >
                                    {t('pricing.subscribe_cta')}
                                </Button>

                                <ul className="mt-8 space-y-3 text-sm">
                                    {plan.features.map((feature) => (
                                        <li key={feature} className="flex gap-x-3">
                                            <CheckIcon aria-hidden="true" className="h-5 w-5 flex-none text-primary" />
                                            {feature}
                                        </li>
                                    ))}
                                </ul>
                            </div>
                        ))}
                    </div>
                )}
            </div>

            <CheckoutDialog selection={selection} onClose={() => setSelection(null)} onFailed={handleFailed} />
        </AppLayout>
    );
}
