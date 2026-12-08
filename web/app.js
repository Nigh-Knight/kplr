import { MAX_FILE_BYTES, UserError, safeFilename, validateConfig, devConfig, errorText, providerIds, healthLabel, fileIcon } from './safety.js';
import { ICONS } from './icon-map.js';
import { loadGoogleIdentity, authorizeGoogle } from './google-auth.js';
import { validateDriveKit, driveViewConfig, exportConnection, assertDriveAuthorization } from './drive-session.js';
import { rememberedGoogle, rememberGoogle, forgetGoogle } from './device-state.js';
import { watchForUpdates } from './updates.js';
import { operationUI } from './operation-ui.js';
import { diagnosticSummary } from './diagnostics.js';


const $ = (id) => document.getElementById(id);
const state = { runtime: null, vault: null, config: null, catalog: null, busy: false, refreshed: null, stale: false, kitExported: false, kitDownloaded: false, draft: null, kit: null, diagnostics: null, install: null, locking: false };
const developerMode = new URL(location.href).searchParams.get('developer') === '1';
const allRoutes = ['library', 'providers', 'jobs', 'settings', 'connect'];
const routes = developerMode ? allRoutes : ['library', 'providers', 'connect'];
document.body.classList.toggle('developer-mode', developerMode);
document.querySelectorAll('[data-developer]').forEach(element => { element.hidden = !developerMode; });
$('normal-connect').hidden = developerMode;
const activity = [];
let unreadNotifications = 0;
let applyUpdate = null;
let updatePendingReload = false;
let publicClientId = '';
let bootstrap = null;
let normalOpening = false;
let foregroundRunning = false;
let checkpointRevision = null;
let checkpointRetryAt = 0;
let dialogOpener = null;
let providerNumber = 0;
let googleAuth = null;
let googleReady = false;
let googleExpiryTimer;
let drivePlanDownloaded = false;
let driveCandidate = null;
let driveCandidateIdentity = null;
let cancelRequested = false;
const operation = operationUI({onCancel:()=>{cancelRequested=true;}});
function cancellationPoint() { if (cancelRequested) throw new UserError('Operation stopped. A request already sent may have completed. Refresh the library before retrying; originals are unchanged.'); }

function el(tag, text, className) {
  const element = document.createElement(tag);
  if (text != null) element.textContent = text;
  if (className) element.className = className;
  return element;
}
function icon(name, className = '') {
  const image = document.createElement('img');
  image.src = ICONS[name] || ICONS.file;
  image.alt = '';
  image.width = 48;
  image.height = 48;
  image.className = `object-icon ${className}`;
  return image;
}
function action(text, handler, className = 'secondary') {
  const button = el('button', text, className);
  button.type = 'button';
  button.addEventListener('click', handler);
  return button;
}
function message(text, type = '') {
  $('notice').textContent = text;
  $('notice').className = `notice ${type}`;
  $('notice').hidden = false;
  $('notice').dataset.route = location.hash;
  activity.unshift({ text, type, at: Date.now() });
  if (!$('notifications-dialog').open) unreadNotifications++;
  activity.splice(40);
  renderActivity();
}
function renderActivity() {
  const count = unreadNotifications + (applyUpdate ? 1 : 0);
  $('notification-count').textContent = String(Math.min(count, 99));
  $('notification-count').hidden = !count;
  $('notifications-open').setAttribute('aria-label', count ? `Notifications, ${count} unread` : 'Notifications');
  $('activity-list').replaceChildren();
  for (const item of activity) {
    const entry = el('section', null, `notice ${item.type}`);
    const dismiss = action('', () => {
      const index=activity.indexOf(item); if(index>=0) activity.splice(index,1);
      renderActivity();
    }, 'notification-dismiss icon-button');
    dismiss.setAttribute('aria-label','Dismiss notification');
    const cross=document.createElement('img');cross.src='./icons/elementary/actions/48/process-stop.png';cross.alt='';
    dismiss.append(cross);
    entry.append(dismiss, el('p', item.text), el('p', date(item.at), 'caption'));
    $('activity-list').append(entry);
  }
}
function date(value) { return value ? new Date(value).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }) : 'Not recorded'; }
function bytes(value) {
  if (value < 1024) return `${value} B`;
  if (value < 1048576) return `${(value / 1024).toFixed(1)} KiB`;
  return `${(value / 1048576).toFixed(1)} MiB`;
}
function providerName(id) { return state.config?.providers.find((p) => p.id === id)?.label || id; }
function currentFile(id) { return state.catalog?.files.find((f) => f.id === id); }
function requireSession() {
  if (!state.vault) throw new UserError('Connect a library first.');
  if (state.config?.kind === 'google-drive') assertDriveAuthorization(googleAuth, state.config.client_id);
  if (!navigator.onLine) throw new UserError('You’re offline. Reconnect before reading or changing remote storage.');
}

async function run(label, work, onError) {
  if (state.busy) return;
  state.busy = true;
  $('notice').hidden = true;
  cancelRequested = false;
  document.body.setAttribute('aria-busy', 'true');
  operation.start(label);
  const disabled = new Map();
  document.querySelectorAll('button, form input, form select').forEach((control) => {
    if (control.id === 'operation-cancel') return;
    disabled.set(control, control.disabled);
    control.disabled = true;
  });
  try { await work(); cancellationPoint(); }
  catch (error) {
    if (error?.name === 'Unauthorized' && state.config?.kind === 'google-drive') {
      googleAuth = null;
      clearTimeout(googleExpiryTimer);
      state.stale = true;
      $('google-auth-state').textContent = 'Google rejected this authorization. Authorize again, then reopen your recovery kit.';
    }
    const text = errorText(error);
    if (!developerMode && error?.name === 'Unauthorized') $('normal-auth-state').textContent = 'Google needs you to sign in again. Your library is unchanged.';
    message(text, 'error');
    if (onError) onError(text);
  } finally {
    if (!developerMode && !normalOpening && bootstrap && googleAuth?.expiresAt > Date.now()) await protectCatalog();
    state.busy = false;
    for (const [control, wasDisabled] of disabled) if (control.isConnected) control.disabled = wasDisabled;
    operation.stop();
    if (cancelRequested && state.vault) {
      try { await refresh(); } catch { state.stale = true; }
    }
    document.body.removeAttribute('aria-busy');
    updateSessionControls();
  }
}

async function refresh() {
  requireSession();
  try {
    state.catalog = JSON.parse(await state.vault.snapshot());
    state.refreshed = Date.now();
    state.stale = false;
  } catch (error) {
    state.stale = true;
    render();
    throw error;
  }
  render();
}

function downloadBlob(content, name, type = 'application/octet-stream') {
  const blob = content instanceof Blob ? content : new Blob([content], { type });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = safeFilename(name);
  link.rel = 'noopener';
  document.body.append(link);
  link.click();
  link.remove();
  // Give mobile browsers time to hand the explicit download to their download UI.
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}

