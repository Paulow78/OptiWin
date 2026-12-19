/* ═══════════════════════════════════════════════════════════════════════
   OptiTech 26.12.3 — Pages 1–6 : Accueil, Optimiser, Personnalisation,
   Nettoyer, Démarrage, Applications
   ═══════════════════════════════════════════════════════════════════════ */

function renderSparklineSvg(values, colorVar) {
  const max = 100;
  const w = 240, h = 46;
  const pts = values.map((v, i) => {
    const x = (i / Math.max(1, values.length - 1)) * w;
    const y = h - 3 - (Math.max(0, Math.min(max, v)) / max) * (h - 8);
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });
  const area = `0,${h} ${pts.join(' ')} ${w},${h}`;
  const gid = 'spark' + colorVar.replace(/[^a-z0-9]/gi, '');
  return `<svg class="sparkline" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">
    <defs>
      <linearGradient id="${gid}" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" style="stop-color:var(${colorVar});stop-opacity:0.30" />
        <stop offset="100%" style="stop-color:var(${colorVar});stop-opacity:0" />
      </linearGradient>
    </defs>
    <polygon points="${area}" style="fill:url(#${gid})" />
    <polyline points="${pts.join(' ')}" style="fill:none;stroke:var(${colorVar});stroke-width:2;stroke-linejoin:round;stroke-linecap:round" vector-effect="non-scaling-stroke" />
  </svg>`;
}

function renderTweakRow(t) {
  const riskBadge = t.risk === 'Safe' ? 'badge-ok' : t.risk === 'Moderate' ? 'badge-warn' : 'badge-bad';
  return `<div class="item-row" data-tweak-row="${esc(t.id)}">
    <div class="item-main">
      <div class="item-title">
        <span>${esc(t.title)}</span>
        <span class="badge ${riskBadge}">${esc(t.risk_label)}</span>
        ${t.effect_label ? `<span class="badge badge-neutral">${esc(t.effect_label)}</span>` : ''}
        ${t.needs_admin && !t.can_toggle ? '<span class="badge badge-warn">Admin requis</span>' : ''}
        ${t.blocked ? '<span class="badge badge-bad">Protégé Windows</span>' : ''}
      </div>
      <div class="item-desc">${esc(t.desc)}</div>
      ${t.warning ? `<div class="small" style="color:var(--warn);margin-top:3px">⚠ ${esc(t.warning)}</div>` : ''}
    </div>
    <div class="row-actions">
      ${t.settings_uri && t.blocked ? `<button class="btn btn-sm btn-ghost" data-open-uri="${esc(t.settings_uri)}">Paramètres</button>` : ''}
      <label class="switch" title="${esc(t.details)}">
        <input type="checkbox" class="tweak-sw" data-id="${esc(t.id)}" ${t.is_applied ? 'checked' : ''} ${t.can_toggle ? '' : 'disabled'} />
        <span class="switch-slider"></span>
      </label>
    </div>
  </div>`;
}

function wireTweakSwitches(root, onToggled) {
  root.querySelectorAll('.tweak-sw').forEach((sw) => {
    sw.onchange = async () => {
      const id = sw.dataset.id;
      const enable = sw.checked;
      sw.disabled = true;
      try {
        const res = await api('tweak_toggle', { id, enable });
        if (res.needs_explorer) showExplorerBanner();
        toast(`${enable ? 'Appliqué' : 'Annulé'} : ${res.tweak.title}`);
        if (onToggled) onToggled(res.tweak);
      } catch (e) {
        sw.checked = !enable;
        toast(e.message, 'bad');
      } finally {
        sw.disabled = false;
      }
    };
  });
  root.querySelectorAll('[data-open-uri]').forEach((btn) => {
    btn.onclick = () => api('open_url', { url: btn.dataset.openUri });
  });
}

