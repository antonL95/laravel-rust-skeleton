import { type PropsWithChildren } from 'react';

import Toast from '@/components/toast';

export default function ToastLayout({ children }: PropsWithChildren) {
    return (
        <>
            {children}
            <Toast />
        </>
    );
}
