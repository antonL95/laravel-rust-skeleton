import { Link, usePage } from '@inertiajs/react';
import { type PropsWithChildren } from 'react';

import Heading from '@/components/heading';
import { Button } from '@/components/ui/button';
import { Separator } from '@/components/ui/separator';
import { useTranslation } from '@/hooks/use-translation';
import { cn } from '@/lib/utils';
import { type NavItem } from '@/types';

const sidebarNavItems: (NavItem & { prefetch?: boolean })[] = [
    { title: 'settings.layout.nav.profile', href: '/settings/profile', icon: null },
    { title: 'settings.layout.nav.password', href: '/settings/password', icon: null },
    { title: 'settings.layout.nav.security', href: '/settings/security', icon: null, prefetch: false },
    { title: 'settings.layout.nav.appearance', href: '/settings/appearance', icon: null },
];

export default function SettingsLayout({ children }: PropsWithChildren) {
    const t = useTranslation();
    const currentPath = usePage().url.split('?')[0];

    return (
        <div className="px-4 py-6">
            <Heading title={t('settings.layout.heading')} description={t('settings.layout.description')} />

            <div className="flex flex-col lg:flex-row lg:space-x-12">
                <aside className="w-full max-w-xl lg:w-48">
                    <nav className="flex flex-col space-y-1 space-x-0">
                        {sidebarNavItems.map((item) => (
                            <Button
                                key={item.href}
                                size="sm"
                                variant="ghost"
                                asChild
                                className={cn('w-full justify-start', {
                                    'bg-muted': currentPath === item.href,
                                })}
                            >
                                <Link href={item.href} prefetch={item.prefetch ?? true}>
                                    {item.icon && <item.icon className="h-4 w-4" />}
                                    {t(item.title)}
                                </Link>
                            </Button>
                        ))}
                    </nav>
                </aside>

                <Separator className="my-6 lg:hidden" />

                <div className="flex-1 md:max-w-2xl">
                    <section className="max-w-xl space-y-12">{children}</section>
                </div>
            </div>
        </div>
    );
}
