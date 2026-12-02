function readCookie(name: string): string | null {
    if (typeof document === 'undefined') {
        return null;
    }

    const prefix = `${name}=`;
    const match = document.cookie.split('; ').find((entry) => entry.startsWith(prefix));

    return match ? decodeURIComponent(match.slice(prefix.length)) : null;
}

export function xsrfToken(): string | null {
    return readCookie('XSRF-TOKEN');
}

export async function jsonFetch(input: string, init: RequestInit = {}): Promise<Response> {
    const headers = new Headers(init.headers);
    headers.set('Accept', 'application/json');

    if (init.body !== undefined && !headers.has('Content-Type')) {
        headers.set('Content-Type', 'application/json');
    }

    const token = xsrfToken();
    if (token) {
        headers.set('X-XSRF-TOKEN', token);
    }

    return fetch(input, {
        credentials: 'same-origin',
        ...init,
        headers,
    });
}