function route() {
  const name = routes.includes(location.hash.slice(1)) ? location.hash.slice(1) : 'library';
  for (const key of allRoutes) {
    const view = $(`view-${key}`);
    if (view) view.hidden = key !== name;
  }
  document.querySelectorAll('[data-route]').forEach((link) => {
    if (link.dataset.route === name) link.setAttribute('aria-current', 'page');
    else link.removeAttribute('aria-current');
  });
  // Do not carry a completed upload's success banner into an unrelated screen.
  if ($('notice').dataset.route !== location.hash && !$('notice').classList.contains('error')) $('notice').hidden = true;
  document.title = `kplr · ${name === 'settings' ? 'Recovery' : name === 'providers' ? 'Connections' : name[0].toUpperCase() + name.slice(1)}`;
  $('main').focus({ preventScroll: true });
  window.scrollTo(0, 0);
}

function updateSessionControls() {
  const connected = Boolean(state.vault);
  $('refresh').hidden = !developerMode || !connected;
  $('lock').hidden = !developerMode || (!connected && !state.draft && !googleAuth && !state.config);
  $('upload-open').hidden = !connected;
  $('welcome').hidden = connected;
  $('library-connected').hidden = !connected;
  $('connection-replacement').hidden = !connected;
  for (const id of ['run-jobs', 'backup', 'restore', 'diagnostics', 'export-kit']) $(id).disabled = !connected || state.busy;
  $('backup').disabled ||= !state.config?.recovery;
  $('restore').disabled ||= !state.config?.recovery;
  const driveExpired = state.config?.kind === 'google-drive' && (!googleAuth || googleAuth.expiresAt <= Date.now());
  $('upload-open').disabled = state.busy || !state.catalog || driveExpired;
  $('run-jobs').disabled ||= driveExpired;
  $('connect-submit').disabled = state.busy || !state.runtime || ($('connect-method').value === 'kit' && !state.kit);
  $('google-authorize').disabled = state.busy || !googleReady;
  if (isDriveConnection()) $('connect-submit').disabled ||= !googleAuth || googleAuth.expiresAt <= Date.now();
  const kind = state.config?.providers.every((p) => p.kind === 'dev') ? 'Development' : 'Connected';
  $('session-state').textContent = !connected ? 'Not connected' : !navigator.onLine ? 'Offline · session open' : driveExpired ? 'Google reauthorization needed' : state.stale ? 'Connection needs attention' : kind;
  $('kit-status').textContent = state.kitExported ? 'You confirmed an independent, readable recovery kit. Keep it private.' : state.kitDownloaded ? 'Download requested. Confirm the kit actually saved and is readable; a download request alone is not evidence.' : 'No kit exported this session. Save it before you lock or reload.';
  $('kit-confirm-label').hidden = !state.kitDownloaded;
  $('normal-google').disabled = state.busy || !state.runtime || !publicClientId;
  $('activity-diagnostics').disabled = !connected || state.busy;
  $('save-diagnostic-report').disabled = !connected || state.busy;
  if (!developerMode) $('connection-replacement').hidden = true;
}

function render() {
  updateSessionControls();
  renderLibrary();
  renderProviders();
  renderJobs();
  renderActivity();
  const copy = state.catalog?.recovery_copy_at_ms;
  $('backup-state').textContent = !state.vault ? 'Connect a library to inspect recovery-copy evidence.' : !state.config.recovery ? 'No recovery-copy provider configured. Reconnect with an independent provider to enable catalog backup.' : copy ? `Last catalog-copy evidence: ${date(copy)}. It may not include later changes. Verify your independent kit separately.` : 'No successful catalog backup recorded. Make a copy and keep an independent recovery kit.';
}

function empty(target, title, detail) {
  const section = el('div', null, 'empty-state');
  section.append(el('h2', title), el('p', detail));
  target.replaceChildren(section);
  return section;
}
function renderLibrary() {
  const list = $('file-list');
  if (!state.vault) return;
  const local = state.config.providers.some((p) => p.kind === 'dev');
  const freshness = state.stale ? 'The last refresh failed; this list may be stale.' : state.refreshed ? `Catalog read ${date(state.refreshed)}.` : 'Catalog not loaded.';
  $('library-evidence').textContent = `${local ? 'Development storage: simulated durability. ' : 'Live provider verification pending. '}${freshness} A successful upload is not permission to delete your original.`;
  const files = state.catalog?.files || [];
  const query = $('search').value.trim().toLocaleLowerCase();
  const shown = files.filter((file) => file.name.toLocaleLowerCase().includes(query));
  $('file-count').textContent = `${shown.length} ${shown.length === 1 ? 'file' : 'files'}`;
  if (!state.catalog) return empty(list, 'Your session is connected', 'The catalog could not be loaded. Save your recovery kit, check the connection, and refresh.');
  if (!files.length) return empty(list, 'A clean start', 'Your library is empty. Add a file when you’re ready, and keep the original while you verify recovery.');
  if (!shown.length) return empty(list, 'No matching files', 'Try a different name, or clear the search to see everything.');
  list.replaceChildren();
  for (const file of shown) {
    const encrypted = file.policy.confidentiality === 'encrypted';
    const worn = file.health === 'degraded' || file.health === 'unrecoverable';
    const row = action('', () => showFile(file.id), `file-row ${encrypted ? 'sealed' : 'paper-record'} ${worn ? 'worn' : ''}`);
    const object = el('span', null, 'file-object');
    object.append(icon(fileIcon(file.name), 'file-symbol'));
    if (encrypted) object.append(icon('lock', 'file-lock'));
    const summary = el('span', null, 'file-summary');
    summary.append(el('span', file.name, 'file-name'), el('span', `${bytes(file.size)} · ${encrypted ? 'Encrypted' : 'Not encrypted'} · ${file.policy.redundancy === 'resilient' ? '2 + 1 resilient' : 'Single copy'}`, 'file-meta'));
    const evidence = el('span', null, 'file-evidence');
    const status = el('span', healthLabel(file), `status ${file.health === 'verified' && Date.now() - file.verified_at_ms <= 86400000 ? 'verified' : file.health === 'unrecoverable' ? 'unrecoverable' : ''}`);
    if (worn) status.prepend(icon('warning', 'status-icon'));
    evidence.append(status, el('span', file.verified_at_ms ? date(file.verified_at_ms) : 'No recovery check recorded', 'checked-at'));
    row.append(object, summary, evidence, icon('next', 'file-next'));
    list.append(row);
  }
}

function renderProviders() {
  const target = $('provider-list');
  if (!state.config) return empty(target, 'No storage connected', 'Connect a recovery kit, a local development service or your S3-compatible providers.');
  target.replaceChildren();
  for (const provider of state.config.providers) {
    const section = el('section', null, 'provider');
    const header = el('div', null, 'provider-header');
    const name = el('h2', provider.label);
    name.prepend(icon('storage'));
    header.append(name, el('span', provider.kind === 'dev' ? 'Local · simulated durability' : 'Live verification pending', 'status'));
    const roles = [provider.id === state.config.primary ? 'Primary catalog' : '', provider.id === state.config.recovery ? 'Recovery copy' : ''].filter(Boolean);
    section.append(header, el('p', `${provider.kind === 'dev' ? 'Development object store' : provider.kind === 'drive' ? 'Google Drive · single-copy' : 'S3-compatible'} · ${roles.join(' + ') || 'File storage'}`, 'muted'), el('p', `Failure domain: ${provider.failure_domain}. ${provider.kind === 'dev' ? 'A label simulates separation; these stores can share one disk.' : 'Independence is configured, not automatically proven.'}`, 'caption'));
    section.append(el('p', provider.id === state.config.primary && state.refreshed ? `Catalog last read ${date(state.refreshed)}${state.stale ? '; latest refresh failed' : ''}. File health requires separate readback.` : 'Reachability, authorization and capacity are not independently measured. Verify affected files for actual recovery evidence.', 'caption'));
    const affected = (state.catalog?.files || []).filter((file) => providerIds(file).includes(provider.id));
    const related = el('div', null, 'provider-files');
    related.append(el('p', `${affected.length} ${affected.length === 1 ? 'file uses' : 'files use'} this provider`, 'caption'));
    for (const file of affected.slice(0, 10)) related.append(action(file.name, () => showFile(file.id), 'text-link'), document.createElement('br'));
    if (affected.length > 10) related.append(el('p', 'Open the library for all files.', 'caption'));
    section.append(related);
    target.append(section);
  }
}

