// Coordinate every open window before activating a release. No automatic
// reload may interrupt a transfer or discard unsaved developer setup material.
export async function watchForUpdates({ available, reload, unavailable, canUpdate = () => false }) {
  if (!('serviceWorker' in navigator) || !window.isSecureContext) return null;
  const initiallyControlled = Boolean(navigator.serviceWorker.controller);
  const registration = await navigator.serviceWorker.register('./sw.js', {scope:'./', updateViaCache:'none'});
  let announced = null;
  let activationPending = false;
  let requesting = false;
  const activate = async () => {
    if (!registration.waiting) return;
    if (!canUpdate() || requesting) return;
    requesting = true;
    const worker = registration.waiting;
    try {
      const allowed = await new Promise(resolve => {
        const channel = new MessageChannel();
        const timer = setTimeout(() => { channel.port1.close(); resolve(false); }, 5000);
        channel.port1.onmessage = event => { clearTimeout(timer); channel.port1.close(); resolve(event.data?.activating === true); };
        worker.postMessage({type:'KPLR_ACTIVATE_WHEN_IDLE'}, [channel.port2]);
      });
      if (!allowed) unavailable();
    } finally { requesting = false; }
  };
  navigator.serviceWorker.addEventListener('message', event => {
    if (event.data?.type === 'KPLR_UPDATE_IDLE_QUERY') event.ports[0]?.postMessage({safe:canUpdate()});
  });
  navigator.serviceWorker.addEventListener('controllerchange', () => {
    if (!initiallyControlled) return;
    if (canUpdate()) reload();
    else activationPending = true;
  });
  const offer = () => {
    if (!registration.active || !registration.waiting || registration.waiting === announced) return;
    announced = registration.waiting;
    available(activate);
    // Keep a visible notice; activate on the next idle check, not midway through
    // the callback that announced it. All other tabs must acknowledge safety.
  };
  registration.addEventListener('updatefound', () => {
    const worker = registration.installing;
    worker?.addEventListener('statechange', () => { if (worker.state === 'installed') offer(); });
  });
  offer();
  const check = () => { if (navigator.onLine && !document.hidden) registration.update().catch(() => {}); };
  window.addEventListener('online', check);
  document.addEventListener('visibilitychange', check);
  setInterval(check, 5 * 60 * 1000);
  setInterval(() => {
    if (document.hidden) return;
    if (activationPending && canUpdate()) { activationPending=false; reload(); }
    else if (registration.waiting) activate();
  }, 15000);
  return registration;
}
