// A waiting release becomes active only after explicit user action. Never clear
// IndexedDB, reload during a transfer, or cache an arbitrary update response.
export async function watchForUpdates({ available, reload, unavailable }) {
  if (!('serviceWorker' in navigator) || !window.isSecureContext) return null;
  const registration = await navigator.serviceWorker.register('./sw.js', {scope:'./', updateViaCache:'none'});
  let announced = null;
  let applying = false;
  const offer = () => {
    if (!registration.active || !registration.waiting || registration.waiting === announced) return;
    announced = registration.waiting;
    available(async () => {
      if (!registration.waiting) { unavailable(); return; }
      applying = true;
      registration.waiting.postMessage({type:'KPLR_ACTIVATE_UPDATE'});
    });
  };
  navigator.serviceWorker.addEventListener('controllerchange', () => {
    if (applying) { applying = false; reload(); }
  });
  registration.addEventListener('updatefound', () => {
    const worker = registration.installing;
    worker?.addEventListener('statechange', () => { if (worker.state === 'installed') offer(); });
  });
  offer();
  const check = () => { if (navigator.onLine && !document.hidden) registration.update().catch(() => {}); };
  window.addEventListener('online', check);
  document.addEventListener('visibilitychange', check);
  setInterval(check, 5 * 60 * 1000);
  return registration;
}
