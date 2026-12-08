// Coordinate every open window before activating a release. No automatic
// reload may interrupt a transfer or discard unsaved developer setup material.
export async function watchForUpdates({ available, reload, unavailable, canUpdate = () => false }) {
  if (!('serviceWorker' in navigator) || !window.isSecureContext) return null;
  let hasController = Boolean(navigator.serviceWorker.controller);
  const registration = await navigator.serviceWorker.register('./sw.js', {scope:'./', updateViaCache:'none'});
  let announced = null;
  let activationPending = false;
  let requesting = false;
  let upgradeProposed = false;
  let reloadStarted = false;
  const finishUpgrade = () => {
    if (reloadStarted) return;
    if (canUpdate()) { reloadStarted = true; reload(); }
    else activationPending = true;
  };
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
        upgradeProposed = true;
        worker.postMessage({type:'KPLR_ACTIVATE_WHEN_IDLE'}, [channel.port2]);
      });
      if (!allowed) unavailable();
    } finally { requesting = false; }
  };
  navigator.serviceWorker.addEventListener('message', event => {
    if (event.data?.type === 'KPLR_UPDATE_IDLE_QUERY') {
      const safe = canUpdate();
      if (safe) upgradeProposed = true;
      event.ports[0]?.postMessage({safe});
    }
  });
  navigator.serviceWorker.addEventListener('controllerchange', () => {
    const isUpgrade = hasController || upgradeProposed;
    hasController = Boolean(navigator.serviceWorker.controller);
    if (!isUpgrade) return;
    finishUpgrade();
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
    worker?.addEventListener('statechange', () => {
      if (worker.state === 'installed') offer();
      // An uncontrolled first-load window does not prevent automatic activation
      // and receives no controllerchange. Still reload its old application code.
      if (worker.state === 'activated' && announced === worker) finishUpgrade();
    });
  });
  offer();
  const check = () => { if (navigator.onLine && !document.hidden) registration.update().catch(() => {}); };
  window.addEventListener('online', check);
  document.addEventListener('visibilitychange', check);
  setInterval(check, 5 * 60 * 1000);
  setInterval(() => {
    if (document.hidden) return;
    if (activationPending && canUpdate()) { activationPending=false; finishUpgrade(); }
    else if (registration.waiting) activate();
  }, 15000);
  return registration;
}
