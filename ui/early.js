// Runs before the first paint, so the macOS layout never flashes in late.
if (/Mac/.test(navigator.userAgent)) document.documentElement.classList.add('mac');
