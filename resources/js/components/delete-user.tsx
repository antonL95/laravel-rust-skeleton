import { Form } from '@inertiajs/react';

import HeadingSmall from '@/components/heading-small';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import { useTranslation } from '@/hooks/use-translation';

export default function DeleteUser() {
    const t = useTranslation();

    return (
        <div className="space-y-6">
            <HeadingSmall
                title={t('settings.profile.delete_heading')}
                description={t('settings.profile.delete_description')}
            />
            <div className="space-y-4 rounded-lg border border-red-100 bg-red-50 p-4 dark:border-red-200/10 dark:bg-red-700/10">
                <div className="relative space-y-0.5 text-red-600 dark:text-red-100">
                    <p className="font-medium">{t('settings.profile.delete_warning_title')}</p>
                    <p className="text-sm">{t('settings.profile.delete_warning')}</p>
                </div>

                <Dialog>
                    <DialogTrigger asChild>
                        <Button variant="destructive">{t('settings.profile.delete_button')}</Button>
                    </DialogTrigger>
                    <DialogContent>
                        <DialogTitle>{t('settings.profile.delete_dialog_title')}</DialogTitle>
                        <DialogDescription>{t('settings.profile.delete_dialog_description')}</DialogDescription>

                        <Form
                            action="/settings/profile"
                            method="delete"
                            options={{ preserveScroll: true }}
                            className="space-y-6"
                        >
                            {({ processing }) => (
                                <DialogFooter className="gap-2">
                                    <DialogClose asChild>
                                        <Button variant="secondary" type="button">
                                            {t('settings.profile.delete_cancel')}
                                        </Button>
                                    </DialogClose>

                                    <Button variant="destructive" disabled={processing} type="submit">
                                        {t('settings.profile.delete_button')}
                                    </Button>
                                </DialogFooter>
                            )}
                        </Form>
                    </DialogContent>
                </Dialog>
            </div>
        </div>
    );
}