function renderJobs() {
  const target = $('job-list');
  if (!state.catalog) return empty(target, 'No job history loaded', 'Connect and refresh a library to see its durable jobs.');
  if (!state.catalog.jobs.length) return empty(target, 'Nothing waiting in the wings', 'Open a file’s details to schedule a move to a spare provider. Original placements are retained unless you explicitly choose retirement.');
  target.replaceChildren();
  for (const job of state.catalog.jobs) {
    const section = el('section', null, 'job');
    const header = el('div', null, 'job-header');
    header.append(action(currentFile(job.file_id)?.name || 'File details', () => showFile(job.file_id), 'text-link'), el('span', job.state === 'complete' ? 'Complete · recorded' : job.state, `status ${job.state === 'failed' ? 'failed' : ''}`));
    const phases = el('ol', null, 'job-phases');
    const phaseNames = ['pending', 'copied', 'verified', 'published', 'complete'];
    for (const phase of phaseNames) {
      const step = el('li', phase[0].toUpperCase() + phase.slice(1));
      if (phase === job.state) step.setAttribute('aria-current', 'step');
      phases.append(step);
    }
    section.append(header, phases, el('p', `${providerName(job.source)} → ${providerName(job.destination)}`, 'muted'), el('p', `Due ${date(job.not_before_ms)} · Updated ${date(job.updated_at_ms)} · Attempts ${job.attempts}`, 'caption'), el('p', job.retire_source ? 'Retire the selected source only after verified destination and published placement.' : 'Keep source objects after the new placement is published.', 'caption'));
    if (job.next_retry_ms) section.append(el('p', `Next automatic retry is eligible ${date(job.next_retry_ms)}; an active executor is still required.`, 'caption'));
    if (job.last_error) section.append(el('p', 'The last attempt failed. Check provider access and file recovery before retrying. Redacted diagnostics contain the recorded error category.', 'warning-text'));
    if (job.state === 'failed') section.append(action('Retry job', () => run('Requeuing job…', async () => { requireSession(); await state.vault.retry_job(job.id); await refresh(); message('Retry queued. Run a pass to continue from the saved checkpoint.'); })));
    target.append(section);
  }
}

function showDialog(dialog) {
  dialogOpener = document.activeElement;
  dialog.showModal();
}
function detailRow(dl, label, value) { dl.append(el('dt', label), el('dd', value)); }
function showFile(id, reopen = true) {
  const file = currentFile(id);
  if (!file) { message('This file is not in the loaded catalog. Refresh the library.', 'warning'); return; }
  $('file-title').textContent = file.name;
  const target = $('file-details');
  target.replaceChildren();
  const dl = el('dl');
  detailRow(dl, 'Size', bytes(file.size));
  detailRow(dl, 'Added', date(file.created_at_ms));
  detailRow(dl, 'Protection', `${file.policy.confidentiality === 'encrypted' ? 'Encrypted' : 'Not encrypted'} · ${file.policy.redundancy === 'resilient' ? '2 data + 1 parity' : 'Single copy'}`);
  detailRow(dl, 'Importance', `${file.policy.importance} / 100 · ${file.policy.replaceable ? 'replaceable' : 'not replaceable'}`);
  detailRow(dl, 'Placement', providerIds(file).map(providerName).join(', ') || 'No derived placement available');
  detailRow(dl, 'Last check', date(file.verified_at_ms));
  detailRow(dl, 'Evidence', healthLabel(file));
  detailRow(dl, 'SHA-256', file.sha256);
  target.append(dl);
  const feedback = el('p', null, 'notice');
  feedback.setAttribute('role', 'status');
  feedback.hidden = true;
  const report = (text, error = false) => { feedback.textContent = text; feedback.className = `notice ${error ? 'error' : ''}`; feedback.hidden = false; };
  const actions = el('div', null, 'actions');
  actions.append(action('Recover & download', () => run('Recovering and checking file bytes…', async () => {
    requireSession();
    const content = await state.vault.download(id);
    downloadBlob(content, file.name);
    report('Download requested. These are plaintext file bytes; choose a trusted location and confirm the download finished.');
  }, (text) => report(text, true)), 'primary'));
  actions.append(action('Verify stored file', () => run('Reading and verifying stored pieces…', async () => {
    requireSession();
    const result = JSON.parse(await state.vault.verify(id));
    await refresh();
    showFile(id, false);
    const resultText = `${result.recoverable ? 'Recoverable at this check' : 'Not recoverable at this check'} · ${result.available} of ${result.expected} pieces available · ${date(result.checked_at_ms)}. ${result.detail}`;
    const evidence = el('p', resultText, 'notice');
    evidence.setAttribute('role', 'status');
    $('file-details').prepend(evidence);
  }, (text) => report(text, true))));
  target.append(actions, feedback, el('p', 'Recovery downloads plaintext to this device. No content is previewed here. Verification is a point-in-time readback, not a guarantee of future retention or permission to delete your original.', 'evidence'));

  const rename = el('details');
  rename.append(el('summary', 'Rename file'));
  const renameForm = el('form');
  const label = el('label', 'File name');
  const input = document.createElement('input');
  input.value = file.name;
  input.required = true;
  input.maxLength = 240;
  label.append(input);
  const save = el('button', 'Save name', 'secondary');
  save.type = 'submit';
  renameForm.append(label, save);
  renameForm.addEventListener('submit', (event) => {
    event.preventDefault();
    const name = input.value.trim();
    if (!name) return;
    run('Saving file name…', async () => { requireSession(); await state.vault.rename(id, name); await refresh(); showFile(id, false); }, (text) => report(text, true));
  });
  rename.append(renameForm);
  target.append(rename);

  const rotation = el('details');
  rotation.append(el('summary', 'Schedule a provider move'));
  const form = el('form');
  const destLabel = el('label', 'Destination provider');
  const select = document.createElement('select');
  const placements = providerIds(file);
  const domains = new Set(state.config.providers.filter((p) => placements.includes(p.id)).map((p) => p.failure_domain));
  for (const provider of state.config.providers) {
    if (placements.includes(provider.id) || domains.has(provider.failure_domain)) continue;
    select.append(new Option(provider.label, provider.id));
  }
  destLabel.append(select);
  const dueLabel = el('label', 'Not before (your local time)');
  const due = document.createElement('input');
  due.type = 'datetime-local';
  dueLabel.append(due);
  const retireLabel = el('label', null, 'check');
  const retire = document.createElement('input');
  retire.type = 'checkbox';
  retireLabel.append(retire, el('span', 'Retire selected source objects after verification and catalog publication. Leave unchecked to keep them.'));
  const schedule = el('button', 'Schedule move', 'secondary');
  schedule.type = 'submit';
  schedule.disabled = select.options.length === 0;
  form.append(el('p', 'Moves one selected source provider’s piece per chunk, not the whole file onto one backend. The destination needs an independent failure domain. Source retirement also requires a successful independent catalog backup. Leave the time blank to make it due now.', 'caption'), destLabel, dueLabel, retireLabel, schedule);
  if (!select.options.length) form.append(el('p', 'No independent spare provider is configured. Reconnect with one added to your configuration.', 'caption'));
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    const dueMs = due.value ? new Date(due.value).getTime() : Date.now();
    const destination = select.value;
    const retireSource = retire.checked;
    run('Scheduling provider move…', async () => {
      requireSession();
      if (!Number.isFinite(dueMs)) throw new UserError('Choose a valid local date and time.');
      await state.vault.schedule_rotation(id, destination, dueMs, retireSource);
      await refresh();
      $('file-dialog').close();
      if (developerMode) location.hash = 'jobs';
      else $('file-dialog').close();
      message(developerMode ? 'Move scheduled. Run a pass when it is due; closed browsers do not execute jobs.' : 'Your file move is scheduled. Keep this app open; kplr handles the transfer steps automatically.');
    }, (text) => report(text, true));
  });
  rotation.append(form);
  target.append(rotation);
  if (reopen && !$('file-dialog').open) showDialog($('file-dialog'));
  else if (!reopen) target.querySelector('button')?.focus({ preventScroll: true });
}