// ─────────────────────────── 1. ACCUEIL ───────────────────────────
App.pages.home = async function (root) {
  root.innerHTML = skeleton('Analyse rapide du PC…');
  const data = await pageData('home_data', { fast: !!window.__OPTITECH_BOOT?.screenshotMode }, 15000);
  const h = data.health;
  const s = data.sys;
  const circ = 2 * Math.PI * 56;
  const dashOffset = circ * (1 - h.score / 100);
  const healthKnown = s.disk_health && s.disk_health !== 'Inconnue';
  const profileDone = data.recommended_missing === 0;
  const insightLabel = (lvl) => (lvl === 'bad' ? 'Important' : lvl === 'warn' ? 'À voir' : lvl === 'ok' ? 'OK' : 'Info');

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Tableau de bord</h1>
        <p class="page-sub">${esc(s.machine)} · ${esc(s.os_name)} ${esc(s.os_version)} · build ${s.build}.${s.ubr}</p>
      </div>
      <div class="row-actions">
        <button class="btn" id="home-btn-clean">${ico('sparkles')} Nettoyer</button>
      </div>
    </div>

    <div class="stack">
      <div class="glass-card hero-card">
        <div class="ring-wrap">
          <svg viewBox="0 0 132 132">
            <defs>
              <linearGradient id="ringGrad" x1="0%" y1="0%" x2="100%" y2="100%">
                <stop offset="0%" style="stop-color:var(--accent)" />
                <stop offset="100%" style="stop-color:var(--accent2)" />
              </linearGradient>
            </defs>
            <circle class="ring-track" cx="66" cy="66" r="56"></circle>
            <circle class="ring-val" cx="66" cy="66" r="56" stroke-dasharray="${circ.toFixed(1)}" stroke-dashoffset="${dashOffset.toFixed(1)}"></circle>
          </svg>
          <div class="ring-center">
            <div class="ring-num">${h.score}</div>
            <div class="ring-lbl">sur 100</div>
          </div>
        </div>
        <div class="hero-main">
          <span class="badge badge-accent">${ico('shield')} Profil conseillé : ${esc(data.recommended_name)}</span>
          <h2 class="hero-title">${esc(h.verdict)}</h2>
          <p class="hero-reason">${esc(data.recommended_reason)}</p>
          <div class="chip-row">
            <span class="badge ${profileDone ? 'badge-ok' : 'badge-neutral'}">${profileDone ? 'Profil entièrement appliqué' : `${data.recommended_missing} réglages conseillés restants`}</span>
            <span class="badge badge-neutral">${data.startup_on} au démarrage</span>
            <span class="badge badge-neutral">${data.backups_count} sauvegardes</span>
            ${data.weekly_active ? '<span class="badge badge-ok">Entretien auto actif</span>' : ''}
          </div>
        </div>
        <div class="hero-actions">
          <button class="btn btn-primary" id="home-btn-profile">${ico('sliders')} ${profileDone ? 'Revoir le profil' : 'Appliquer le profil'}</button>
          <button class="btn" id="home-btn-optimize">${ico('grid')} Tous les réglages</button>
        </div>
      </div>

      <div class="grid-3">
        <div class="glass-card meter-card">
          <div class="meter-head">
            <span>${ico('cpu')} Processeur</span>
            <span class="meter-val" id="m-cpu-val">— %</span>
          </div>
          <div id="m-cpu-spark">${renderSparklineSvg(App.cpuSeries, '--accent')}</div>
          <div class="meter-foot truncate" title="${esc(s.cpu)}">${esc(s.cpu)}</div>
        </div>
        <div class="glass-card meter-card">
          <div class="meter-head">
            <span>${ico('memory')} Mémoire vive</span>
            <span class="meter-val" id="m-ram-val">${data.ram_pct} %</span>
          </div>
          <div id="m-ram-spark">${renderSparklineSvg(App.ramSeries, '--accent2')}</div>
          <div class="meter-foot" id="m-ram-sub">${esc(data.ram_used_text)} utilisés sur ${esc(data.ram_total_text)}</div>
        </div>
        <div class="glass-card meter-card">
          <div class="meter-head">
            <span>${ico('drive')} Disque système</span>
            <span class="meter-val">${esc(data.disk_free_text)}</span>
          </div>
          <div class="muted small">libres sur ${esc(data.disk_total_text)}</div>
          <div class="meter-bar"><div style="width:${Math.max(2, Math.min(100, data.disk_used_pct || 0))}%"></div></div>
          <div class="meter-foot">
            <div>${esc(s.disk_type)}${healthKnown ? ` · santé ${esc(s.disk_health.toLowerCase())}` : ''}</div>
            <div id="m-uptime">Allumé depuis ${esc(data.uptime_text)}</div>
          </div>
        </div>
      </div>

      <div class="grid-2">
        <div class="glass-card">
          <div class="card-head"><h3>Recommandations</h3><span class="muted small">mesurées sur ce PC</span></div>
          <div class="item-list">
            ${h.insights.map((ins) => `
              <div class="item-row">
                <div class="item-main">
                  <div class="item-title">
                    <span class="badge badge-${esc(ins.level)}">${insightLabel(ins.level)}</span>
                    <span>${esc(ins.title)}</span>
                  </div>
                  <div class="item-desc">${esc(ins.detail)}</div>
                </div>
                ${ins.action_page ? `<button class="btn btn-sm" data-nav="${esc(ins.action_page)}">${esc(ins.action_label || 'Voir')}</button>` : ''}
              </div>
            `).join('')}
          </div>
        </div>

        <div class="glass-card">
          <div class="card-head"><h3>Fiche technique</h3>${data.last_cleanup ? `<span class="muted small">Nettoyé : ${esc(data.last_cleanup)}</span>` : ''}</div>
          <div class="facts-grid">
            <div class="fact-row"><span>Processeur</span><span>${s.cores} cœurs · ${s.threads} threads</span></div>
            <div class="fact-row"><span>Carte graphique</span><span>${esc(s.gpu)}</span></div>
            <div class="fact-row"><span>Disque principal</span><span>${esc(s.disk_model)}</span></div>
            <div class="fact-row"><span>Micrologiciel</span><span>${s.is_uefi ? 'UEFI' : 'BIOS'} · Secure Boot ${s.secure_boot ? 'actif' : 'inactif'}</span></div>
            <div class="fact-row"><span>TPM</span><span>${s.tpm_major ? 'Version ' + s.tpm_major + '.0' : 'Non détecté'}</span></div>
            <div class="fact-row"><span>Installé le</span><span>${esc(s.installed_on || '—')}</span></div>
          </div>
          ${data.battery || (data.wireless || []).length > 0 ? `
            <div class="chip-row mt-12">
              ${data.battery ? `<span class="badge badge-info">Batterie : ${esc(data.battery.text)}</span>` : ''}
              ${(data.wireless || []).map((w) => `<span class="badge badge-${esc(w.level)}">${ico('bluetooth')} ${esc(w.name)} · ${esc(w.percent_text)}</span>`).join('')}
            </div>
          ` : ''}
        </div>
      </div>

      <div class="quick-grid">
        <button class="quick-tile" data-nav="personalize"><span class="quick-ico">${ico('palette')}</span><span><b>Personnaliser</b><span class="muted">Apparence et confort</span></span></button>
        <button class="quick-tile" data-nav="phone"><span class="quick-ico">${ico('smartphone')}</span><span><b>Téléphone</b><span class="muted">Alléger un Android</span></span></button>
        <button class="quick-tile" data-nav="tv"><span class="quick-ico">${ico('tv')}</span><span><b>Téléviseur</b><span class="muted">Android TV plus fluide</span></span></button>
        <button class="quick-tile" data-nav="diagnostic"><span class="quick-ico">${ico('activity')}</span><span><b>Diagnostic</b><span class="muted">Mesures avant / après</span></span></button>
      </div>
    </div>
  `;

  document.getElementById('home-btn-profile').onclick = () => openProfilePlan(data.recommended_profile);
  document.getElementById('home-btn-clean').onclick = () => navigate('clean');
  document.getElementById('home-btn-optimize').onclick = () => navigate('optimize');
  root.querySelectorAll('[data-nav]').forEach((b) => (b.onclick = () => navigate(b.dataset.nav)));

  const pollMeters = async () => {
    try {
      const m = await api('live_meters');
      if (!App.metersSeeded) {
        App.cpuSeries = Array(24).fill(m.cpu);
        App.ramSeries = Array(24).fill(m.ram_pct);
        App.metersSeeded = true;
      } else {
        App.cpuSeries.push(m.cpu);
        if (App.cpuSeries.length > 24) App.cpuSeries.shift();
        App.ramSeries.push(m.ram_pct);
        if (App.ramSeries.length > 24) App.ramSeries.shift();
      }
      const cv = document.getElementById('m-cpu-val');
      if (!cv) return;
      cv.textContent = `${Math.round(m.cpu)} %`;
      document.getElementById('m-ram-val').textContent = `${m.ram_pct} %`;
      document.getElementById('m-ram-sub').textContent = `${m.ram_used} utilisés sur ${m.ram_total}`;
      document.getElementById('m-uptime').textContent = `Allumé depuis ${m.uptime}`;
      document.getElementById('m-cpu-spark').innerHTML = renderSparklineSvg(App.cpuSeries, '--accent');
      document.getElementById('m-ram-spark').innerHTML = renderSparklineSvg(App.ramSeries, '--accent2');
    } catch {}
  };
  await pollMeters();
  App.meterTimer = setInterval(pollMeters, 2000);
};

// ─────────────────────────── 2. OPTIMISER ───────────────────────────
App.pages.optimize = async function (root, _tab, searchHint = '') {
  root.innerHTML = skeleton();
  const data = await pageData('tweaks_list', {}, 60000);
  App.tweaksCache = data.tweaks;

  let activeCat = 'Tous';
  let activeState = 'all';
  let query = searchHint || '';

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Optimiser Windows</h1>
        <p class="page-sub">${data.tweaks.length} réglages réversibles · chaque valeur d'origine est sauvegardée avant modification.</p>
      </div>
      <div class="row-actions">
        <button class="btn" id="opt-restart-exp">${ico('refresh')} Redémarrer l'Explorateur</button>
        ${data.backups_count > 0 ? `<button class="btn btn-danger" id="opt-revert-all">Tout annuler (${data.backups_count})</button>` : ''}
      </div>
    </div>

    <div class="grid-5 mb-12">
      ${data.profiles.map((p) => `
        <div class="glass-card profile-card ${p.recommended ? 'recommended' : ''}" data-prof="${esc(p.key)}">
          <div class="row-between">
            <strong>${esc(p.name)}</strong>
            ${p.recommended ? '<span class="badge badge-accent">Conseillé</span>' : ''}
          </div>
          <div class="muted small">${esc(p.desc)}</div>
          <div class="small" style="color:var(--accent);font-weight:600;margin-top:auto">${p.todo} à appliquer / ${p.total}</div>
        </div>
      `).join('')}
    </div>

    <div class="glass-card mb-12">
      <div class="row-between">
        <div class="pills" id="opt-cats">
          <button class="pill active" data-cat="Tous">Tous</button>
          ${data.categories.map((c) => `<button class="pill" data-cat="${esc(c)}">${esc(c)}</button>`).join('')}
        </div>
        <div class="row">
          <select id="opt-state">
            <option value="all">Tous les états</option>
            <option value="on">Appliqués</option>
            <option value="off">Non appliqués</option>
          </select>
          <input type="text" id="opt-search" placeholder="Filtrer les réglages…" value="${esc(query)}" />
        </div>
      </div>
    </div>

    <div id="opt-list" class="item-list"></div>
  `;

  const renderList = () => {
    const q = query.trim().toLowerCase();
    const filtered = data.tweaks.filter((t) => {
      if (activeCat !== 'Tous' && t.cat !== activeCat) return false;
      if (activeState === 'on' && !t.is_applied) return false;
      if (activeState === 'off' && t.is_applied) return false;
      if (q && !(t.title.toLowerCase().includes(q) || t.desc.toLowerCase().includes(q) || t.id.toLowerCase().includes(q) || t.cat.toLowerCase().includes(q))) return false;
      return true;
    });
    const listEl = document.getElementById('opt-list');
    listEl.innerHTML = filtered.length
      ? filtered.map(renderTweakRow).join('')
      : `<div class="glass-card muted">Aucun réglage ne correspond à votre filtre.</div>`;
    wireTweakSwitches(listEl, (updated) => {
      const idx = data.tweaks.findIndex((x) => x.id === updated.id);
      if (idx >= 0) data.tweaks[idx] = updated;
    });
  };

  root.querySelectorAll('[data-prof]').forEach((el) => {
    el.onclick = () => openProfilePlan(el.dataset.prof);
  });
  root.querySelectorAll('#opt-cats .pill').forEach((b) => {
    b.onclick = () => {
      root.querySelectorAll('#opt-cats .pill').forEach((x) => x.classList.remove('active'));
      b.classList.add('active');
      activeCat = b.dataset.cat;
      renderList();
    };
  });
  document.getElementById('opt-state').onchange = (e) => {
    activeState = e.target.value;
    renderList();
  };
  document.getElementById('opt-search').oninput = (e) => {
    query = e.target.value;
    renderList();
  };
  document.getElementById('opt-restart-exp').onclick = async () => {
    await api('restart_explorer');
    toast('Explorateur redémarré.');
  };
  const revAll = document.getElementById('opt-revert-all');
  if (revAll) {
    revAll.onclick = async () => {
      const ok = await confirmModal({
        title: 'Tout annuler ?',
        body: `Restaurer les ${data.backups_count} réglages Windows modifiés par OptiTech à leur état d'origine exact ?`,
        okLabel: 'Tout annuler',
        danger: true,
      });
      if (!ok) return;
      await runJob('Annulation de tous les réglages', 'tweaks_revert_all');
      navigate('optimize');
    };
  }
  renderList();
};

