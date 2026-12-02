import { type PropsWithChildren } from 'react';

export default function GuestLayout({ children }: PropsWithChildren) {
    return (
        <main className="grid min-h-screen place-items-center bg-background px-6 py-24 text-foreground sm:py-32 lg:px-8">
            {children}
        </main>
    );
}