function updatePolicy() {
  const plain = $('confidentiality').value === 'plain';
  const single = $('redundancy').value === 'single';
  $('policy-note').textContent = `${plain ? 'Not encrypted: storage providers can access content. Redundancy does not provide confidentiality.' : 'Encrypted before storage using the vault key.'} ${single ? 'Single copy: losing that provider can lose the file.' : '2 + 1: roughly 1.5× payload storage, requiring three independent providers. This is not a guarantee of retention.'}`;
  $('policy-note').className = plain || single ? 'caption warning-text' : 'caption';
}
function openUpload() {
  if (!state.vault || state.busy) return;
  const target = $('placement-options');
  target.replaceChildren();
  for (const provider of state.config.providers) {
    const label = el('label', null, 'check');
    const input = document.createElement('input');
    input.type = 'checkbox';
    input.value = provider.id;
    label.append(input, el('span', `${provider.label} · ${provider.failure_domain}`));
    target.append(label);
  }
  const singleDrive = state.config.kind === 'google-drive';
  $('redundancy').querySelector('[value="resilient"]').disabled = singleDrive;
  if (singleDrive) $('redundancy').value = 'single';
  $('upload-error').hidden = true;
  updateImportance();
  updatePolicy();
  showDialog($('upload-dialog'));
}

function addProvider() {
  const number = ++providerNumber;
  const section = el('section', null, 'provider-fields');
  section.dataset.provider = String(number);
  section.append(el('h3', `Provider ${number}`));
  const fields = [
    ['id', 'Provider ID', 'text', `provider-${number}`], ['label', 'Display name', 'text', `Provider ${number}`],
    ['failure_domain', 'Independent failure domain', 'text', ''], ['endpoint', 'HTTPS endpoint (without bucket)', 'url', ''],
    ['bucket', 'Bucket', 'text', ''], ['region', 'Region (R2: auto)', 'text', 'auto'],
    ['access_key', 'Access key', 'password', ''], ['secret_key', 'Secret key', 'password', ''], ['session_token', 'Session token (optional)', 'password', '']
  ];
  for (const [key, text, type, value] of fields) {
    const label = el('label', text);
    const input = document.createElement('input');
    input.type = type;
    input.value = value;
    input.dataset.field = key;
    input.autocomplete = 'off';
    input.spellcheck = false;
    if (key === 'id' || key === 'label') input.addEventListener('input', updateProviderChoices);
    label.append(input);
    section.append(label);
  }
  section.append(action('Remove provider', () => { section.remove(); updateProviderChoices(); }, 'quiet'));
  $('s3-providers').append(section);
  updateProviderChoices();
}
function providerForms() {
  return [...document.querySelectorAll('.provider-fields')].map((section) => {
    const provider = { kind: 's3' };
    section.querySelectorAll('[data-field]').forEach((input) => { provider[input.dataset.field] = input.value.trim() || null; });
    return provider;
  });
}
function updateProviderChoices() {
  const primary = $('primary-provider').value;
  const recovery = $('recovery-provider').value;
  $('primary-provider').replaceChildren();
  $('recovery-provider').replaceChildren(new Option('No recovery copy', ''));
  for (const provider of providerForms()) {
    $('primary-provider').append(new Option(provider.label || provider.id || 'Unnamed provider', provider.id || ''));
    $('recovery-provider').append(new Option(provider.label || provider.id || 'Unnamed provider', provider.id || ''));
  }
  if ([...$('primary-provider').options].some((option) => option.value === primary)) $('primary-provider').value = primary;
  if ([...$('recovery-provider').options].some((option) => option.value === recovery)) $('recovery-provider').value = recovery;
}
function isDriveConnection() { return $('connect-method').value === 'google' || ($('connect-method').value === 'kit' && state.kit?.kind === 'google-drive'); }
function updateConnectionForm() {
  const method = $('connect-method').value;
  const drive = isDriveConnection();
  $('google-connection').hidden = !drive;
  $('connect-intent').querySelector('[value="restore"]').disabled = drive;
  $('connect-intent').querySelector('[value="finish"]').disabled = !drive || method !== 'kit';
  if (!drive && $('connect-intent').value === 'finish') $('connect-intent').value = 'open';
  if (drive && $('connect-intent').value === 'restore') $('connect-intent').value = 'open';
  if (method === 'google') $('connect-intent').value = 'create';
  $('connect-intent').disabled = method === 'google';
  $('google-plan').hidden = method !== 'google' || state.draft?.kind !== 'google-drive';
  $('connect-intent').querySelector('[value="create"]').disabled = method === 'kit';
  if (method === 'kit' && $('connect-intent').value === 'create') $('connect-intent').value = 'open';
  const create = $('connect-intent').value === 'create';
  $('connect-kit').hidden = method !== 'kit';
  $('connect-manual').hidden = method === 'kit' || method === 'google';
  $('connect-dev').hidden = method !== 'dev';
  $('connect-s3').hidden = method !== 's3';
  $('vault-key').readOnly = create;
  $('key-help').textContent = create ? 'A new cryptographic key is generated when you connect. Save the resulting recovery kit; kplr cannot reset this key.' : 'Use the original key. A different key cannot open your library.';
  $('connect-submit').textContent = method === 'google' ? (state.draft?.kind === 'google-drive' ? 'Create prepared Drive library' : 'Prepare new Drive library') : drive ? ($('connect-intent').value === 'finish' ? 'Finish prepared Drive library' : 'Check writes & open Drive library') : create ? 'Create library' : $('connect-intent').value === 'restore' ? 'Restore & open library' : 'Open library';
  updateSessionControls();
}
function clearConnectionSecrets() {
  $('vault-key').value = '';
  $('kit-file').value = '';
  state.kit = null;
  $('kit-preview').replaceChildren();
  $('s3-providers').replaceChildren();
  providerNumber = 0;
  addProvider();
  $('connection-consent').checked = false;
}