// ─────────────────────────── 3. PERSONNALISATION ───────────────────────────
App.pages.personalize = async function (root, initialTab = 0) {
  root.innerHTML = skeleton();
  const data = await pageData('personalize_data', {}, 60000);
  let tab = initialTab;

  const render = () => {
    const pal = App.palette || data.palette;
    const allVisualIds = data.groups.flatMap((g) => g.items.map((t) => t.id));
    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">Personnalisation & Productivité</h1>
          <p class="page-sub">Glassmorphisme adaptatif au fond d'écran, ergonomie Windows 11, modules open-source et assistant post-installation.</p>
        </div>
        <button class="btn" id="perso-exp">${ico('refresh')} Redémarrer l'Explorateur</button>
      </div>

      <div class="tabs">
        <button class="tab-btn ${tab === 0 ? 'active' : ''}" data-t="0">Productivité & Bureau</button>
        <button class="tab-btn ${tab === 1 ? 'active' : ''}" data-t="1">Modules Windows (8)</button>
        <button class="tab-btn ${tab === 2 ? 'active' : ''}" data-t="2">Assistant post-installation</button>
      </div>

      ${tab === 0 ? `
        <div class="stack">
          <div class="glass-card">
            <div class="row-between">
              <div>
                <h3>Apple Liquid Glass adaptatif</h3>
                <p class="muted small" style="margin:0">Source active : <strong>${esc(pal.source_label)}</strong></p>
              </div>
              <div class="swatches">
                <span class="swatch" style="background:${esc(pal.accent)}" title="Accent"></span>
                <span class="swatch" style="background:${esc(pal.secondary)}" title="Secondaire"></span>
                <span class="swatch" style="background:${esc(pal.glow_b)}" title="Halo B"></span>
                <span class="swatch" style="background:${esc(pal.glow_d)}" title="Halo D"></span>
              </div>
            </div>
            <div class="row-between mt-12">
              <div class="pills">
                ${[
                  ['wallpaper', 'Fond d’écran auto'],
                  ['nebula', 'Nébuleuse'],
                  ['emerald', 'Émeraude'],
                  ['sapphire', 'Saphir'],
                  ['amethyst', 'Améthyste'],
                ].map(([k, lbl]) => `<button class="pill ${pal.mode === k ? 'active' : ''}" data-gmode="${k}">${lbl}</button>`).join('')}
              </div>
              <div class="row-actions">
                <button class="btn btn-sm" id="g-sync">${ico('refresh')} Synchroniser le fond</button>
                <button class="btn btn-sm" id="g-theme">${App.isDark ? 'Passer en clair' : 'Passer en sombre'}</button>
                <button class="btn btn-sm" id="g-lw">${App.lightweight ? 'Mode verre liquide' : 'Mode léger'}</button>
              </div>
            </div>
          </div>

          <div class="glass-card">
            <h3>Préréglages productivité en 1 clic</h3>
            <div class="row mt-8">
              <button class="btn btn-primary" id="pr-zen">Focus Zen (sans distraction)</button>
              <button class="btn" id="pr-dev">Productivité & Dev</button>
              <button class="btn" id="pr-classic">Windows 10 Classique</button>
              <button class="btn btn-ghost" id="pr-reset">Rétablir l'apparence d'origine</button>
            </div>
          </div>

          ${data.groups.map((g) => `
            <div class="glass-card">
              <h3>${esc(g.title)}</h3>
              <div class="item-list mt-8">${g.items.map(renderTweakRow).join('')}</div>
            </div>
          `).join('')}
        </div>
      ` : tab === 1 ? `
        <div class="grid-2">
          ${data.modules.map((m) => `
            <div class="glass-card stack-sm">
              <div class="row-between">
                <div>
                  <h3 style="margin:0">${esc(m.name)}</h3>
                  <span class="muted small">${esc(m.repo)}</span>
                </div>
                <span class="badge badge-accent">${esc(m.tag)}</span>
              </div>
              <p class="muted small" style="margin:4px 0">${esc(m.desc)}</p>
              <div class="row-between" style="margin-top:auto">
                <span class="badge ${m.installed_path ? 'badge-ok' : 'badge-neutral'}">${esc(m.status_text)}</span>
                <div class="row-actions">
                  <button class="btn btn-sm btn-ghost" data-repo="https://github.com/${esc(m.repo)}">${ico('external')} GitHub</button>
                  <button class="btn btn-sm btn-primary" data-mod="${esc(m.id)}">${esc(m.action_label)}</button>
                </div>
              </div>
            </div>
          `).join('')}
        </div>
      ` : `
        <div class="stack">
          <div class="glass-card">
            <div class="row-between">
              <div>
                <h3>Assistant post-installation Windows 11 (inspiré de Flyoobe & Win11Debloat)</h3>
                <p class="muted small" style="margin:0">Configurez un Windows neuf en 4 étapes claires et 100 % réversibles.</p>
              </div>
              <button class="btn btn-primary" id="wiz-flyoobe">Lancer Flyoobe (officiel)</button>
            </div>
          </div>
          <div class="grid-2">
            <div class="glass-card stack-sm">
              <span class="badge badge-accent">Étape 1</span>
              <h3>Retirer IA, Copilot, Recall & publicités</h3>
              <p class="muted small">Désactive Copilot, Recall, Spotlight, suggestions Démarrer, Bing dans la recherche et pubs Edge.</p>
              <button class="btn btn-primary btn-sm" id="wiz-1">Appliquer (${data.wizard.debloat.length} réglages)</button>
            </div>
            <div class="glass-card stack-sm">
              <span class="badge badge-accent">Étape 2</span>
              <h3>Nettoyer les applications préinstallées</h3>
              <p class="muted small">Ouvre la liste des applications préinstallées (Candy Crush, actualités, pubs) détectées sur ce PC.</p>
              <button class="btn btn-sm" id="wiz-2">Ouvrir la liste des applications</button>
            </div>
            <div class="glass-card stack-sm">
              <span class="badge badge-accent">Étape 3</span>
              <h3>Bureau productif & Windows Update serein</h3>
              <p class="muted small">Menu clic droit complet, extensions de fichiers, Alt+Tab sans onglets Edge, et mises à jour sécurité prioritaire.</p>
              <div class="row-actions">
                <button class="btn btn-sm btn-primary" id="wiz-3a">Bureau productif</button>
                <button class="btn btn-sm" id="wiz-3b">Mises à jour sécurité (365 j)</button>
              </div>
            </div>
            <div class="glass-card stack-sm">
              <span class="badge badge-accent">Étape 4</span>
              <h3>Installer vos logiciels essentiels</h3>
              <p class="muted small">Pré-sélectionne un pack prêt à installer via winget (Firefox, 7-Zip, VLC, PowerToys, Everything, LocalSend).</p>
              <div class="row-actions">
                <button class="btn btn-sm" id="wiz-4a">Pack Essentiels</button>
                <button class="btn btn-sm" id="wiz-4b">Pack Productivité</button>
              </div>
            </div>
          </div>
        </div>
      `}
    `;

    hydrateIcons(root);
    root.querySelectorAll('.tab-btn').forEach((b) => (b.onclick = () => { tab = Number(b.dataset.t); render(); }));
    document.getElementById('perso-exp').onclick = async () => { await api('restart_explorer'); toast('Explorateur redémarré.'); };

    if (tab === 0) {
      wireTweakSwitches(root);
      root.querySelectorAll('[data-gmode]').forEach((b) => {
        b.onclick = async () => {
          const r = await api('set_glass_mode', { mode: b.dataset.gmode });
          applyPalette(r.palette);
          render();
        };
      });
      document.getElementById('g-sync').onclick = async () => {
        await api('set_glass_mode', { mode: 'wallpaper' });
        const r = await api('refresh_glass');
        applyPalette(r.palette);
        toast(`Palette synchronisée : ${r.palette.source_label}`);
        render();
      };
      document.getElementById('g-theme').onclick = () => document.getElementById('btn-theme').click();
      document.getElementById('g-lw').onclick = () => document.getElementById('btn-lightweight').click();
      const applyPreset = async (title, ids) => {
        const res = await runJob(title, 'tweaks_apply_batch', { title, ids });
        if (res.ok && res.result?.needs_explorer) showExplorerBanner();
        navigate('personalize', 0);
      };
      document.getElementById('pr-zen').onclick = () => applyPreset('Préréglage Focus Zen', data.presets.zen);
      document.getElementById('pr-dev').onclick = () => applyPreset('Préréglage Productivité & Dev', data.presets.dev);
      document.getElementById('pr-classic').onclick = () => applyPreset('Préréglage Windows 10 Classique', data.presets.classic);
      document.getElementById('pr-reset').onclick = async () => {
        const ok = await confirmModal({
          title: 'Rétablir l’apparence d’origine ?',
          body: 'Annuler tous les réglages visuels appliqués par OptiTech et retrouver l’apparence d’origine de Windows ?',
          okLabel: 'Rétablir',
        });
        if (!ok) return;
        await runJob('Rétablissement de l’apparence', 'tweaks_revert_ids', { title: 'Rétablissement', ids: allVisualIds });
        navigate('personalize', 0);
      };
    } else if (tab === 1) {
      root.querySelectorAll('[data-repo]').forEach((b) => (b.onclick = () => api('open_url', { url: b.dataset.repo })));
      root.querySelectorAll('[data-mod]').forEach((b) => {
        b.onclick = async () => {
          const mod = data.modules.find((x) => x.id === b.dataset.mod);
          if (mod?.installed_path) {
            await api('module_run', { id: mod.id });
            toast(`${mod.name} lancé.`);
          } else {
            await runJob(`Module : ${mod?.name || b.dataset.mod}`, 'module_run', { id: b.dataset.mod });
            navigate('personalize', 1);
          }
        };
      });
    } else {
      document.getElementById('wiz-flyoobe').onclick = () => runJob('Flyoobe', 'module_run', { id: 'flyoobe' });
      document.getElementById('wiz-1').onclick = () => runJob('Nettoyage IA, Copilot et publicités', 'tweaks_apply_batch', { title: 'Nettoyage IA & pubs', ids: data.wizard.debloat });
      document.getElementById('wiz-2').onclick = () => navigate('apps', 0);
      document.getElementById('wiz-3a').onclick = () => runJob('Bureau productif', 'tweaks_apply_batch', { title: 'Bureau productif', ids: data.wizard.desktop });
      document.getElementById('wiz-3b').onclick = () => runJob('Mises à jour sécurité prioritaire', 'tweaks_apply_batch', { title: 'Mises à jour sécurité', ids: data.wizard.updates });
      document.getElementById('wiz-4a').onclick = () => navigate('apps', 1, 'essentials');
      document.getElementById('wiz-4b').onclick = () => navigate('apps', 1, 'productivity');
    }
  };
  render();
};

// ─────────────────────────── 4. NETTOYER ───────────────────────────
App.pages.clean = async function (root, initialTab = 0) {
  root.innerHTML = skeleton();
  const data = await pageData('clean_catalog', {}, 60000);
  let tab = initialTab;
  let cats = data.categories;
  let diskResult = null;
  let dupResult = null;
  const sched = data.schedule;

  const render = () => {
    const groups = [...new Set(cats.map((c) => c.group))];
    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">Nettoyer le PC</h1>
          <p class="page-sub">Caches système, analyseur d'espace, automatisation sur mesure et détecteur de doublons SHA-256. Jamais vos documents.</p>
        </div>
        <div class="row-actions">
          ${tab === 0 ? `<button class="btn" id="cl-scan">${ico('search')} Mesurer l'espace</button>
          <button class="btn btn-primary" id="cl-go">${ico('sparkles')} Nettoyer la sélection</button>` : ''}
        </div>
      </div>

      <div class="tabs">
        <button class="tab-btn ${tab === 0 ? 'active' : ''}" data-t="0">Nettoyage rapide</button>
        <button class="tab-btn ${tab === 1 ? 'active' : ''}" data-t="1">Analyseur d'espace</button>
        <button class="tab-btn ${tab === 2 ? 'active' : ''}" data-t="2">Automatisation</button>
        <button class="tab-btn ${tab === 3 ? 'active' : ''}" data-t="3">Doublons SHA-256</button>
      </div>

      ${tab === 0 ? `
        <div class="stack">
          ${groups.map((g) => `
            <div class="glass-card">
              <h3>${esc(g)}</h3>
              <div class="item-list mt-8">
                ${cats.filter((c) => c.group === g).map((c) => `
                  <label class="item-row" style="cursor:${c.available ? 'pointer' : 'not-allowed'}">
                    <input type="checkbox" class="cl-chk" data-id="${esc(c.id)}" ${c.default_selected ? 'checked' : ''} ${c.available ? '' : 'disabled'} />
                    <div class="item-main">
                      <div class="item-title">
                        <span>${esc(c.title)}</span>
                        ${c.permanent ? '<span class="badge badge-warn">Définitif</span>' : ''}
                        ${!c.available ? '<span class="badge badge-warn">Admin requis</span>' : ''}
                      </div>
                      <div class="item-desc">${esc(c.desc)}</div>
                    </div>
                    <span class="mono" style="font-weight:650">${esc(c.size_text)}</span>
                  </label>
                `).join('')}
              </div>
            </div>
          `).join('')}
        </div>
      ` : tab === 1 ? `
        <div class="stack">
          <div class="glass-card row">
            <select id="disk-drive">
              ${data.drives.map((d) => `<option value="${esc(d.root)}">${esc(d.root)} (${esc(d.free_text)} libres sur ${esc(d.total_text)})</option>`).join('')}
            </select>
            <button class="btn btn-primary" id="disk-scan">${ico('search')} Analyser ce lecteur</button>
          </div>
          ${diskResult ? `
            <div class="grid-2">
              <div class="glass-card">
                <h3>Dossiers principaux (${esc(diskResult.tree.size_text)})</h3>
                <div class="item-list mt-8">
                  ${(diskResult.tree.kids || []).slice(0, 20).map((k) => `
                    <div class="item-row">
                      <div class="item-main">
                        <div class="item-title">${esc(k.name)}</div>
                        <div class="item-desc">${k.share.toFixed(1)} %</div>
                      </div>
                      <div class="bar-mini"><div style="width:${Math.min(100, k.share)}%"></div></div>
                      <span class="mono">${esc(k.size_text)}</span>
                      <button class="btn btn-sm btn-ghost" data-rev="${esc(k.full_path)}">${ico('folder')}</button>
                    </div>
                  `).join('')}
                </div>
              </div>
              <div class="glass-card">
                <h3>Plus gros fichiers (&gt; 50 Mo)</h3>
                <div class="item-list mt-8">
                  ${(diskResult.top_files || []).map((f) => `
                    <div class="item-row">
                      <div class="item-main">
                        <div class="item-title">${esc(f.name)}</div>
                        <div class="item-desc">${esc(f.sub_path)}</div>
                      </div>
                      <span class="mono">${esc(f.size_text)}</span>
                      <button class="btn btn-sm btn-ghost" data-rev="${esc(f.full_path)}">${ico('folder')}</button>
                    </div>
                  `).join('') || '<p class="muted">Aucun fichier de plus de 50 Mo trouvé.</p>'}
                </div>
              </div>
            </div>
          ` : `<div class="glass-card muted">Choisissez un lecteur et cliquez sur « Analyser ce lecteur » pour repérer ce qui occupe de la place.</div>`}
        </div>
      ` : tab === 2 ? `
        <div class="glass-card stack">
          <div class="row-between">
            <div>
              <h3>Entretien automatique personnalisé</h3>
              <p class="muted small" style="margin:0">État : <strong>${data.weekly_active ? 'Actif — ' + esc(data.schedule_summary) : 'Inactif'}</strong></p>
            </div>
            <span class="badge ${data.weekly_active ? 'badge-ok' : 'badge-neutral'}">${data.weekly_active ? 'Planifié' : 'Désactivé'}</span>
          </div>
          <div class="grid-4">
            <div>
              <label class="small muted">Fréquence</label>
              <select id="auto-freq" style="width:100%;margin-top:4px">
                <option value="daily" ${sched.frequency === 'daily' ? 'selected' : ''}>Chaque jour</option>
                <option value="weekly" ${sched.frequency === 'weekly' ? 'selected' : ''}>Chaque semaine</option>
                <option value="biweekly" ${sched.frequency === 'biweekly' ? 'selected' : ''}>Toutes les 2 semaines</option>
                <option value="monthly" ${sched.frequency === 'monthly' ? 'selected' : ''}>Chaque mois</option>
                <option value="logon" ${sched.frequency === 'logon' ? 'selected' : ''}>À l'ouverture de session</option>
              </select>
            </div>
            <div>
              <label class="small muted">Jour de la semaine</label>
              <select id="auto-dow" style="width:100%;margin-top:4px">
                ${['Dimanche', 'Lundi', 'Mardi', 'Mercredi', 'Jeudi', 'Vendredi', 'Samedi'].map((d, i) => `<option value="${i}" ${sched.day_of_week === i ? 'selected' : ''}>${d}</option>`).join('')}
              </select>
            </div>
            <div>
              <label class="small muted">Jour du mois (1–28)</label>
              <input type="number" id="auto-dom" min="1" max="28" value="${sched.day_of_month}" style="width:100%;margin-top:4px" />
            </div>
            <div>
              <label class="small muted">Heure (0–23)</label>
              <input type="number" id="auto-hour" min="0" max="23" value="${sched.hour}" style="width:100%;margin-top:4px" />
            </div>
          </div>
          <div class="row">
            <label class="chk-inline"><input type="checkbox" id="auto-missed" ${sched.start_when_available ? 'checked' : ''} /> Rattraper dès que possible si le PC était éteint</label>
            <label class="chk-inline"><input type="checkbox" id="auto-bat" ${sched.skip_on_battery ? 'checked' : ''} /> Ne pas lancer sur batterie</label>
          </div>
          <div>
            <h4>Catégories incluses (catégories sûres uniquement)</h4>
            <div class="grid-2 mt-8">
              ${cats.filter((c) => !c.permanent && !c.size_unknown).map((c) => `
                <label class="chk-inline">
                  <input type="checkbox" class="auto-cat" value="${esc(c.id)}" ${sched.categories.includes(c.id) ? 'checked' : ''} />
                  <span>${esc(c.title)}</span>
                </label>
              `).join('')}
            </div>
          </div>
          <div class="row-actions">
            <button class="btn btn-primary" id="auto-save" ${App.boot?.is_admin ? '' : 'disabled'}>Enregistrer & activer la tâche</button>
            <button class="btn" id="auto-now">Exécuter maintenant</button>
            ${data.weekly_active ? `<button class="btn btn-danger" id="auto-off">Désactiver la tâche</button>` : ''}
          </div>
        </div>
      ` : `
        <div class="stack">
          <div class="glass-card stack-sm">
            <h3>Détecteur de fichiers en double (SHA-256, lecture seule)</h3>
            <p class="muted small" style="margin:0">Compare par taille, puis 64 premiers Ko, puis empreinte SHA-256 complète. N'efface jamais rien automatiquement.</p>
            <div class="row mt-8">
              <input type="text" id="dup-dir" class="input-grow" value="${esc(data.default_dup_dir)}" />
              <button class="btn" id="dup-pick">${ico('folder')} Dossier</button>
              <select id="dup-min">
                <option value="1">≥ 1 Mo</option>
                <option value="5">≥ 5 Mo</option>
                <option value="20">≥ 20 Mo</option>
                <option value="100">≥ 100 Mo</option>
              </select>
              <button class="btn btn-primary" id="dup-go">${ico('search')} Rechercher</button>
            </div>
          </div>
          ${dupResult ? `
            <div class="glass-card">
              <div class="row-between mb-12">
                <h3>${dupResult.group_count} groupe(s) de doublons (${esc(dupResult.wasted_text)} récupérables)</h3>
                <span class="muted small">${dupResult.files_scanned} fichiers analysés</span>
              </div>
              <div class="item-list">
                ${(dupResult.rows || []).map((r) => `
                  <div class="item-row">
                    <div class="item-main">
                      <div class="item-title">${esc(r.name)} <span class="badge badge-neutral">${esc(r.size_text)}</span></div>
                      <div class="item-desc">${esc(r.folder)} · ${esc(r.group_label)}</div>
                    </div>
                    <button class="btn btn-sm btn-ghost" data-rev="${esc(r.full_path)}">${ico('folder')} Révéler</button>
                  </div>
                `).join('') || '<p class="muted">Aucun doublon trouvé dans ce dossier.</p>'}
              </div>
            </div>
          ` : ''}
        </div>
      `}
    `;
    hydrateIcons(root);
    root.querySelectorAll('.tab-btn').forEach((b) => (b.onclick = () => { tab = Number(b.dataset.t); render(); }));
    root.querySelectorAll('[data-rev]').forEach((b) => (b.onclick = () => api('reveal_path', { path: b.dataset.rev })));

    if (tab === 0) {
      document.getElementById('cl-scan').onclick = async () => {
        toast('Mesure en cours…', 'info');
        const r = await api('clean_scan');
        cats = r.categories;
        render();
        toast('Analyse terminée.');
      };
      document.getElementById('cl-go').onclick = async () => {
        const ids = Array.from(root.querySelectorAll('.cl-chk:checked')).map((c) => c.dataset.id);
        if (!ids.length) { toast('Cochez au moins une catégorie.', 'warn'); return; }
        const hasPerm = cats.some((c) => ids.includes(c.id) && c.permanent);
        if (hasPerm) {
          const ok = await confirmModal({
            title: 'Suppression définitive',
            body: 'Vous avez sélectionné une catégorie définitive (Corbeille ou Windows.old). Continuer ?',
            okLabel: 'Nettoyer',
            danger: true,
          });
          if (!ok) return;
        }
        await runJob('Nettoyage du PC', 'clean_run', { ids });
        const r = await api('clean_scan');
        cats = r.categories;
        render();
      };
    } else if (tab === 1) {
      document.getElementById('disk-scan').onclick = async () => {
        const drive = document.getElementById('disk-drive').value;
        const r = await runJob(`Analyse de ${drive}`, 'clean_analyze_disk', { root: drive });
        if (r.ok && r.result) { diskResult = r.result; render(); }
      };
    } else if (tab === 2) {
      document.getElementById('auto-save').onclick = async () => {
        const payload = {
          frequency: document.getElementById('auto-freq').value,
          day_of_week: Number(document.getElementById('auto-dow').value),
          day_of_month: Number(document.getElementById('auto-dom').value) || 1,
          hour: Number(document.getElementById('auto-hour').value) || 12,
          minute: 0,
          start_when_available: document.getElementById('auto-missed').checked,
          skip_on_battery: document.getElementById('auto-bat').checked,
          categories: Array.from(root.querySelectorAll('.auto-cat:checked')).map((c) => c.value),
        };
        const r = await runJob('Planification de l’entretien', 'maintenance_save', payload);
        if (r.ok) navigate('clean', 2);
      };
      document.getElementById('auto-now').onclick = () => runJob('Entretien automatique', 'maintenance_run_now');
      const off = document.getElementById('auto-off');
      if (off) off.onclick = async () => { await runJob('Désactivation', 'maintenance_disable'); navigate('clean', 2); };
    } else if (tab === 3) {
      document.getElementById('dup-pick').onclick = async () => {
        const p = await api('pick_folder', { title: 'Dossier à analyser' });
        if (p.path) document.getElementById('dup-dir').value = p.path;
      };
      document.getElementById('dup-go').onclick = async () => {
        const r = await runJob('Recherche de doublons SHA-256', 'clean_find_dups', {
          root: document.getElementById('dup-dir').value,
          min_mb: Number(document.getElementById('dup-min').value),
        });
        if (r.ok && r.result) { dupResult = r.result; render(); }
      };
    }
  };
  render();
};

