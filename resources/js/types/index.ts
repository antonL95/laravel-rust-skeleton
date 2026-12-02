import { type LucideIcon } from 'lucide-react';

export interface UserData {
    id: number;
    name: string;
    email: string;
    pending_email: string | null;
    initials: string;
    email_verified_at: string | null;
    has_password: boolean;
    has_google: boolean;
    is_subscribed?: boolean;
}

export interface FlashData {
    type: 'success' | 'error' | 'info';
    title: string;
    description?: string | null;
}

export interface SharedData {
    name: string;
    status?: string | null;
    auth?: {
        user: UserData | null;
    };
    translations?: {
        messages: Record<string, unknown>;
    };
    sidebarOpen?: boolean;
    [key: string]: unknown;
}

export interface BreadcrumbItem {
    title: string;
    href: string;
}

export interface NavItem {
    title: string;
    href: string;
    icon?: LucideIcon | null;
    isActive?: boolean;
}
