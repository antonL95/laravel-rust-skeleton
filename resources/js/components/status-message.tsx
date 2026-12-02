import { usePage } from '@inertiajs/react';

import { type SharedData } from '@/types';

export default function StatusMessage({ message }: { message?: string | null }) {
    const { status } = usePage<SharedData>().props;
    const text = message ?? status;

    return text ? <div className="mb-4 text-center text-sm font-medium text-green-600">{text}</div> : null;
}