// ─────────────────────────── 5. DÉMARRAGE ───────────────────────────
App.pages.startup = async function (root) {
  root.innerHTML = skeleton();
  let items = (await pageData('startup_list', {}, 30000)).items;
  let query = '';

  const render = () => {
    const q = query.trim().toLowerCase();
    const list = items.filter((i) => !q || i.name.toLowerCase().includes(q) || i.command.toLowerCase().includes(q));
    const uselessCount = items.filter((i) => i.is_on && i.often_useless && i.can_toggle).length;

    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">Programmes au démarrage</h1>
          <p class="page-sub">Utilise le mécanisme officiel StartupApproved de Windows : rien n'est supprimé, tout reste réversible.</p>
        </div>
        <div class="row-actions">
          <input type="text" id="st-search" placeholder="Rechercher…" value="${esc(query)}" />
          <button class="btn btn-primary" id="st-cut" ${uselessCount === 0 ? 'disabled' : ''}>Couper les inutiles (${uselessCount})</button>
        </div>
      </div>
      <div class="item-list">
        ${list.map((it) => `
          <div class="item-row">
            <div class="item-main">
              <div class="item-title">
                <span>${esc(it.name)}</span>
                ${it.often_useless ? '<span class="badge badge-warn">Souvent inutile</span>' : ''}
                ${!it.can_toggle ? '<span class="badge badge-neutral">Admin requis</span>' : ''}
              </div>
              <div class="item-desc">${esc(it.meta)} · <span class="mono">${esc(it.command)}</span></div>
            </div>
            <div class="row-actions">
              ${it.can_reveal ? `<button class="btn btn-sm btn-ghost" data-rev="${esc(it.exe_path)}">${ico('folder')}</button>` : ''}
              <label class="switch">
                <input type="checkbox" class="st-sw" data-id="${esc(it.id)}" ${it.is_on ? 'checked' : ''} ${it.can_toggle ? '' : 'disabled'} />
                <span class="switch-slider"></span>
              </label>
            </div>
          </div>
        `).join('') || '<div class="glass-card muted">Aucun programme au démarrage trouvé.</div>'}
      </div>
    `;
    hydrateIcons(root);
    document.getElementById('st-search').oninput = (e) => { query = e.target.value; render(); };
    document.getElementById('st-cut').onclick = async () => {
      const r = await api('startup_cut_useless');
      items = r.items;
      toast(`${r.cut} programme(s) désactivé(s) au démarrage.`);
      render();
    };
    root.querySelectorAll('[data-rev]').forEach((b) => (b.onclick = () => api('reveal_path', { path: b.dataset.rev })));
    root.querySelectorAll('.st-sw').forEach((sw) => {
      sw.onchange = async () => {
        try {
          const r = await api('startup_toggle', { id: sw.dataset.id, on: sw.checked });
          items = r.items;
          toast(sw.checked ? 'Activé au démarrage.' : 'Désactivé au démarrage.');
        } catch (e) {
          sw.checked = !sw.checked;
          toast(e.message, 'bad');
        }
      };
    });
  };
  render();
};

// ─────────────────────────── 6. APPLICATIONS ───────────────────────────
App.pages.apps = async function (root, initialTab = 0, packHint = '') {
  root.innerHTML = skeleton();
  const data = await pageData('apps_data', {}, 60000);
  let tab = initialTab;
  let selectedSoft = new Set(packHint ? (data.packs[packHint] || []) : []);
  let upgrades = null;
  let searchHits = [];
  let searchQ = '';

  const render = () => {
    const softGroups = [...new Set(data.software.map((s) => s.group))];
    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">Applications & Logiciels</h1>
          <p class="page-sub">Retrait sûr des apps préinstallées (Win11Debloat), catalogue winget de ${data.software.length} logiciels et recherche universelle.</p>
        </div>
        <span class="badge ${data.winget_available ? 'badge-ok' : 'badge-warn'}">${data.winget_available ? 'winget prêt' : 'winget indisponible'}</span>
      </div>

      <div class="tabs">
        <button class="tab-btn ${tab === 0 ? 'active' : ''}" data-t="0">Retirer préinstallées (${data.bloat.length})</button>
        <button class="tab-btn ${tab === 1 ? 'active' : ''}" data-t="1">Installer (${data.software.length})</button>
        <button class="tab-btn ${tab === 2 ? 'active' : ''}" data-t="2">Mises à jour winget</button>
        <button class="tab-btn ${tab === 3 ? 'active' : ''}" data-t="3">Recherche winget (UniGetUI)</button>
      </div>

      ${tab === 0 ? `
        <div class="glass-card stack">
          <div class="row-between">
            <label class="chk-inline"><input type="checkbox" id="app-prov" checked /> Retirer aussi pour les futurs utilisateurs (provisionné)</label>
            <button class="btn btn-danger" id="app-rm-go" ${data.bloat.length === 0 ? 'disabled' : ''}>Retirer la sélection</button>
          </div>
          <div class="item-list">
            ${data.bloat.map((a) => `
              <label class="item-row" style="cursor:pointer">
                <input type="checkbox" class="bloat-chk" data-pkg="${esc(a.package)}" ${a.selected ? 'checked' : ''} />
                <div class="item-main">
                  <div class="item-title">
                    <span>${esc(a.label)}</span>
                    ${a.recommended ? '<span class="badge badge-accent">Recommandé</span>' : ''}
                  </div>
                  <div class="item-desc">${esc(a.note || a.package_name)}</div>
                </div>
              </label>
            `).join('') || '<p class="muted">Aucune application préinstallée superflue détectée sur ce PC.</p>'}
          </div>
        </div>
      ` : tab === 1 ? `
        <div class="stack">
          <div class="glass-card row-between">
            <div class="row">
              <span class="muted small">Packs rapides :</span>
              <button class="btn btn-sm" data-pack="essentials">Essentiels</button>
              <button class="btn btn-sm" data-pack="productivity">Productivité</button>
              <button class="btn btn-sm" data-pack="personalize">Personnalisation</button>
              <button class="btn btn-sm" data-pack="dev">Développeur</button>
            </div>
            <button class="btn btn-primary" id="soft-install-go" ${selectedSoft.size === 0 ? 'disabled' : ''}>Installer (${selectedSoft.size})</button>
          </div>
          ${softGroups.map((g) => `
            <div class="glass-card">
              <h3>${esc(g)}</h3>
              <div class="grid-3 mt-8">
                ${data.software.filter((s) => s.group === g).map((s) => `
                  <label class="item-row" style="cursor:pointer">
                    <input type="checkbox" class="soft-chk" data-id="${esc(s.id)}" ${selectedSoft.has(s.id) ? 'checked' : ''} />
                    <div class="item-main">
                      <div class="item-title">${esc(s.label)}</div>
                      <div class="item-desc">${esc(s.note || s.id)}</div>
                    </div>
                  </label>
                `).join('')}
              </div>
            </div>
          `).join('')}
        </div>
      ` : tab === 2 ? `
        <div class="glass-card stack">
          <div class="row-between">
            <div>
              <h3>Mises à jour disponibles via winget</h3>
              <p class="muted small" style="margin:0">Vérifie tous vos logiciels installés sur le dépôt officiel Microsoft.</p>
            </div>
            <div class="row-actions">
              <button class="btn" id="upg-check">${ico('refresh')} Rechercher</button>
              ${upgrades && upgrades.length ? `<button class="btn btn-primary" id="upg-go">Tout mettre à jour (${upgrades.length})</button>` : ''}
            </div>
          </div>
          ${upgrades === null ? '<p class="muted">Cliquez sur « Rechercher » pour interroger winget.</p>' :
            upgrades.length === 0 ? '<p class="muted">Tous vos logiciels gérés par winget sont à jour !</p>' : `
              <div class="item-list">
                ${upgrades.map((u) => `
                  <label class="item-row" style="cursor:pointer">
                    <input type="checkbox" class="upg-chk" data-id="${esc(u.id)}" checked />
                    <div class="item-main">
                      <div class="item-title">${esc(u.name)} <span class="badge badge-info">${esc(u.version_summary)}</span></div>
                      <div class="item-desc mono">${esc(u.id)}</div>
                    </div>
                  </label>
                `).join('')}
              </div>
            `}
        </div>
      ` : `
        <div class="glass-card stack">
          <div>
            <h3>Recherche en direct dans tout le dépôt winget</h3>
            <p class="muted small" style="margin:0">Trouvez et installez n'importe quel logiciel Windows en un clic (inspiré d'UniGetUI).</p>
          </div>
          <div class="row">
            <input type="text" id="wg-q" class="input-grow" placeholder="Ex. blender, vlc, obsidian, keepass…" value="${esc(searchQ)}" />
            <button class="btn btn-primary" id="wg-search">${ico('search')} Chercher</button>
          </div>
          <div class="item-list">
            ${searchHits.map((h) => `
              <div class="item-row">
                <div class="item-main">
                  <div class="item-title">${esc(h.name)}</div>
                  <div class="item-desc mono">${esc(h.meta)}</div>
                </div>
                <button class="btn btn-sm btn-primary" data-wg-inst="${esc(h.id)}">Installer</button>
              </div>
            `).join('') || '<p class="muted">Saisissez un nom de logiciel (2 caractères min.) puis lancez la recherche.</p>'}
          </div>
        </div>
      `}
    `;
    hydrateIcons(root);
    root.querySelectorAll('.tab-btn').forEach((b) => (b.onclick = () => { tab = Number(b.dataset.t); render(); }));

    if (tab === 0) {
      document.getElementById('app-rm-go').onclick = async () => {
        const pkgs = Array.from(root.querySelectorAll('.bloat-chk:checked')).map((c) => c.dataset.pkg);
        if (!pkgs.length) return;
        await runJob('Retrait des applications', 'apps_remove_bloat', {
          packages: pkgs,
          provisioned: document.getElementById('app-prov').checked,
        });
        navigate('apps', 0);
      };
    } else if (tab === 1) {
      root.querySelectorAll('[data-pack]').forEach((b) => {
        b.onclick = () => {
          (data.packs[b.dataset.pack] || []).forEach((id) => selectedSoft.add(id));
          render();
        };
      });
      root.querySelectorAll('.soft-chk').forEach((c) => {
        c.onchange = () => {
          if (c.checked) selectedSoft.add(c.dataset.id);
          else selectedSoft.delete(c.dataset.id);
          document.getElementById('soft-install-go').textContent = `Installer (${selectedSoft.size})`;
          document.getElementById('soft-install-go').disabled = selectedSoft.size === 0;
        };
      });
      document.getElementById('soft-install-go').onclick = async () => {
        await runJob('Installation de logiciels', 'apps_install', { ids: [...selectedSoft] });
        selectedSoft.clear();
        render();
      };
    } else if (tab === 2) {
      document.getElementById('upg-check').onclick = async () => {
        toast('Interrogation de winget…', 'info');
        const r = await api('apps_check_upgrades');
        upgrades = r.upgrades || [];
        render();
      };
      const go = document.getElementById('upg-go');
      if (go) {
        go.onclick = async () => {
          const ids = Array.from(root.querySelectorAll('.upg-chk:checked')).map((c) => c.dataset.id);
          if (!ids.length) return;
          await runJob('Mise à jour des logiciels', 'apps_run_upgrades', { ids });
          upgrades = (await api('apps_check_upgrades')).upgrades || [];
          render();
        };
      }
    } else if (tab === 3) {
      const doSearch = async () => {
        searchQ = document.getElementById('wg-q').value;
        if (searchQ.trim().length < 2) { toast('Saisissez au moins 2 caractères.', 'warn'); return; }
        toast('Recherche winget en cours…', 'info');
        const r = await api('apps_search_winget', { query: searchQ });
        searchHits = r.hits || [];
        render();
      };
      document.getElementById('wg-search').onclick = doSearch;
      document.getElementById('wg-q').onkeydown = (e) => { if (e.key === 'Enter') doSearch(); };
      root.querySelectorAll('[data-wg-inst]').forEach((b) => {
        b.onclick = () => runJob(`Installation : ${b.dataset.wgInst}`, 'apps_install', { ids: [b.dataset.wgInst] });
      });
    }
  };
  render();
};
