/* ═══════════════════════════════════════════════════════════════════════
   OptiTech 26.12.3 — Core Frontend Bridge, Router, Modals & Icons
   ═══════════════════════════════════════════════════════════════════════ */

const ICONS = {
  home: '<path d="M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><polyline points="9 22 9 12 15 12 15 22"/>',
  sliders: '<line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/><line x1="1" y1="14" x2="7" y2="14"/><line x1="9" y1="8" x2="15" y2="8"/><line x1="17" y1="16" x2="23" y2="16"/>',
  palette: '<circle cx="13.5" cy="6.5" r=".5"/><circle cx="17.5" cy="10.5" r=".5"/><circle cx="8.5" cy="7.5" r=".5"/><circle cx="6.5" cy="12.5" r=".5"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.9 0 1.6-.7 1.6-1.6 0-.4-.2-.8-.4-1.1-.3-.3-.4-.7-.4-1.1 0-.9.7-1.6 1.6-1.6H16c3.3 0 6-2.7 6-6 0-4.9-4.5-8.6-10-8.6z"/>',
  sparkles: '<path d="M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9L12 3z"/><path d="M5 3v4"/><path d="M3 5h4"/><path d="M19 17v4"/><path d="M17 19h4"/>',
  zap: '<polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/>',
  grid: '<rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="14" y="14" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/>',
  tv: '<rect x="2" y="7" width="20" height="15" rx="2" ry="2"/><polyline points="17 2 12 7 7 2"/>',
  smartphone: '<rect x="5" y="2" width="14" height="20" rx="2" ry="2"/><line x1="12" y1="18" x2="12.01" y2="18"/>',
  package: '<path d="M16.5 9.4l-9-5.19"/><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><polyline points="3.27 6.96 12 12.01 20.73 6.96"/><line x1="12" y1="22.08" x2="12" y2="12"/>',
  usb: '<circle cx="10" cy="7" r="1"/><circle cx="4" cy="20" r="1"/><path d="M4.7 19.3L19 5"/><path d="M21 3l-3 1 2 2 1-3z"/><path d="M9.26 7.68L5 12l2 5"/><path d="M10 14l5 2 3.5-3.5"/><path d="M18 12l1-1 1 1-1 1-1-1z"/>',
  activity: '<polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>',
  wrench: '<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/>',
  clock: '<circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/>',
  search: '<circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/>',
  sun: '<circle cx="12" cy="12" r="5"/><line x1="12" y1="1" x2="12" y2="3"/><line x1="12" y1="21" x2="12" y2="23"/><line x1="4.22" y1="4.22" x2="5.64" y2="5.64"/><line x1="18.36" y1="18.36" x2="19.78" y2="19.78"/><line x1="1" y1="12" x2="3" y2="12"/><line x1="21" y1="12" x2="23" y2="12"/><line x1="4.22" y1="19.78" x2="5.64" y2="18.36"/><line x1="18.36" y1="5.64" x2="19.78" y2="4.22"/>',
  moon: '<path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/>',
  feather: '<path d="M20.24 12.24a6 6 0 0 0-8.49-8.49L5 10.5V19h8.5z"/><line x1="16" y1="8" x2="2" y2="22"/><line x1="17.5" y1="15" x2="9" y2="15"/>',
  refresh: '<polyline points="23 4 23 10 17 10"/><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"/>',
  x: '<line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/>',
  shield: '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>',
  drive: '<line x1="22" y1="12" x2="2" y2="12"/><path d="M5.45 5.11L2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/>',
  globe: '<circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/>',
  monitor: '<rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/>',
  file: '<path d="M13 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><polyline points="13 2 13 9 20 9"/>',
  wifi: '<path d="M5 12.55a11 11 0 0 1 14.08 0"/><path d="M1.42 9a16 16 0 0 1 21.16 0"/><path d="M8.53 16.11a6 6 0 0 1 6.95 0"/><line x1="12" y1="20" x2="12.01" y2="20"/>',
  info: '<circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/>',
  download: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/>',
  cpu: '<rect x="4" y="4" width="16" height="16" rx="2"/><rect x="9" y="9" width="6" height="6"/><line x1="9" y1="1" x2="9" y2="4"/><line x1="15" y1="1" x2="15" y2="4"/><line x1="9" y1="20" x2="9" y2="23"/><line x1="15" y1="20" x2="15" y2="23"/><line x1="20" y1="9" x2="23" y2="9"/><line x1="20" y1="14" x2="23" y2="14"/><line x1="1" y1="9" x2="4" y2="9"/><line x1="1" y1="14" x2="4" y2="14"/>',
  folder: '<path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/>',
  external: '<path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><polyline points="15 3 21 3 21 9"/><line x1="10" y1="14" x2="21" y2="3"/>',
  bluetooth: '<polyline points="6.5 6.5 17.5 17.5 12 23 12 1 17.5 6.5 6.5 17.5"/>',
  memory: '<rect x="2" y="6" width="20" height="12" rx="2"/><line x1="6" y1="10" x2="6" y2="14"/><line x1="10" y1="10" x2="10" y2="14"/><line x1="14" y1="10" x2="14" y2="14"/><line x1="18" y1="10" x2="18" y2="14"/><line x1="6" y1="18" x2="6" y2="21"/><line x1="18" y1="18" x2="18" y2="21"/>',
};