$('connect-form').addEventListener('submit', (event) => {
  event.preventDefault();
  if (state.config && !state.kitExported && !window.confirm('Replace this session without a confirmed saved recovery kit? The old key will be forgotten after the new connection succeeds. Cancel to export and confirm your current kit first.')) return;
  const method = $('connect-method').value;
  if (state.draft && ((state.draft.kind === 'google-drive') !== isDriveConnection())) {
    if (!window.confirm('Switching connection types discards the prepared library plan from memory. Save its recovery kit first; an earlier request may have completed. Continue?')) return;
    if (driveCandidate?.drive_probe_pending()) { message('Retry the existing Drive plan first: its disposable test object may still need cleanup.', 'warning'); return; }
    driveCandidate?.free(); driveCandidate = null; driveCandidateIdentity = null;
    state.draft = null; $('draft-kit').hidden = true; $('google-plan').hidden = true;
  }
  if (isDriveConnection()) { connectDrive(); return; }
  const intent = $('connect-intent').value;
  const kit = state.kit;
  const base = $('dev-url').value.trim();
  const providers = providerForms();
  const primary = $('primary-provider').value;
  const recovery = $('recovery-provider').value;
  let key = $('vault-key').value.trim();
  run(intent === 'create' ? 'Creating an empty remote catalog…' : 'Opening your library…', async () => {
    if (!state.runtime) throw new UserError('The file engine is not loaded. Reconnect and reload the page.');
    if (!navigator.onLine) throw new UserError('Connect to the network before opening remote storage.');
    let config;
    if (method === 'kit') {
      if (!kit) throw new UserError('Choose a valid recovery kit, then review its endpoints before connecting.');
      config = kit;
    } else {
      if (intent === 'create') key = state.draft?.key || state.runtime.new_key();
      try { config = method === 'dev' ? devConfig(base, key) : validateConfig({ key, primary, recovery, providers }); }
      catch (error) { if (error instanceof TypeError) throw new UserError('Enter a valid storage service URL.'); throw error; }
    }
    const candidate = new state.runtime.Vault(JSON.stringify(config));
    // Preserve a newly generated key even if an uncertain network outcome follows.
    if (intent === 'create') {
      state.draft = config;
      $('draft-kit').hidden = false;
      $('vault-key').value = config.key;
    }
    try {
      if (intent === 'create') await candidate.initialize();
      if (intent === 'restore') await candidate.restore_catalog();
      const catalog = JSON.parse(await candidate.snapshot());
      state.vault?.free();
      state.vault = candidate;
      googleAuth = null; clearTimeout(googleExpiryTimer);
      driveCandidate?.free(); driveCandidate = null; driveCandidateIdentity = null;
      state.config = config;
      state.catalog = catalog;
      state.refreshed = Date.now();
      state.stale = false;
      state.kitExported = false;
      state.kitDownloaded = false;
      $('kit-confirm').checked = false;
      state.draft = null;
      state.diagnostics = null;
      $('diagnostics-area').hidden = true;
      $('diagnostics-text').textContent = '';
      $('draft-kit').hidden = true;
      clearConnectionSecrets();
      render();
      location.hash = 'library';
      message(intent === 'create' ? 'Your empty library is ready. Download the recovery kit in Recovery before you lock or reload. Keep your original files.' : 'Library opened. The catalog is loaded; individual files still need verification. Save your recovery kit before locking or reloading.');
    } catch (error) {
      candidate.free();
      throw error;
    }
  }, (text) => {
    if (intent === 'create' && state.draft) message(`${text} Creation could not be confirmed. Save the attempted recovery kit below, then choose “Open an existing library” before retrying.`, 'warning');
  });
});

