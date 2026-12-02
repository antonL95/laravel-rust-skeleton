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

export interface JsonResult<T> {
    ok: boolean;
    status: number;
    data: T | null;
    redirectedTo: string | null;
}

export async function sendJson<T>(url: string, method = 'GET', body?: unknown): Promise<JsonResult<T>> {
    try {
        const response = await jsonFetch(url, {
            method,
            body: body === undefined ? undefined : JSON.stringify(body),
        });

        const data = response.status === 204 ? null : ((await response.json().catch(() => null)) as T | null);

        return {
            ok: response.ok,
            status: response.status,
            data,
            redirectedTo: response.redirected ? response.url : null,
        };
    } catch {
        return { ok: false, status: 0, data: null, redirectedTo: null };
    }
}