function ico(name) {
  return `<span class="ico"><svg viewBox="0 0 24 24">${ICONS[name] || ICONS.info}</svg></span>`;
}

function hydrateIcons(root = document) {
  root.querySelectorAll('[data-ico]').forEach((el) => {
    const k = el.getAttribute('data-ico');
    el.innerHTML = `<svg viewBox="0 0 24 24">${ICONS[k] || ICONS.info}</svg>`;
  });
}

function esc(s) {
  return String(s ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

// ─── Bridge IPC Rust <-> WebView2 ───
let _rpcSeq = 1;
const _rpcPending = new Map();
const _jobResolvers = new Map();

window.__optitechRecv = function (msg) {
  if (!msg) return;
  if (msg.type === 'rpc') {
    const p = _rpcPending.get(msg.id);
    if (!p) return;
    _rpcPending.delete(msg.id);
    if (msg.ok) p.resolve(msg.data);
    else p.reject(new Error(msg.error || 'Erreur inconnue'));
    return;
  }
  if (msg.type === 'job_event') {
    handleJobEvent(msg.job_id, msg.event);
    return;
  }
  if (msg.type === 'job_done') {
    handleJobDone(msg);
  }
};

function api(cmd, payload = {}) {
  // Toute commande qui n'est pas une simple lecture peut changer l'état : les réponses mémorisées sont oubliées.
  if (!READ_CMDS.has(cmd)) dropApiCache();
  const id = _rpcSeq++;
  return new Promise((resolve, reject) => {
    _rpcPending.set(id, { resolve, reject });
    window.ipc.postMessage(JSON.stringify({ id, cmd, payload }));
  });
}

// ─── Cache des lectures ───
// Revenir sur une page déjà ouverte est instantané ; deux demandes simultanées partagent la même réponse.
const READ_CMDS = new Set([
  'boot_info', 'home_data', 'live_meters', 'tweaks_list', 'profile_preview', 'personalize_data',
  'clean_catalog', 'startup_list', 'apps_data', 'usb_data', 'diagnostic_data', 'tools_data',
  'history_data', 'tv_state', 'phone_state', 'usb_win_catalog', 'job_cancel', 'update_check',
  'open_url', 'open_path', 'reveal_path', 'pick_file', 'pick_save', 'pick_folder',
]);
const _apiCache = new Map();

function cachedApi(cmd, payload = {}, ttlMs = 30000) {
  const key = cmd + ':' + JSON.stringify(payload);
  const hit = _apiCache.get(key);
  if (hit && performance.now() - hit.at < ttlMs) return hit.promise;
  const promise = api(cmd, payload);
  const entry = { at: performance.now(), promise };
  _apiCache.set(key, entry);
  promise.catch(() => {
    if (_apiCache.get(key) === entry) _apiCache.delete(key);
  });
  return promise;
}

function dropApiCache() {
  _apiCache.clear();
}

// Données d'une page : servies depuis le cache, sauf après F5 / Actualiser où Rust relit aussi ses propres caches.
function pageData(cmd, payload = {}, ttlMs = 30000) {
  if (!App.refresh) return cachedApi(cmd, payload, ttlMs);
  const key = cmd + ':' + JSON.stringify(payload);
  const promise = api(cmd, { ...payload, refresh: true });
  _apiCache.set(key, { at: performance.now(), promise });
  return promise;
}

// ─── Squelette de chargement (remplace le spinner plein écran) ───
function skeleton(text = '', variant = 'cards') {
  const cards = variant === 'list'
    ? `<div class="skel-list">${'<div class="skel skel-row"></div>'.repeat(6)}</div>`
    : `<div class="skel-grid">${'<div class="skel skel-card"></div>'.repeat(3)}</div>
       <div class="skel skel-block"></div>`;
  return `<div class="skel-page" aria-busy="true">
    <div class="skel skel-title"></div>
    <div class="skel skel-sub"></div>
    ${cards}
    ${text ? `<p class="skel-text">${esc(text)}</p>` : ''}
  </div>`;
}

// ─── État global ───
const App = {
  boot: null,
  page: 'home',
  subTab: 0,
  isDark: true,
  lightweight: false,
  palette: null,
  tweaksCache: [],
  cpuSeries: Array(24).fill(0),
  ramSeries: Array(24).fill(0),
  metersSeeded: false,
  navSeq: 0,
  meterTimer: null,
  activeJobId: null,
  tvSession: null,
  phoneSession: null,
  pages: {},
};

function applyPalette(pal) {
  if (!pal) return;
  App.palette = pal;
  const r = document.documentElement.style;
  r.setProperty('--accent', pal.accent);
  r.setProperty('--accent2', pal.secondary);
  r.setProperty('--glow-a', pal.glow_a);
  r.setProperty('--glow-b', pal.glow_b);
  r.setProperty('--glow-c', pal.glow_c);
  r.setProperty('--glow-d', pal.glow_d);
  r.setProperty('--tint-base', pal.tint_base);
  const wp = document.getElementById('bg-wallpaper');
  if (pal.backdrop_data_uri && !App.lightweight) {
    wp.style.backgroundImage = `url(${pal.backdrop_data_uri})`;
    wp.classList.add('has-img');
  } else {
    wp.style.backgroundImage = '';
    wp.classList.remove('has-img');
  }
}

function applyThemeAttrs() {
  document.documentElement.setAttribute('data-theme', App.isDark ? 'dark' : 'light');
  document.documentElement.setAttribute('data-lightweight', App.lightweight ? '1' : '0');
  const btn = document.getElementById('btn-theme');
  if (btn) btn.innerHTML = ico(App.isDark ? 'sun' : 'moon');
}

function showExplorerBanner() {
  document.getElementById('explorer-banner').classList.remove('hidden');
}

// ─── Toast ───
let _toastTimer = null;
function toast(msg, level = 'ok') {
  const el = document.getElementById('toast');
  el.textContent = msg;
  el.className = `toast glass-modal ${level}`;
  clearTimeout(_toastTimer);
  _toastTimer = setTimeout(() => el.classList.add('hidden'), 4200);
}

// ─── Confirm Modal ───
function confirmModal({ title, body, okLabel = 'Confirmer', danger = false, typeWord = null }) {
  return new Promise((resolve) => {
    const bd = document.getElementById('modal-confirm');
    const okBtn = document.getElementById('confirm-ok');
    const cancelBtn = document.getElementById('confirm-cancel');
    const wrap = document.getElementById('confirm-type-wrap');
    const inp = document.getElementById('confirm-type-input');
    const lbl = document.getElementById('confirm-type-label');

    document.getElementById('confirm-title').textContent = title;
    document.getElementById('confirm-body').textContent = body;
    okBtn.textContent = okLabel;
    okBtn.className = `btn ${danger ? 'btn-danger' : 'btn-primary'}`;

    if (typeWord) {
      wrap.classList.remove('hidden');
      lbl.textContent = `Tapez « ${typeWord} » pour confirmer :`;
      inp.value = '';
      okBtn.disabled = true;
      inp.oninput = () => {
        okBtn.disabled = inp.value.trim().toUpperCase() !== typeWord.toUpperCase();
      };
      setTimeout(() => inp.focus(), 50);
    } else {
      wrap.classList.add('hidden');
      okBtn.disabled = false;
    }

    const done = (v) => {
      bd.classList.add('hidden');
      okBtn.onclick = null;
      cancelBtn.onclick = null;
      resolve(v);
    };
    okBtn.onclick = () => done(true);
    cancelBtn.onclick = () => done(false);
    bd.classList.remove('hidden');
  });
}

// ─── Job Modal & Real-time Streaming ───
function openJobModal(title) {
  document.getElementById('job-title').textContent = title;
  document.getElementById('job-status').textContent = 'Démarrage…';
  document.getElementById('job-detail').textContent = '';
  document.getElementById('job-pct').textContent = '0 %';
  document.getElementById('job-log').textContent = '';
  document.getElementById('job-summary').textContent = '';
  const bar = document.getElementById('job-bar');
  bar.classList.remove('indeterminate');
  bar.style.width = '0%';
  const badge = document.getElementById('job-badge');
  badge.className = 'badge badge-info';
  badge.textContent = 'En cours';
  document.getElementById('job-cancel').classList.remove('hidden');
  document.getElementById('job-cancel').disabled = false;
  document.getElementById('job-close').classList.add('hidden');
  document.getElementById('modal-job').classList.remove('hidden');
}

const _earlyJobDone = new Map();
const _earlyJobEvents = new Map();

function applyJobEvent(ev) {
  const bar = document.getElementById('job-bar');
  if (ev.kind === 'status') {
    document.getElementById('job-status').textContent = ev.text;
  } else if (ev.kind === 'detail') {
    document.getElementById('job-detail').textContent = ev.text;
  } else if (ev.kind === 'progress') {
    if (ev.pct < 0) {
      bar.classList.add('indeterminate');
      document.getElementById('job-pct').textContent = '…';
    } else {
      bar.classList.remove('indeterminate');
      const clamped = Math.max(0, Math.min(100, ev.pct));
      bar.style.width = `${clamped}%`;
      document.getElementById('job-pct').textContent = `${Math.round(clamped)} %`;
    }
  } else if (ev.kind === 'log') {
    const log = document.getElementById('job-log');
    log.textContent += (log.textContent ? '\n' : '') + ev.line;
    log.scrollTop = log.scrollHeight;
  }
}

function handleJobEvent(jobId, ev) {
  if (jobId !== App.activeJobId) {
    const q = _earlyJobEvents.get(jobId) || [];
    q.push(ev);
    _earlyJobEvents.set(jobId, q);
    return;
  }
  applyJobEvent(ev);
}

function renderJobDoneUi(msg) {
  const bar = document.getElementById('job-bar');
  const badge = document.getElementById('job-badge');
  bar.classList.remove('indeterminate');
  if (msg.ok) {
    bar.style.width = '100%';
    document.getElementById('job-pct').textContent = '100 %';
    badge.className = 'badge badge-ok';
    badge.textContent = 'Terminé';
    document.getElementById('job-status').textContent = 'Opération terminée';
    document.getElementById('job-summary').textContent = msg.summary || 'Terminé.';
  } else {
    badge.className = 'badge badge-bad';
    badge.textContent = 'Échec';
    document.getElementById('job-status').textContent = 'Interrompu ou en erreur';
    document.getElementById('job-summary').textContent = msg.error || 'Une erreur est survenue.';
    const log = document.getElementById('job-log');
    log.textContent += (log.textContent ? '\n' : '') + 'ERREUR : ' + (msg.error || '');
  }
  document.getElementById('job-cancel').classList.add('hidden');
  document.getElementById('job-close').classList.remove('hidden');
}

function handleJobDone(msg) {
  dropApiCache();
  const entry = _jobResolvers.get(msg.job_id);
  if (entry) {
    renderJobDoneUi(msg);
    _jobResolvers.delete(msg.job_id);
    entry.finish(msg);
  } else if (msg.job_id === 0) {
    renderJobDoneUi(msg);
  } else {
    _earlyJobDone.set(msg.job_id, msg);
  }
}

async function runJob(title, cmd, payload = {}) {
  App.activeJobId = null;
  openJobModal(title);
  try {
    const started = await api(cmd, payload);
    if (!started || !started.job_id) {
      document.getElementById('modal-job').classList.add('hidden');
      return { ok: true, result: started };
    }
    const jid = started.job_id;
    App.activeJobId = jid;
    const queued = _earlyJobEvents.get(jid);
    if (queued) {
      _earlyJobEvents.delete(jid);
      queued.forEach(applyJobEvent);
    }
    return await new Promise((resolve) => {
      const finish = (msg) => {
        document.getElementById('job-close').onclick = () => {
          document.getElementById('modal-job').classList.add('hidden');
          resolve(msg);
        };
      };
      const early = _earlyJobDone.get(jid);
      if (early) {
        _earlyJobDone.delete(jid);
        renderJobDoneUi(early);
        finish(early);
        return;
      }
      _jobResolvers.set(jid, { finish });
      document.getElementById('job-cancel').onclick = () => {
        document.getElementById('job-cancel').disabled = true;
        api('job_cancel', { job_id: jid });
      };
    });
  } catch (e) {
    handleJobDone({ job_id: 0, ok: false, error: e.message });
    return await new Promise((resolve) => {
      document.getElementById('job-close').onclick = () => {
        document.getElementById('modal-job').classList.add('hidden');
        resolve({ ok: false, error: e.message });
      };
    });
  }
}

// ─── Profile Plan Modal ───
async function openProfilePlan(profileKey) {
  try {
    const data = await api('profile_preview', { profile: profileKey });
    const bd = document.getElementById('modal-plan');
    const list = document.getElementById('plan-modal-list');
    const todo = data.items.filter((t) => !t.is_applied);
    document.getElementById('plan-modal-title').textContent = `Profil « ${data.name} »`;
    document.getElementById('plan-modal-sub').textContent =
      `${todo.length} réglage(s) à appliquer sur ${data.items.length} recommandés. Tous sont 100 % réversibles.`;
    document.getElementById('plan-modal-restore').disabled = !App.boot?.is_admin;
    document.getElementById('plan-modal-restore').checked = !!App.boot?.is_admin;

    list.innerHTML = data.items
      .map((t) => {
        const disabled = t.is_applied || !t.can_toggle;
        const checked = !t.is_applied && t.can_toggle;
        return `<label class="item-row" style="cursor:${disabled ? 'default' : 'pointer'}">
          <input type="checkbox" class="plan-chk" data-id="${esc(t.id)}" ${checked ? 'checked' : ''} ${disabled ? 'disabled' : ''} />
          <div class="item-main">
            <div class="item-title">
              <span>${esc(t.title)}</span>
              ${t.is_applied ? '<span class="badge badge-ok">Déjà appliqué</span>' : ''}
              ${!t.can_toggle ? '<span class="badge badge-warn">Admin</span>' : ''}
            </div>
            <div class="item-desc">${esc(t.desc)}</div>
          </div>
        </label>`;
      })
      .join('');

    const close = () => bd.classList.add('hidden');
    document.getElementById('plan-modal-close').onclick = close;
    document.getElementById('plan-modal-cancel').onclick = close;
    document.getElementById('plan-modal-go').onclick = async () => {
      const ids = Array.from(list.querySelectorAll('.plan-chk:checked')).map((c) => c.dataset.id);
      if (ids.length === 0) {
        toast('Aucun réglage sélectionné.', 'warn');
        return;
      }
      const rp = document.getElementById('plan-modal-restore').checked;
      close();
      const res = await runJob(`Profil : ${data.name}`, 'tweaks_apply_batch', {
        title: `Profil : ${data.name}`,
        ids,
        restore_point: rp,
      });
      if (res.ok && res.result?.needs_explorer) showExplorerBanner();
      if (App.page === 'optimize' || App.page === 'home') navigate(App.page);
    };
    bd.classList.remove('hidden');
  } catch (e) {
    toast(e.message, 'bad');
  }
}

// ─── Palette de commandes (Ctrl+K) ───
const NAV_PAGES = [
  { id: 'home', label: 'Accueil', sub: 'Score de santé, CPU/RAM, aperçu du PC' },
  { id: 'optimize', label: 'Optimiser', sub: 'Profils et 81 réglages Windows réversibles' },
  { id: 'personalize', label: 'Personnalisation', sub: 'Liquid Glass, productivité, PowerToys, Windhawk, Flyoobe' },
  { id: 'clean', label: 'Nettoyer', sub: 'Caches, espace disque, automatisation, doublons SHA-256' },
  { id: 'startup', label: 'Démarrage', sub: 'Programmes lancés à l’ouverture de session' },
  { id: 'apps', label: 'Applications', sub: 'Retirer préinstallées, installer, mettre à jour, recherche winget' },
  { id: 'tv', label: 'Téléviseur', sub: 'Optimiser Android TV / Google TV / Shield en Wi-Fi ou USB' },
  { id: 'phone', label: 'Téléphone', sub: 'Débloat UAD-NG, Shizuku, Canta, scrcpy, DNS privé' },
  { id: 'reinstall', label: 'Réinstaller', sub: 'Exporter ou importer le profil complet de ce PC' },
  { id: 'usb', label: 'USB et ISO', sub: 'Clé bootable, ISO perso, Ventoy, Windows ESD, SHA-256, Hop' },
  { id: 'diagnostic', label: 'Diagnostic', sub: 'Avant/Après, RAM, batteries sans fil, réseau, crashs, SSD' },
  { id: 'tools', label: 'Outils', sub: 'DISM/SFC, DNS, Win11, plans d’alimentation, mises à jour' },
  { id: 'history', label: 'Historique', sub: 'Journal complet et bouton Tout annuler' },
];

function openPalette() {
  const bd = document.getElementById('modal-palette');
  const inp = document.getElementById('palette-input');
  bd.classList.remove('hidden');
  inp.value = '';
  renderPalette('');
  setTimeout(() => inp.focus(), 30);
}

function renderPalette(q) {
  const query = q.trim().toLowerCase();
  const res = [];
  for (const p of NAV_PAGES) {
    if (!query || p.label.toLowerCase().includes(query) || p.sub.toLowerCase().includes(query)) {
      res.push({ kind: 'Page', title: p.label, sub: p.sub, go: () => navigate(p.id) });
    }
  }
  for (const t of App.tweaksCache) {
    if (query && (t.title.toLowerCase().includes(query) || t.desc.toLowerCase().includes(query))) {
      res.push({
        kind: t.cat,
        title: t.title,
        sub: t.is_applied ? 'Appliqué' : 'Non appliqué',
        go: () => navigate('optimize', 0, t.title),
      });
    }
  }
  const box = document.getElementById('palette-results');
  box.innerHTML = res
    .slice(0, 14)
    .map(
      (item, idx) => `<div class="palette-item ${idx === 0 ? 'selected' : ''}" data-idx="${idx}">
        <div>
          <div style="font-weight:600">${esc(item.title)}</div>
          <div class="muted small">${esc(item.sub)}</div>
        </div>
        <span class="badge badge-neutral">${esc(item.kind)}</span>
      </div>`
    )
    .join('');
  box.querySelectorAll('.palette-item').forEach((el) => {
    el.onclick = () => {
      document.getElementById('modal-palette').classList.add('hidden');
      res[Number(el.dataset.idx)].go();
    };
  });
}

// ─── Routeur ───
async function navigate(page, subTab = 0, searchHint = '', opts = {}) {
  const seq = ++App.navSeq;
  App.page = page;
  App.subTab = subTab;
  App.refresh = !!opts.refresh;
  document.querySelectorAll('.nav-item').forEach((b) => {
    b.classList.toggle('active', b.dataset.page === page);
  });
  if (App.meterTimer) {
    clearInterval(App.meterTimer);
    App.meterTimer = null;
  }
  const pageRoot = document.getElementById('page-root');
  pageRoot.scrollTop = 0;
  const mount = document.createElement('div');
  mount.className = 'page-mount';
  pageRoot.replaceChildren(mount);
  const renderer = App.pages[page];
  if (renderer) {
    try {
      await renderer(mount, subTab, searchHint);
    } catch (e) {
      if (mount.isConnected && seq === App.navSeq) {
        mount.innerHTML = `<div class="glass-card"><h3>Erreur de chargement</h3><p class="muted">${esc(e.message || e)}</p></div>`;
      }
      return;
    }
    if (mount.isConnected && seq === App.navSeq) {
      hydrateIcons(mount);
    }
  }
}

// ─── Harness captures d'écran (--screenshot) ───
window.__shot = async function (action, tab = 0, stepIdx = -1) {
  try {
    // Ferme toute modale précédente
    ['modal-palette', 'modal-plan', 'modal-confirm', 'modal-job'].forEach((id) =>
      document.getElementById(id).classList.add('hidden')
    );
    document.getElementById('toast').classList.add('hidden');

    if (action === 'palette') {
      openPalette();
    } else if (action === 'plan_oldpc') {
      await openProfilePlan('oldpc');
    } else if (action === 'demo_job_running') {
      openJobModal('Optimisation du PC');
      applyJobEvent({ kind: 'status', text: 'Application des réglages système…' });
      document.getElementById('job-bar').style.width = '58%';
      document.getElementById('job-pct').textContent = '58 %';
      document.getElementById('job-detail').textContent = '4 sur 7';
      document.getElementById('job-log').textContent =
        '› Création d\'un point de restauration\nPoint de restauration créé.\n› Réduire la télémétrie au minimum\n› Masquer Copilot\n› Retirer Bing de la recherche Windows';
    } else if (action === 'demo_job_ok') {
      openJobModal('Contrôle d\'une tâche');
      document.getElementById('job-log').textContent = '› Étape de contrôle\nLigne de journal';
      handleJobDone({ job_id: 0, ok: true, summary: 'Tâche terminée sans erreur.' });
    } else if (action === 'demo_job_fail') {
      openJobModal('Contrôle d\'un échec');
      document.getElementById('job-log').textContent = '› Étape de contrôle';
      handleJobDone({ job_id: 0, ok: false, error: 'Erreur simulée pour le contrôle.' });
    } else if (action === 'demo_confirm') {
      confirmModal({
        title: 'Effacer SanDisk Ultra ?',
        body: 'Tout le contenu de ce périphérique de 28,6 Go sera définitivement effacé.',
        okLabel: 'Effacer et créer la clé',
        danger: true,
        typeWord: 'EFFACER',
      });
    } else if (action === 'demo_toast') {
      toast('Appliqué : exemple de message.', 'ok');
    } else {
      await navigate(action, tab);
    }
  } finally {
    if (stepIdx >= 0) {
      requestAnimationFrame(() =>
        requestAnimationFrame(() =>
          setTimeout(() => window.ipc.postMessage(`__SHOT_READY__:${stepIdx}`), 180)
        )
      );
    }
  }
};

function applyAdminBadge(isAdmin) {
  const badge = document.getElementById('admin-badge');
  if (isAdmin) {
    badge.className = 'badge badge-ok';
    badge.textContent = 'Administrateur';
    document.getElementById('btn-elevate').classList.add('hidden');
  } else {
    badge.className = 'badge badge-warn';
    badge.textContent = 'Mode limité';
    document.getElementById('btn-elevate').classList.remove('hidden');
  }
}

// ─── Initialisation au démarrage ───
window.addEventListener('DOMContentLoaded', async () => {
  hydrateIcons();

  // L'état injecté par Rust à la création de la page permet de peindre tout de suite
  // le bon thème, la bonne palette et le bon badge, sans attendre un aller-retour IPC.
  const pre = window.__OPTITECH_BOOT || {};
  const homeArgs = { fast: !!pre.screenshotMode };
  const bootP = api('boot_info');
  cachedApi('home_data', homeArgs, 15000).catch(() => {});
  if (typeof pre.dark === 'boolean') {
    App.isDark = pre.dark;
    App.lightweight = !!pre.lightweight;
    applyThemeAttrs();
    if (pre.palette) applyPalette(pre.palette);
    applyAdminBadge(!!pre.admin);
    if (pre.version) document.getElementById('brand-version').textContent = `v${pre.version}`;
  }

  document.querySelectorAll('.nav-item').forEach((btn) => {
    btn.onclick = () => navigate(btn.dataset.page);
  });
  document.getElementById('btn-palette').onclick = openPalette;
  document.getElementById('palette-input').oninput = (e) => renderPalette(e.target.value);
  document.getElementById('modal-palette').onclick = (e) => {
    if (e.target.id === 'modal-palette') e.target.classList.add('hidden');
  };

  document.getElementById('btn-theme').onclick = async () => {
    const res = await api('set_theme', { dark: !App.isDark });
    App.isDark = res.is_dark;
    applyThemeAttrs();
    applyPalette(res.palette);
    if (App.page === 'personalize') navigate('personalize', App.subTab);
  };

  document.getElementById('btn-lightweight').onclick = async () => {
    const res = await api('set_lightweight', { lightweight: !App.lightweight });
    App.lightweight = res.lightweight;
    applyThemeAttrs();
    applyPalette(res.palette);
    toast(App.lightweight ? 'Mode léger activé (flous désactivés).' : 'Mode Apple Liquid Glass activé.');
  };

  document.getElementById('btn-refresh').onclick = () => {
    dropApiCache();
    navigate(App.page, App.subTab, '', { refresh: true });
    toast('Actualisé.');
  };

  document.getElementById('btn-elevate').onclick = async () => {
    try {
      await api('relaunch_admin');
    } catch (e) {
      toast(e.message, 'bad');
    }
  };

  document.getElementById('btn-banner-explorer').onclick = async () => {
    await api('restart_explorer');
    document.getElementById('explorer-banner').classList.add('hidden');
    toast('Explorateur redémarré.');
  };
  document.getElementById('btn-banner-close').onclick = () => {
    document.getElementById('explorer-banner').classList.add('hidden');
  };

  window.addEventListener('keydown', (e) => {
    if (e.ctrlKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      openPalette();
    } else if (e.ctrlKey && e.key.toLowerCase() === 't') {
      e.preventDefault();
      document.getElementById('btn-theme').click();
    } else if (e.key === 'F5') {
      e.preventDefault();
      dropApiCache();
      navigate(App.page, App.subTab, '', { refresh: true });
    } else if (e.key === 'Escape') {
      document.getElementById('modal-palette').classList.add('hidden');
    }
  });

  try {
    const boot = await bootP;
    App.boot = boot;
    App.isDark = boot.is_dark;
    App.lightweight = boot.lightweight;
    document.getElementById('brand-version').textContent = `v${boot.version}`;
    applyAdminBadge(boot.is_admin);
    applyThemeAttrs();
    applyPalette(boot.palette);

    await navigate('home');

    // Catalogue de réglages (palette Ctrl+K et page Optimiser), chargé une fois l'accueil affiché.
    cachedApi('tweaks_list', {}, 60000)
      .then((d) => {
        App.tweaksCache = d.tweaks || [];
      })
      .catch(() => {});

    if (window.__OPTITECH_BOOT?.afterUpdate) {
      toast(`OptiTech est à jour : version ${boot.version}.`);
    }

    // Recherche silencieuse de mise à jour (hors captures d'écran)
    if (!window.__OPTITECH_BOOT?.screenshotMode) {
      api('update_check', { force: false })
        .then((u) => {
          if (u && u.available && u.info) {
            const pill = document.getElementById('update-pill');
            document.getElementById('update-pill-text').textContent = `OptiTech ${u.info.version_text} dispo`;
            pill.classList.remove('hidden');
            pill.onclick = () => navigate('tools');
          }
        })
        .catch(() => {});
    }

    // Signale au backend Rust (notamment --screenshot) que le premier rendu est prêt.
    window.ipc.postMessage('__READY__');
  } catch (e) {
    document.getElementById('page-root').innerHTML = `<div class="glass-card"><h3>Erreur d'initialisation</h3><p class="muted">${esc(e.message)}</p></div>`;
  }
});
