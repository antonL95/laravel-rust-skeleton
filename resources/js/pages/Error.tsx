import { Head, Link } from '@inertiajs/react';

import { Button } from '@/components/ui/button';
import { useTranslation } from '@/hooks/use-translation';
import GuestLayout from '@/layouts/guest-layout';

interface ErrorPageProps {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: ErrorPageProps) {
    const t = useTranslation();
    const statusKey = String(error.status);
    const titleKey = `errors.${statusKey}.title`;
    const descriptionKey = `errors.${statusKey}.description`;

    const translatedTitle = t(titleKey);
    const translatedDescription = t(descriptionKey);

    const title = translatedTitle === titleKey ? `${error.status}: ${error.message}` : translatedTitle;
    const description = translatedDescription === descriptionKey ? error.message : translatedDescription;

    return (
        <GuestLayout>
            <Head title={title} />
            <div className="text-center">
                <p className="text-base font-semibold text-primary">{error.status}</p>
                <h1 className="mt-4 text-5xl font-semibold tracking-tight text-balance text-foreground sm:text-7xl">
                    {title}
                </h1>
                <p className="mt-6 text-lg font-medium text-pretty text-muted-foreground sm:text-xl/8">{description}</p>
                <div className="mt-10 flex items-center justify-center gap-x-6">
                    <Button asChild size="lg">
                        <Link href="/">{t('navigation.home')}</Link>
                    </Button>
                </div>
            </div>
        </GuestLayout>
    );
}
