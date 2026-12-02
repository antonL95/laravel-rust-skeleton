const appUrl = process.env.SSR_APP_HEALTH_URL ?? 'http://127.0.0.1:8000/up';
const intervalMs = 5000;
const maxFailures = 3;

const server = Bun.spawn(['bun', 'bootstrap/ssr/app.js'], {
    stdio: ['inherit', 'inherit', 'inherit'],
});

for (const signal of ['SIGTERM', 'SIGINT']) {
    process.on(signal, () => server.kill(signal));
}

server.exited.then((code) => process.exit(code));

async function appIsUp() {
    try {
        const response = await fetch(appUrl, { signal: AbortSignal.timeout(2000) });

        return response.ok;
    } catch {
        return false;
    }
}

let seenUp = false;
let failures = 0;

setInterval(async () => {
    if (await appIsUp()) {
        seenUp = true;
        failures = 0;

        return;
    }

    if (!seenUp) {
        return;
    }

    failures += 1;

    if (failures >= maxFailures) {
        server.kill();
        process.exit(1);
    }
}, intervalMs);