// Normal-user flow: Google authorizes the source; the private remote bootstrap
// supplies the library key. No kit export/import and no persisted bearer token.
async function openGoogleLibrary(auth) {
  assertDriveAuthorization(auth, publicClientId);
  const record = JSON.parse(await state.runtime.discover_drive_library(auth.token, true));
  if (!record) throw new UserError('The library could not be located. No local files were changed.');
  const kit = validateDriveKit({ format:1, kind:'google-drive', client_id:publicClientId, key:record.key, drive:record.drive });
  const candidate = state.runtime.Vault.from_drive(JSON.stringify(record.drive), record.key, auth.token);
  try {
    if (!record.initialized) await candidate.create_drive_folder();
    let catalog;
    try { catalog = JSON.parse(await candidate.snapshot()); }
    catch (error) {
      if (error?.name !== 'NotFound') throw error;
      if (record.initialized) {
        if (!record.drive.recovery_id) throw error;
        await candidate.qualify_drive();
        await candidate.confirm_drive_library(JSON.stringify(record));
        await candidate.restore_checkpoint();
        catalog = JSON.parse(await candidate.snapshot());
        message('Your missing library index was restored from its saved copy. File checks are now marked unknown; verify important files before relying on them.', 'warning');
      }
    }
    $('progress-label').textContent = 'Checking your storage connection…';
    await candidate.qualify_drive();
    await candidate.confirm_drive_library(JSON.stringify(record));
    if (!catalog) {
      try { await candidate.initialize(); } catch (error) { if (error?.name !== 'Conflict') throw error; }
      catalog = JSON.parse(await candidate.snapshot());
    }
    if (!record.initialized) await candidate.mark_drive_initialized(JSON.stringify(record));
    state.vault?.free(); state.vault = candidate;
    state.config = driveViewConfig(kit); state.catalog = catalog;
    state.stale = false; state.refreshed = Date.now();
    bootstrap = record; checkpointRevision = null; checkpointRetryAt = 0;
    state.kitExported = true; state.kitDownloaded = false;
    state.draft = null; googleAuth = auth;
    clearTimeout(googleExpiryTimer);
    googleExpiryTimer = setTimeout(() => {
      googleAuth = null; state.stale = true;
      $('normal-auth-state').textContent = 'Google needs authorization again. Your files are unchanged.';
      message('Sign in to Google again to continue using this library.', 'warning');
      updateSessionControls();
    }, Math.max(0,auth.expiresAt-Date.now()));
    try { await rememberGoogle(publicClientId); }
    catch { message('This browser could not remember your connection. You can still use the library and sign in next time.', 'warning'); }
    $('normal-forget').hidden = false;
    $('normal-google').textContent = 'Open Google account';
    $('normal-auth-state').textContent = 'Connected. Your library information is stored privately in Google Drive.';
    render(); location.hash = 'library';
    await protectCatalog();
    message('Your library is ready. Files remain single-copy until independent storage is connected.');
  } catch (error) {
    const pending = candidate.drive_probe_pending();
    candidate.free();
    throw new UserError(`${errorText(error)} Your private library information has been preserved; no replacement key or empty catalog will be created for an initialized library. ${pending ? 'A small temporary connection-check object may remain in the kplr folder.' : ''}`);
  }
}
async function normalAuthorization(automatic = false) {
  normalOpening = true;
  // Call from a real click, or one best-effort no-prompt renewal on remembered startup.
  const pending = authorizeGoogle(publicClientId, { automatic });
  let authorized = false;
  await run(automatic ? 'Opening your remembered library…' : 'Connecting Google Drive…', async () => {
    const auth = await pending;
    authorized = true;
    $('normal-auth-state').textContent = 'Google authorization succeeded. Opening your library…';
    await openGoogleLibrary(auth);
  }, () => { $('normal-auth-state').textContent = authorized ? 'Google authorized successfully, but the library could not open. See the error above; repeatedly signing in will not repair a storage error.' : 'Google authorization did not finish. Try again or check whether the popup was blocked.'; });
  normalOpening = false;
}
$('normal-google').addEventListener('click', () => {
  if (!$('normal-consent').checked) { message('Confirm the connection permission before continuing.', 'warning'); return; }
  if (!googleReady) {
    run('Preparing Google sign-in…', async () => {
      await loadGoogleIdentity(); googleReady = true;
      $('normal-google').textContent = 'Continue with Google';
      $('normal-auth-state').textContent = 'Ready. Continue with Google to select your account.';
    });
    return;
  }
  normalAuthorization();
});
$('normal-forget').addEventListener('click', () => {
  if (state.busy) return;
  run('Forgetting this device…', async () => {
    await forgetGoogle(); state.locking = true; location.reload();
  });
});
function safeUpdateReload() {
  if (state.busy) { updatePendingReload = true; $('update-feedback').textContent = 'Update ready. Reload after the current operation finishes.'; return; }
  if ((state.draft || (state.config && !state.kitExported && !bootstrap)) && !window.confirm('Save your prepared recovery key before reloading. Reload anyway?')) return;
  state.locking = true; location.reload();
}
$('update-reload').addEventListener('click', async () => {
  if (!applyUpdate) return;
  if (state.busy) { $('update-feedback').textContent = 'Finish the current operation before updating.'; return; }
  if (state.draft || (state.config && !state.kitExported && !bootstrap)) {
    $('update-feedback').textContent = 'Save your prepared recovery kit first. Updating would forget unsaved setup information.';
    return;
  }
  if (updatePendingReload) { safeUpdateReload(); return; }
  $('update-feedback').textContent = 'Activating the update…';
  await applyUpdate();
});
$('notifications-open').addEventListener('click', () => {
  unreadNotifications = 0; renderActivity(); showDialog($('notifications-dialog'));
});
$('activity-diagnostics').addEventListener('click', () => run('Reading diagnostic details…', async () => {
  requireSession();
  $('activity-diagnostics-text').textContent = diagnosticSummary(JSON.parse(await state.vault.diagnostics()));
  $('activity-diagnostics-text').hidden = false;
}));
$('save-diagnostic-report').addEventListener('click', () => run('Saving a diagnostic summary…',async()=>{
  requireSession();await state.vault.record_diagnostic_report();await refresh();
  message('Diagnostic summary saved in this encrypted library. An authorized compatible CLI can retrieve it with kplr logs. It was not sent to a developer inbox.');
}));
async function protectCatalog() {
  if (developerMode || !bootstrap?.drive.recovery_id || !state.vault || !googleAuth || googleAuth.expiresAt <= Date.now() || checkpointRevision === state.catalog?.revision || Date.now() < checkpointRetryAt) return;
  try {
    await state.vault.checkpoint_catalog();
    state.catalog = JSON.parse(await state.vault.snapshot());
    checkpointRevision = state.catalog.revision;
    render();
  } catch {
    checkpointRetryAt = Date.now() + 60000;
    message('Your changes are saved, but kplr could not refresh the library index recovery copy. It will retry while this app is open. Keep your originals.', 'warning');
  }
}
async function progressForegroundJobs() {
  if (developerMode || state.busy || normalOpening || foregroundRunning || !state.vault || !navigator.onLine || document.hidden) return;
  if (state.config?.kind === 'google-drive' && (!googleAuth || googleAuth.expiresAt <= Date.now())) return;
  const due = state.catalog?.jobs.some(job => !['complete','failed'].includes(job.state) && job.not_before_ms <= Date.now() || job.state === 'failed' && job.next_retry_ms && job.next_retry_ms <= Date.now());
  if (!due) {
    if (!developerMode && bootstrap?.drive.recovery_id && checkpointRevision !== state.catalog?.revision && Date.now() >= checkpointRetryAt) {
      foregroundRunning = true;
      await run('Protecting your library index…', protectCatalog);
      foregroundRunning = false;
    }
    return;
  }
  foregroundRunning = true;
  await run('Moving your stored file safely. Keep this app open…', async () => {
    for (let pass = 0; pass < 8; pass++) {
      cancellationPoint();
      const count = await state.vault.run_jobs();
      await refresh();
      if (!count) break;
    }
    await protectCatalog();
    const failed = state.catalog.jobs.some(job => job.state === 'failed');
    message(failed ? 'A file move needs attention. Your previous copies have been retained; check account access before retrying.' : 'File move progress saved. kplr will continue pending work while this app is open.', failed ? 'warning' : '');
  });
  foregroundRunning = false;
}
setInterval(progressForegroundJobs, 5000);
let refreshingCatalog = false;
async function refreshCatalogWhenIdle() {
  if (developerMode || state.busy || refreshingCatalog || !state.vault || !navigator.onLine || document.hidden || document.querySelector('dialog[open]')) return;
  if (state.config?.kind === 'google-drive' && (!googleAuth || googleAuth.expiresAt <= Date.now())) return;
  refreshingCatalog = true;
  try { await refresh(); }
  catch { state.stale = true; updateSessionControls(); }
  finally { refreshingCatalog = false; }
}
setInterval(refreshCatalogWhenIdle, 60000);
document.addEventListener('visibilitychange', refreshCatalogWhenIdle);
window.addEventListener('online', refreshCatalogWhenIdle);

