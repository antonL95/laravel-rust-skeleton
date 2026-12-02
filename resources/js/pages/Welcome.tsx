import { Link, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';

import { useTranslation } from '@/hooks/use-translation';
import { type SharedData } from '@/types';

import laravel from '../../images/laravel.svg';
import sky from '../../images/sky.webp';

interface Props {
    laravelVersion: string;
}

const docs = 'https://laravel.com/rust/docs';

export default function Welcome({ laravelVersion }: Props) {
    const t = useTranslation();
    const { auth } = usePage<SharedData>().props;

    return (
        <>
            <div className="relative flex min-h-screen flex-col items-center justify-center overflow-hidden bg-white text-[#706f6c]">
                <Terrain />

                <nav className="absolute inset-x-0 top-0 flex items-center justify-end gap-4 p-6 text-sm font-medium">
                    {auth?.user ? (
                        <Link href="/dashboard" className="text-zinc-700 hover:text-zinc-950">
                            {t('navigation.dashboard')}
                        </Link>
                    ) : (
                        <>
                            <Link href="/login" className="text-zinc-700 hover:text-zinc-950">
                                {t('log_in')}
                            </Link>
                            <Link href="/register" className="text-zinc-700 hover:text-zinc-950">
                                {t('register')}
                            </Link>
                        </>
                    )}
                </nav>

                <footer className="absolute inset-x-0 bottom-6 flex items-center justify-center gap-4">
                    <img
                        src={laravel}
                        alt="Laravel"
                        title={`Laravel for Rust v${laravelVersion}`}
                        className="h-6 w-auto opacity-65"
                    />
                    <a
                        href={docs}
                        target="_blank"
                        className="font-medium text-zinc-450 underline decoration-zinc-500/30 underline-offset-4 transition hover:decoration-zinc-500 text-[11px]"
                    >
                        Documentation
                    </a>
                </footer>
            </div>
        </>
    );
}

function Terrain() {
    const canvas = useRef<HTMLCanvasElement>(null);
    const [rendering, setRendering] = useState(false);

    useEffect(() => {
        let stop: (() => void) | undefined;
        let cancelled = false;

        import('../welcome/terrain')
            .then(({ renderTerrain }) => renderTerrain(canvas.current!))
            .then((dispose) => {
                if (cancelled) return dispose();
                stop = dispose;
                setRendering(true);
            })
            .catch(() => undefined);

        return () => {
            cancelled = true;
            stop?.();
        };
    }, []);

    return (
        <>
            {!rendering && (
                <div
                    className="absolute inset-0 bg-cover bg-top bg-no-repeat opacity-20"
                    style={{ backgroundImage: `url(${sky})` }}
                />
            )}
            <canvas ref={canvas} aria-hidden className="pointer-events-none absolute inset-0 size-full" />
        </>
    );
}