$('google-load').addEventListener('click', () => run('Loading Google authorization…', async () => {
  await loadGoogleIdentity(); googleReady = true;
  $('google-auth-state').textContent = 'Google sign-in loaded. Press Authorize to choose your account.';
}));
$('google-authorize').addEventListener('click', () => {
  const clientId = $('google-client-id').value.trim();
  if (state.config?.kind === 'google-drive' && !state.kitExported && !window.confirm('Reauthorization forgets the current Drive session. Save its recovery kit first. Continue?')) return;
  // Synchronous request preserves the user gesture required by Google popups.
  const authorization = authorizeGoogle(clientId);
  run('Waiting for Google authorization…', async () => {
    const auth = await authorization;
    if (driveCandidate?.drive_probe_pending()) message('The previous authorization has a possible leftover disposable probe. Its cleanup handle cannot carry across accounts; inspect only kplr test objects if cleanup is needed.', 'warning');
    if (state.config?.kind === 'google-drive') {
      state.vault?.free(); state.vault = null; state.catalog = null;
    }
    driveCandidate?.free(); driveCandidate = null;
    googleAuth = auth;
    clearTimeout(googleExpiryTimer);
    googleExpiryTimer = setTimeout(() => {
      googleAuth = null;
      $('google-auth-state').textContent = 'Authorization expired. Reauthorize, then open your recovery kit again. No writes were retried.';
      if (state.config?.kind === 'google-drive') { state.stale = true; message('Google authorization expired. Reconnect with your recovery kit before continuing.', 'warning'); }
      updateSessionControls();
    }, Math.max(0, auth.expiresAt - Date.now()));
    $('google-auth-state').textContent = `Authorized until approximately ${date(auth.expiresAt)}. This is not file-recovery evidence.`;
    render();
  });
});
$('google-plan-export').addEventListener('click', () => {
  if (state.draft?.kind !== 'google-drive') return;
  downloadBlob(JSON.stringify(exportConnection(state.draft), null, 2), 'kplr-drive-prepared-kit.json', 'application/json');
  drivePlanDownloaded = true;
});
function connectDrive() {
  const preparing = $('connect-method').value === 'google';
  const creating = preparing || $('connect-intent').value === 'finish';
  run(creating ? 'Preparing Google Drive library…' : 'Checking Google Drive connection…', async () => {
    if (!navigator.onLine || !state.runtime) throw new UserError('Connect to the network and wait for the file engine.');
    const clientId = preparing ? $('google-client-id').value.trim() : state.kit?.client_id;
    assertDriveAuthorization(googleAuth, clientId);
    if (!$('google-write-consent').checked) throw new UserError('Approve the disposable write-safety check before continuing.');
    let kit = preparing ? state.draft : state.kit;
    if (preparing && kit?.kind !== 'google-drive') {
      const drive = JSON.parse(await state.runtime.plan_drive_library(googleAuth.token));
      kit = validateDriveKit({format:1, kind:'google-drive', client_id:clientId, key:state.runtime.new_key(), drive});
      state.draft = kit; drivePlanDownloaded = false; $('google-plan-confirm').checked = false;
      $('google-plan').hidden = false;
      updateConnectionForm();
      message('Identity reserved. Download and confirm the prepared recovery kit before creating the library. No folder or catalog has been created.');
      return;
    }
    kit = validateDriveKit(kit);
    if (preparing && (kit.client_id !== clientId || !drivePlanDownloaded || !$('google-plan-confirm').checked)) throw new UserError('Save and confirm the prepared kit. Its OAuth client must match this authorization.');
    const identity = JSON.stringify(kit);
    if (driveCandidate && driveCandidateIdentity !== identity) {
      if (driveCandidate.drive_probe_pending()) throw new UserError('A previous connection has a pending disposable probe. Retry that same kit before switching, or lock and review the possible leftover in Drive.');
      driveCandidate.free(); driveCandidate = null;
    }
    if (!driveCandidate) {
      driveCandidate = state.runtime.Vault.from_drive(JSON.stringify(kit.drive), kit.key, googleAuth.token);
      driveCandidateIdentity = identity;
    }
    const candidate = driveCandidate;
    try {
      if (creating) await candidate.create_drive_folder();
      // Authenticate/decrypt an existing catalog BEFORE creating any qualification probe.
      let catalog = creating ? null : JSON.parse(await candidate.snapshot());
      try { await candidate.qualify_drive(); }
      catch (error) { throw new UserError(`Drive write-safety check did not complete successfully. Catalog writes remain disabled. ${errorText(error)}`); }
      if (creating) {
        try { await candidate.initialize(); }
        catch (error) { if (error?.name !== 'Conflict') throw error; }
        catalog = JSON.parse(await candidate.snapshot());
      }
      state.vault?.free(); state.vault = candidate; driveCandidate = null;
      state.config = driveViewConfig(kit); state.catalog = catalog; state.refreshed = Date.now(); state.stale = false;
      state.kitDownloaded = creating; state.kitExported = creating; $('kit-confirm').checked = creating;
      state.draft = null; $('google-plan').hidden = true; $('draft-kit').hidden = true;
      state.diagnostics = null; $('diagnostics-area').hidden = true; $('diagnostics-text').textContent = '';
      clearConnectionSecrets(); render(); location.hash = 'library';
      message('Drive library opened and the session write check passed. Single-copy storage; no independent catalog backup. Keep originals and your recovery kit.');
    } catch (error) {
      const pending = candidate.drive_probe_pending();
      throw new UserError(`${errorText(error)} ${pending ? 'A disposable probe may remain; retry this connection to attempt cleanup. Closing the page loses its cleanup handle.' : ''} ${creating ? 'Keep the prepared recovery kit; the dedicated library folder may already exist. Retry with the same plan, never discard its key.' : 'No existing file objects were intentionally changed by the check.'}`);
    }
  });
}

$('upload-form').addEventListener('submit', (event) => {
  event.preventDefault();
  const files = [...$('upload-files').files];
  const policy = { confidentiality: $('confidentiality').value, redundancy: $('redundancy').value, importance: Number($('importance').value), replaceable: $('replaceable').checked, placement: [...$('placement-options').querySelectorAll('input:checked')].map((input) => input.value) };
  let completed = 0;
  $('upload-error').hidden = true;
  run('Preparing selected files…', async () => {
    requireSession();
    if (!files.length) throw new UserError('Choose at least one file.');
    if (files.some((file) => file.size > MAX_FILE_BYTES)) throw new UserError('A selected file exceeds 32 MiB. Choose smaller files; none were uploaded.');
    const needed = policy.redundancy === 'resilient' ? 3 : 1;
    const candidates = state.config.providers.filter((provider) => !policy.placement.length || policy.placement.includes(provider.id));
    if ((policy.placement.length && policy.placement.length !== needed) || new Set(candidates.map((p) => p.failure_domain)).size < needed) {
      throw new UserError(`This policy needs ${needed} ${needed === 1 ? 'provider' : 'independent providers'}. Adjust placement or redundancy.`);
    }
    for (const file of files) {
      cancellationPoint();
      $('progress-label').textContent = `Uploading file ${completed + 1} of ${files.length}…`;
      const content = new Uint8Array(await file.arrayBuffer());
      try { await state.vault.upload(file.name, content, JSON.stringify(policy)); }
      finally { content.fill(0); }
      completed++;
      cancellationPoint();
    }
    await refresh();
    $('upload-files').value = '';
    $('upload-dialog').close();
    message(`${completed} ${completed === 1 ? 'file added' : 'files added'}. Keep the originals. Verify stored recovery and back up your catalog next.`);
  }, (text) => {
    $('upload-error').textContent = `${completed} of ${files.length} uploads confirmed. ${text} Refresh before retrying to avoid duplicates.`;
    $('upload-error').hidden = false;
  });
});

$('refresh').addEventListener('click', () => run('Refreshing remote catalog…', refresh));
$('lock').addEventListener('click', () => {
  if ((state.busy || (!state.kitExported && !bootstrap) || state.draft) && !window.confirm('Lock and forget this session? Save your recovery kit first. An in-progress remote operation may still complete; refresh after reconnecting.')) return;
  // Reload destroys the entire WASM instance, open file buffers and DOM credentials.
  state.locking = true;
  location.reload();
});
$('upload-open').addEventListener('click', openUpload);
$('search').addEventListener('input', renderLibrary);
function updateImportance() {
  const score = Number($('importance').value);
  $('importance-value').value = `${score} / 100`;
  $('replaceable-control').hidden = score >= 50;
  if (score >= 50) $('replaceable').checked = false;
  $('importance-effect').textContent = score >= 80 ? 'Highest priority: additional independent protection is recommended. The selected storage policy still determines actual protection.' : score >= 50 ? 'Protected preference: cannot be marked replaceable. Encryption and storage choices remain explicit.' : 'Lower priority: replaceability is optional. This never authorizes deleting your original.';
}
$('importance').addEventListener('input', updateImportance);
$('confidentiality').addEventListener('change', updatePolicy);
$('redundancy').addEventListener('change', updatePolicy);
$('kit-file').addEventListener('change', async () => {
  const file = $('kit-file').files[0];
  state.kit = null;
  $('connection-consent').checked = false;
  $('kit-preview').replaceChildren();
  updateConnectionForm();
  if (!file) return;
  try {
    if (file.size > 262144) throw new UserError('Choose a recovery kit smaller than 256 KiB.');
    let raw;
    try { raw = JSON.parse(await file.text()); } catch { throw new UserError('This is not a valid JSON recovery kit.'); }
    if ($('kit-file').files[0] !== file) return;
    const config = raw.kind === 'google-drive' ? validateDriveKit(raw) : validateConfig(raw);
    $('kit-preview').append(el('p', 'Review the destinations before sending any credentials:', 'warning-text'));
    if (config.kind === 'google-drive') {
      $('kit-preview').append(el('p', `Google Drive only · folder ${config.drive.folder_id} · fresh Google authorization required`, 'caption'));
      $('google-client-id').value = config.client_id;
    } else for (const provider of config.providers) {
      $('kit-preview').append(el('p', `${provider.label} · ${provider.endpoint}${provider.bucket ? ` · bucket ${provider.bucket}` : ''}`, 'caption'));
    }
    state.kit = config;
    updateConnectionForm();
  } catch (error) {
    $('kit-preview').append(el('p', errorText(error), 'warning-text'));
  }
  updateSessionControls();
});
$('connect-method').addEventListener('change', updateConnectionForm);
$('connect-intent').addEventListener('change', updateConnectionForm);
$('add-provider').addEventListener('click', () => { if (providerForms().length < 16) addProvider(); });
$('export-kit').addEventListener('click', () => {
  if (!state.config) return;
  downloadBlob(JSON.stringify(exportConnection(state.config), null, 2), 'kplr-recovery-kit.json', 'application/json');
  state.kitDownloaded = true;
  updateSessionControls();
  message('Recovery-kit download requested. It contains plaintext secrets. Confirm it saved, then keep it in an independent, trusted location.');
});
$('kit-confirm').addEventListener('change', () => {
  state.kitExported = $('kit-confirm').checked && state.kitDownloaded;
  updateSessionControls();
});
const draftKit = action('Download attempted recovery kit', () => {
  if (state.draft) downloadBlob(JSON.stringify(exportConnection(state.draft), null, 2), 'kplr-attempted-recovery-kit.json', 'application/json');
});
draftKit.id = 'draft-kit';
draftKit.hidden = true;
$('connect-form').append(draftKit, el('p', 'If creation fails after a request was sent, save the attempted kit before leaving. It contains plaintext secrets and may be needed to open a catalog whose creation could not be confirmed.', 'caption'));
$('run-jobs').addEventListener('click', () => run('Advancing due jobs by one checkpoint…', async () => {
  requireSession();
  const count = await state.vault.run_jobs();
  await refresh();
  message(`Pass finished: ${count} ${count === 1 ? 'job progressed' : 'jobs progressed'}. Inspect states; another pass may be needed.`);
}));
$('backup').addEventListener('click', () => run('Writing encrypted catalog recovery copy…', async () => { requireSession(); await state.vault.backup_catalog(); await refresh(); message('Catalog backup operation completed. Keep your recovery kit independently and retain your originals.'); }));
$('restore').addEventListener('click', () => {
  if (!window.confirm('Restore the primary catalog only if it is missing? The recovery copy may be older than your latest changes. An existing primary will never be overwritten.')) return;
  run('Restoring missing primary catalog…', async () => { requireSession(); await state.vault.restore_catalog(); await refresh(); message('Restore operation completed. Verify files and review the catalog’s age before relying on it.'); });
});
$('diagnostics').addEventListener('click', () => run('Preparing redacted diagnostics…', async () => {
  requireSession();
  state.diagnostics = JSON.stringify(JSON.parse(await state.vault.diagnostics()), null, 2);
  $('diagnostics-text').textContent = state.diagnostics;
  $('diagnostics-area').hidden = false;
}));
$('download-diagnostics').addEventListener('click', () => {
  if (state.diagnostics) downloadBlob(state.diagnostics, 'kplr-diagnostics.json', 'application/json');
});
document.querySelectorAll('dialog').forEach((dialog) => {
  dialog.querySelector('[data-close]')?.addEventListener('click', () => dialog.close());
  dialog.addEventListener('close', () => {
    if (dialogOpener?.isConnected) dialogOpener.focus();
    else $('main').focus({ preventScroll: true });
  });
});
window.addEventListener('hashchange', route);
function networkState() {
  $('offline').hidden = navigator.onLine;
  updateSessionControls();
  if (navigator.onLine && state.vault) message('Connection may be available again. Refresh to check your providers; no writes were retried automatically.');
}
window.addEventListener('online', networkState);
window.addEventListener('offline', networkState);
window.addEventListener('beforeunload', (event) => {
  if (!state.locking && (state.busy || state.draft || (state.config && !state.kitExported && !bootstrap))) { event.preventDefault(); event.returnValue = ''; }
});
window.addEventListener('beforeinstallprompt', (event) => { event.preventDefault(); state.install = event; $('install').hidden = false; });
$('install').addEventListener('click', async () => {
  if (!state.install) return;
  await state.install.prompt();
  state.install = null;
  $('install').hidden = true;
});
window.addEventListener('appinstalled', () => { $('install-status').textContent = 'kplr is installed. Only the application shell is cached, never your files or credentials.'; });

addProvider();
updateConnectionForm();
render();
route();
networkState();
try {
  const runtime = await import('./pkg/kplr_wasm.js');
  await runtime.default();
  state.runtime = runtime;
  if (!developerMode) {
    const configuration = await fetch('./public-config.json', {cache:'no-store'}).then(response => response.json());
    publicClientId = configuration.google_client_id || '';
    $('normal-setup').hidden = Boolean(publicClientId);
    if (publicClientId) {
      const remembered = await rememberedGoogle().catch(() => null);
      if (remembered?.clientId === publicClientId && remembered.connectedBefore && navigator.onLine) {
        $('normal-consent').checked = true; $('normal-forget').hidden = false;
        try {
          await loadGoogleIdentity(); googleReady = true;
          $('normal-google').textContent = 'Continue with Google';
          $('normal-auth-state').textContent = 'This device remembers your library. Continue with Google when you want to open it; no popup is opened automatically.';
        } catch { $('normal-auth-state').textContent = 'Google is unavailable. Try connecting again when you are online.'; }
      }
    }
  }
  updateSessionControls();
} catch { $('build-error').hidden = false; }
if ('serviceWorker' in navigator && window.isSecureContext) {
  watchForUpdates({
    canUpdate: () => !state.busy && !normalOpening && !state.draft && !(state.config && !state.kitExported && !bootstrap),
    available: activate => {
      applyUpdate = activate; $('update-notice').hidden = false;
      message('Update downloaded. kplr will update automatically when all open tabs finish their work.');
    },
    reload: safeUpdateReload,
    unavailable: () => { $('update-feedback').textContent = 'Another kplr tab is busy or has unsaved setup. The update will wait and retry automatically.'; },
  }).catch(() => {
    $('install-status').textContent = 'Offline shell caching is unavailable in this browser session. Online file operations can still work.';
  });
}
