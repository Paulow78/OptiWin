/* ═══════════════════════════════════════════════════════════════════════
   OptiTech 26.12.2 — Pages 7–13 : Téléviseur, Téléphone, Réinstaller,
   USB & ISO, Diagnostic, Outils, Historique
   ═══════════════════════════════════════════════════════════════════════ */

// ─────────────────────────── 7. TÉLÉVISEUR (ANDROID TV) ───────────────────────────
App.pages.tv = async function (root, initialTab = 0) {
  const st = await api('tv_state');
  let tab = initialTab;
  let hostInput = '';
  let foundIps = [];

  const render = () => {
    const sess = App.tvSession;
    const info = sess?.info || st.info;
    const connected = !!sess || st.connected;
    const plan = sess?.plan || [];
    const disabled = sess?.disabled || st.disabled || [];
    const thirdParty = sess?.third_party || [];

    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">Optimiseur de téléviseur (Android TV / Google TV)</h1>
          <p class="page-sub">Catalogue de ${st.catalog_count} paquets (CleanYourTV & Shield Optimizer) · désactivation 100 % réversible sans toucher aux entrées HDMI ni à Chromecast.</p>
        </div>
        ${connected ? `<button class="btn" id="tv-scrcpy">${ico('monitor')} Écran TV (scrcpy)</button>` : ''}
      </div>

      <div class="glass-card stack-sm mb-12">
        <div class="row">
          <input type="text" id="tv-host" class="input-grow" placeholder="Adresse IP du téléviseur (ex. 192.168.1.42) ou vide pour USB" value="${esc(hostInput)}" />
          <button class="btn btn-primary" id="tv-connect">${ico('wifi')} Connecter</button>
          <button class="btn" id="tv-scan">${ico('search')} Scanner le Wi-Fi</button>
        </div>
        <div class="row">
          <input type="text" id="tv-pair-host" placeholder="Appairage Android 11+ (IP:port)" style="width:220px" />
          <input type="text" id="tv-pair-code" placeholder="Code 6 chiffres" style="width:140px" />
          <button class="btn btn-sm" id="tv-pair-btn">Appairer</button>
          ${foundIps.length ? `<div class="pills">${foundIps.map((ip) => `<button class="pill" data-pick-ip="${esc(ip)}">${esc(ip)}</button>`).join('')}</div>` : ''}
        </div>
        ${info ? `
          <div class="row mt-8">
            <span class="badge badge-ok">Connecté : ${esc(info.name)}</span>
            <span class="badge badge-neutral">Android ${esc(info.android)} (SDK ${info.sdk})</span>
            <span class="badge badge-neutral">ABI ${esc(info.abi || '?')}</span>
            ${disabled.length ? `<span class="badge badge-accent">${disabled.length} désactivée(s) par OptiTech</span>` : ''}
          </div>
        ` : `<p class="muted small" style="margin:2px 0 0">Activez « Débogage réseau » (ou USB) dans Paramètres › Préférences de l'appareil › Options développeurs de votre TV.</p>`}
      </div>

      <div class="tabs">
        <button class="tab-btn ${tab === 0 ? 'active' : ''}" data-t="0">Débloat TV (${plan.length})</button>
        <button class="tab-btn ${tab === 1 ? 'active' : ''}" data-t="1">Fluidité, DNS & APK</button>
        <button class="tab-btn ${tab === 2 ? 'active' : ''}" data-t="2">Boutique TV libre</button>
        <button class="tab-btn ${tab === 3 ? 'active' : ''}" data-t="3">Télécommande & Apps</button>
      </div>

      ${tab === 0 ? `
        <div class="glass-card stack">
          <div class="row-between">
            <h3>Applications publicitaires et télémétrie détectées</h3>
            <div class="row-actions">
              ${disabled.length ? `<button class="btn btn-sm" id="tv-restore">Tout rétablir (${disabled.length})</button>` : ''}
              <button class="btn btn-primary btn-sm" id="tv-disable" ${!connected || !plan.length ? 'disabled' : ''}>Désactiver la sélection</button>
            </div>
          </div>
          <div class="item-list">
            ${plan.map((p) => `
              <label class="item-row" style="cursor:pointer">
                <input type="checkbox" class="tv-chk" data-pkg="${esc(p.package)}" ${p.selected ? 'checked' : ''} />
                <div class="item-main">
                  <div class="item-title">
                    <span>${esc(p.label)}</span>
                    <span class="badge badge-neutral">${esc(p.group)}</span>
                    ${p.recommended ? '<span class="badge badge-accent">Recommandé</span>' : ''}
                  </div>
                  <div class="item-desc">${esc(p.detail)}</div>
                </div>
              </label>
            `).join('') || `<p class="muted">${connected ? 'Aucune application superflue active détectée sur ce téléviseur.' : 'Connectez un téléviseur Android TV ci-dessus pour l’analyser.'}</p>`}
          </div>
        </div>
      ` : tab === 1 ? `
        <div class="grid-2">
          <div class="glass-card stack-sm">
            <h3>Vitesse des animations & cache</h3>
            <p class="muted small">Des animations à 0,5x rendent instantanément les menus de la TV plus réactifs.</p>
            <div class="row">
              <button class="btn btn-sm" data-tv-act="anim" data-v="0" ${!connected ? 'disabled' : ''}>0x (Instantané)</button>
              <button class="btn btn-sm" data-tv-act="anim" data-v="0.25" ${!connected ? 'disabled' : ''}>0,25x</button>
              <button class="btn btn-sm btn-primary" data-tv-act="anim" data-v="0.5" ${!connected ? 'disabled' : ''}>0,5x (Conseillé)</button>
              <button class="btn btn-sm btn-ghost" data-tv-act="anim" data-v="restore" ${!connected ? 'disabled' : ''}>1x (Origine)</button>
            </div>
            <div class="row mt-8">
              <button class="btn btn-sm" data-tv-act="trim_caches" ${!connected ? 'disabled' : ''}>Vider les caches TV</button>
              <button class="btn btn-sm" data-tv-act="freezer" data-v="enabled" ${!connected ? 'disabled' : ''}>Geler apps en cache (Shield)</button>
              <button class="btn btn-sm" data-tv-act="dexopt" ${!connected ? 'disabled' : ''}>Optimiser ART/DEX</button>
            </div>
          </div>
          <div class="glass-card stack-sm">
            <h3>DNS privé chiffré (anti-pub) & installation APK</h3>
            <div class="row">
              <button class="btn btn-sm btn-primary" data-tv-dns="dns.adguard-dns.com" ${!connected ? 'disabled' : ''}>AdGuard DNS</button>
              <button class="btn btn-sm" data-tv-dns="one.one.one.one" ${!connected ? 'disabled' : ''}>Cloudflare</button>
              <button class="btn btn-sm" data-tv-dns="dns.quad9.net" ${!connected ? 'disabled' : ''}>Quad9</button>
              <button class="btn btn-sm btn-ghost" data-tv-dns-mode="opportunistic" ${!connected ? 'disabled' : ''}>Automatique</button>
            </div>
            <div class="row mt-12">
              <button class="btn btn-sm" id="tv-apk-btn" ${!connected ? 'disabled' : ''}>${ico('download')} Installer un fichier .apk</button>
              <button class="btn btn-sm" data-tv-act="screenshot" ${!connected ? 'disabled' : ''}>Capture d'écran TV</button>
            </div>
          </div>
        </div>
      ` : tab === 2 ? `
        <div class="grid-3">
          ${st.foss_apps.map((a) => `
            <div class="glass-card stack-sm">
              <div class="row-between">
                <h3 style="margin:0">${esc(a.name)}</h3>
                <span class="badge badge-accent">${esc(a.hint)}</span>
              </div>
              <p class="muted small">${esc(a.desc)}</p>
              <div class="row-between" style="margin-top:auto">
                <span class="muted small">${esc(a.repo)}</span>
                <button class="btn btn-sm btn-primary" data-tv-foss="${esc(a.id)}" ${!connected ? 'disabled' : ''}>Installer 1-clic</button>
              </div>
            </div>
          `).join('')}
        </div>
      ` : `
        <div class="grid-2">
          <div class="glass-card stack-sm">
            <h3>Télécommande virtuelle</h3>
            <div class="remote-grid mt-8">
              ${[
                ['Accueil', 3], ['Retour', 4], ['Haut', 19], ['Bas', 20],
                ['Gauche', 21], ['Droite', 22], ['OK', 23], ['Play/Pause', 85],
                ['Vol +', 24], ['Vol −', 25], ['Muet', 164], ['Veille', 26],
              ].map(([lbl, code]) => `<button class="btn btn-sm" data-tv-key="${code}" ${!connected ? 'disabled' : ''}>${lbl}</button>`).join('')}
            </div>
          </div>
          <div class="glass-card stack-sm">
            <h3>Applications tierces (${thirdParty.length})</h3>
            <div class="item-list" style="max-height:300px;overflow-y:auto">
              ${thirdParty.map((pkg) => `
                <div class="item-row">
                  <span class="mono small">${esc(pkg)}</span>
                  <button class="btn btn-sm btn-ghost" data-tv-stop="${esc(pkg)}">Forcer l'arrêt</button>
                </div>
              `).join('') || '<p class="muted">Connectez le téléviseur pour lister ses applications tierces.</p>'}
            </div>
          </div>
        </div>
      `}
    `;
    hydrateIcons(root);
    root.querySelectorAll('.tab-btn').forEach((b) => (b.onclick = () => { tab = Number(b.dataset.t); render(); }));
    root.querySelectorAll('[data-pick-ip]').forEach((b) => (b.onclick = () => { hostInput = b.dataset.pickIp; document.getElementById('tv-host').value = hostInput; }));

    document.getElementById('tv-scan').onclick = async () => {
      const r = await runJob('Scan réseau Android TV', 'tv_scan');
      if (r.ok && r.result?.ips) { foundIps = r.result.ips; render(); }
    };
    document.getElementById('tv-pair-btn').onclick = async () => {
      await runJob('Appairage sans fil TV', 'tv_pair', {
        host: document.getElementById('tv-pair-host').value,
        code: document.getElementById('tv-pair-code').value,
      });
    };
    document.getElementById('tv-connect').onclick = async () => {
      hostInput = document.getElementById('tv-host').value;
      const r = await runJob('Connexion au téléviseur', 'tv_connect', { host: hostInput });
      if (r.ok && r.result) { App.tvSession = r.result; render(); }
    };
    const sc = document.getElementById('tv-scrcpy');
    if (sc) sc.onclick = () => runJob('Affichage écran TV (scrcpy)', 'tv_action', { action: 'scrcpy' });
    const dis = document.getElementById('tv-disable');
    if (dis) {
      dis.onclick = async () => {
        const pkgs = Array.from(root.querySelectorAll('.tv-chk:checked')).map((c) => c.dataset.pkg);
        if (!pkgs.length) return;
        const r = await runJob('Allègement du téléviseur', 'tv_disable', { packages: pkgs });
        if (r.ok && r.result && App.tvSession) {
          App.tvSession.plan = r.result.plan;
          App.tvSession.disabled = r.result.disabled;
          render();
        }
      };
    }
    const rst = document.getElementById('tv-restore');
    if (rst) {
      rst.onclick = async () => {
        const r = await runJob('Rétablissement TV', 'tv_restore_all');
        if (r.ok && r.result && App.tvSession) {
          App.tvSession.plan = r.result.plan;
          App.tvSession.disabled = [];
          render();
        }
      };
    }
    root.querySelectorAll('[data-tv-act]').forEach((b) => (b.onclick = () => runJob('Action TV', 'tv_action', { action: b.dataset.tvAct, value: b.dataset.v || '' })));
    root.querySelectorAll('[data-tv-dns]').forEach((b) => (b.onclick = () => runJob('DNS privé TV', 'tv_action', { action: 'dns', value: 'hostname', value2: b.dataset.tvDns })));
    root.querySelectorAll('[data-tv-dns-mode]').forEach((b) => (b.onclick = () => runJob('DNS privé TV', 'tv_action', { action: 'dns', value: b.dataset.tvDnsMode })));
    root.querySelectorAll('[data-tv-foss]').forEach((b) => (b.onclick = () => runJob('Installation TV libre', 'tv_action', { action: 'install_foss', value: b.dataset.tvFoss })));
    root.querySelectorAll('[data-tv-key]').forEach((b) => (b.onclick = () => api('tv_action', { action: 'key', value: b.dataset.tvKey }).then(() => toast('Touche envoyée.'))));
    root.querySelectorAll('[data-tv-stop]').forEach((b) => (b.onclick = () => runJob('Arrêt forcé', 'tv_action', { action: 'force_stop', value: b.dataset.tvStop })));
    const apkBtn = document.getElementById('tv-apk-btn');
    if (apkBtn) {
      apkBtn.onclick = async () => {
        const p = await api('pick_file', { title: 'Choisir un fichier APK', ext: 'apk' });
        if (p.path) await runJob('Installation APK', 'tv_action', { action: 'install_apk', value: p.path });
      };
    }
  };
  render();
};

// ─────────────────────────── 8. TÉLÉPHONE (ANDROID) ───────────────────────────
App.pages.phone = async function (root, initialTab = 0) {
  const st = await api('phone_state');
  let tab = initialTab;
  let tierFilter = 'all';
  let hostInput = '';

  const render = () => {
    const sess = App.phoneSession;
    const info = sess?.info || st.info;
    const connected = !!sess || st.connected;
    const plan = sess?.plan || [];
    const disabled = sess?.disabled || st.disabled || [];
    const thirdParty = sess?.third_party || [];
    const visiblePlan = tierFilter === 'all' ? plan : plan.filter((x) => x.tier === tierFilter);

    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">Optimiseur de smartphone Android</h1>
          <p class="page-sub">Catalogue UAD-NG de ${st.catalog_count} paquets par niveaux · appels, SMS, clavier, caméra et Play Store strictement protégés · 100 % réversible.</p>
        </div>
        ${connected ? `
          <div class="row-actions">
            <button class="btn btn-sm" id="ph-wifi">${ico('wifi')} Passer en Wi-Fi</button>
            <button class="btn btn-sm" id="ph-scrcpy">${ico('monitor')} scrcpy</button>
            <button class="btn btn-sm" id="ph-scrcpy-off">scrcpy écran éteint</button>
          </div>
        ` : ''}
      </div>

      <div class="glass-card stack-sm mb-12">
        <div class="row">
          <input type="text" id="ph-host" class="input-grow" placeholder="Vide pour câble USB, ou IP:port en Wi-Fi (ex. 192.168.1.25:5555)" value="${esc(hostInput)}" />
          <button class="btn btn-primary" id="ph-connect">${ico('smartphone')} Connecter</button>
        </div>
        <div class="row">
          <input type="text" id="ph-pair-host" placeholder="Appairage sans fil Android 11+ (IP:port)" style="width:240px" />
          <input type="text" id="ph-pair-code" placeholder="Code 6 chiffres" style="width:140px" />
          <button class="btn btn-sm" id="ph-pair-btn">Appairer</button>
        </div>
        ${info ? `
          <div class="row mt-8">
            <span class="badge badge-ok">Connecté : ${esc(info.name)}</span>
            <span class="badge badge-neutral">Android ${esc(info.android)} (SDK ${info.sdk})</span>
            ${info.battery_text ? `<span class="badge badge-info">Batterie ${esc(info.battery_text)}</span>` : ''}
            ${info.resolution ? `<span class="badge badge-neutral">${esc(info.resolution)}</span>` : ''}
            ${disabled.length ? `<span class="badge badge-accent">${disabled.length} allégée(s)</span>` : ''}
          </div>
        ` : `<p class="muted small" style="margin:2px 0 0">Branchez en USB (Débogage USB activé) ou appairez en Wi-Fi via Options développeurs › Débogage sans fil.</p>`}
      </div>

      <div class="tabs">
        <button class="tab-btn ${tab === 0 ? 'active' : ''}" data-t="0">Débloat UAD-NG (${plan.length})</button>
        <button class="tab-btn ${tab === 1 ? 'active' : ''}" data-t="1">Fluidité, DNS & ART</button>
        <button class="tab-btn ${tab === 2 ? 'active' : ''}" data-t="2">Apps libres & Shizuku</button>
        <button class="tab-btn ${tab === 3 ? 'active' : ''}" data-t="3">Apps tierces (${thirdParty.length})</button>
      </div>

      ${tab === 0 ? `
        <div class="glass-card stack">
          <div class="row-between">
            <div class="pills">
              ${[['all', 'Tous'], ['Recommandé', 'Recommandé'], ['Optionnel', 'Optionnel'], ['Avancé', 'Avancé']].map(([k, l]) =>
                `<button class="pill ${tierFilter === k ? 'active' : ''}" data-tier="${k}">${l}</button>`
              ).join('')}
            </div>
            <div class="row-actions">
              ${disabled.length ? `<button class="btn btn-sm" id="ph-restore">Tout rétablir (${disabled.length})</button>` : ''}
              <button class="btn btn-primary btn-sm" id="ph-disable" ${!connected || !visiblePlan.length ? 'disabled' : ''}>Alléger la sélection</button>
            </div>
          </div>
          <div class="item-list">
            ${visiblePlan.map((p) => `
              <label class="item-row" style="cursor:pointer">
                <input type="checkbox" class="ph-chk" data-pkg="${esc(p.package)}" ${p.selected ? 'checked' : ''} />
                <div class="item-main">
                  <div class="item-title">
                    <span>${esc(p.label)}</span>
                    <span class="badge ${p.tier === 'Recommandé' ? 'badge-ok' : p.tier === 'Avancé' ? 'badge-warn' : 'badge-neutral'}">${esc(p.tier)}</span>
                    <span class="badge badge-neutral">${esc(p.group)}</span>
                  </div>
                  <div class="item-desc">${esc(p.detail)}</div>
                </div>
              </label>
            `).join('') || `<p class="muted">${connected ? 'Aucun bloatware détecté dans ce filtre.' : 'Connectez un smartphone Android ci-dessus pour l’analyser.'}</p>`}
          </div>
        </div>
      ` : tab === 1 ? `
        <div class="grid-2">
          <div class="glass-card stack-sm">
            <h3>Fluidité & compilation ART/DEX</h3>
            <div class="row">
              <button class="btn btn-sm" data-ph-act="anim" data-v="0" ${!connected ? 'disabled' : ''}>0x</button>
              <button class="btn btn-sm" data-ph-act="anim" data-v="0.25" ${!connected ? 'disabled' : ''}>0,25x</button>
              <button class="btn btn-sm btn-primary" data-ph-act="anim" data-v="0.5" ${!connected ? 'disabled' : ''}>0,5x (Conseillé)</button>
              <button class="btn btn-sm btn-ghost" data-ph-act="anim" data-v="restore" ${!connected ? 'disabled' : ''}>1x (Origine)</button>
            </div>
            <div class="row mt-8">
              <button class="btn btn-sm" data-ph-act="trim_caches" ${!connected ? 'disabled' : ''}>Vider les caches</button>
              <button class="btn btn-sm" data-ph-act="dexopt" ${!connected ? 'disabled' : ''}>Optimiser ART/DEX</button>
              <button class="btn btn-sm" data-ph-act="screenshot" ${!connected ? 'disabled' : ''}>Capture d'écran</button>
            </div>
          </div>
          <div class="glass-card stack-sm">
            <h3>DNS privé chiffré & APK</h3>
            <div class="row">
              <button class="btn btn-sm btn-primary" data-ph-dns="dns.adguard-dns.com" ${!connected ? 'disabled' : ''}>AdGuard DNS</button>
              <button class="btn btn-sm" data-ph-dns="one.one.one.one" ${!connected ? 'disabled' : ''}>Cloudflare</button>
              <button class="btn btn-sm" data-ph-dns="dns.quad9.net" ${!connected ? 'disabled' : ''}>Quad9</button>
              <button class="btn btn-sm btn-ghost" data-ph-dns-mode="opportunistic" ${!connected ? 'disabled' : ''}>Automatique</button>
            </div>
            <div class="row mt-12">
              <button class="btn btn-sm" id="ph-apk-btn" ${!connected ? 'disabled' : ''}>${ico('download')} Installer un .apk</button>
            </div>
          </div>
        </div>
      ` : tab === 2 ? `
        <div class="stack">
          <div class="glass-card row-between">
            <div>
              <h3>Démarrer Shizuku en 1 clic (sans root)</h3>
              <p class="muted small" style="margin:0">Lance le service Shizuku par ADB pour utiliser Canta et vos outils système directement sur le téléphone.</p>
            </div>
            <button class="btn btn-primary" data-ph-act="shizuku" ${!connected ? 'disabled' : ''}>${ico('zap')} Démarrer Shizuku</button>
          </div>
          <div class="grid-3">
            ${st.foss_apps.map((a) => `
              <div class="glass-card stack-sm">
                <div class="row-between">
                  <h3 style="margin:0">${esc(a.name)}</h3>
                  <span class="badge badge-accent">${esc(a.hint)}</span>
                </div>
                <p class="muted small">${esc(a.desc)}</p>
                <div class="row-between" style="margin-top:auto">
                  <span class="muted small">${esc(a.repo)}</span>
                  <button class="btn btn-sm btn-primary" data-ph-foss="${esc(a.id)}" ${!connected ? 'disabled' : ''}>Installer 1-clic</button>
                </div>
              </div>
            `).join('')}
          </div>
        </div>
      ` : `
        <div class="glass-card stack-sm">
          <h3>Applications installées par l'utilisateur (${thirdParty.length})</h3>
          <div class="item-list" style="max-height:380px;overflow-y:auto">
            ${thirdParty.map((pkg) => `
              <div class="item-row">
                <span class="mono small">${esc(pkg)}</span>
                <button class="btn btn-sm btn-ghost" data-ph-stop="${esc(pkg)}">Forcer l'arrêt</button>
              </div>
            `).join('') || '<p class="muted">Connectez un smartphone pour afficher ses applications tierces.</p>'}
          </div>
        </div>
      `}
    `;
    hydrateIcons(root);
    root.querySelectorAll('.tab-btn').forEach((b) => (b.onclick = () => { tab = Number(b.dataset.t); render(); }));
    root.querySelectorAll('[data-tier]').forEach((b) => (b.onclick = () => { tierFilter = b.dataset.tier; render(); }));

    document.getElementById('ph-pair-btn').onclick = () => runJob('Appairage sans fil', 'phone_pair', {
      host: document.getElementById('ph-pair-host').value,
      code: document.getElementById('ph-pair-code').value,
    });
    document.getElementById('ph-connect').onclick = async () => {
      hostInput = document.getElementById('ph-host').value;
      const r = await runJob('Connexion au smartphone', 'phone_connect', { host: hostInput });
      if (r.ok && r.result) { App.phoneSession = r.result; render(); }
    };
    const bw = document.getElementById('ph-wifi');
    if (bw) bw.onclick = () => runJob('Passage en Wi-Fi ADB', 'phone_action', { action: 'tcpip' });
    const bs = document.getElementById('ph-scrcpy');
    if (bs) bs.onclick = () => runJob('scrcpy', 'phone_action', { action: 'scrcpy', value: 'on' });
    const bso = document.getElementById('ph-scrcpy-off');
    if (bso) bso.onclick = () => runJob('scrcpy (écran éteint)', 'phone_action', { action: 'scrcpy', value: 'off' });

    const dis = document.getElementById('ph-disable');
    if (dis) {
      dis.onclick = async () => {
        const pkgs = Array.from(root.querySelectorAll('.ph-chk:checked')).map((c) => c.dataset.pkg);
        if (!pkgs.length) return;
        const r = await runJob('Débloatage smartphone', 'phone_disable', { packages: pkgs });
        if (r.ok && r.result && App.phoneSession) {
          App.phoneSession.plan = r.result.plan;
          App.phoneSession.disabled = r.result.disabled;
          render();
        }
      };
    }
    const rst = document.getElementById('ph-restore');
    if (rst) {
      rst.onclick = async () => {
        const r = await runJob('Rétablissement téléphone', 'phone_restore_all');
        if (r.ok && r.result && App.phoneSession) {
          App.phoneSession.plan = r.result.plan;
          App.phoneSession.disabled = [];
          render();
        }
      };
    }
    root.querySelectorAll('[data-ph-act]').forEach((b) => (b.onclick = () => runJob('Action smartphone', 'phone_action', { action: b.dataset.phAct, value: b.dataset.v || '' })));
    root.querySelectorAll('[data-ph-dns]').forEach((b) => (b.onclick = () => runJob('DNS privé', 'phone_action', { action: 'dns', value: 'hostname', value2: b.dataset.phDns })));
    root.querySelectorAll('[data-ph-dns-mode]').forEach((b) => (b.onclick = () => runJob('DNS privé', 'phone_action', { action: 'dns', value: b.dataset.phDnsMode })));
    root.querySelectorAll('[data-ph-foss]').forEach((b) => (b.onclick = () => runJob('Installation libre', 'phone_action', { action: 'install_foss', value: b.dataset.phFoss })));
    root.querySelectorAll('[data-ph-stop]').forEach((b) => (b.onclick = () => runJob('Arrêt forcé', 'phone_action', { action: 'force_stop', value: b.dataset.phStop })));
    const apkBtn = document.getElementById('ph-apk-btn');
    if (apkBtn) {
      apkBtn.onclick = async () => {
        const p = await api('pick_file', { title: 'Choisir un fichier APK', ext: 'apk' });
        if (p.path) await runJob('Installation APK', 'phone_action', { action: 'install_apk', value: p.path });
      };
    }
  };
  render();
};

// ─────────────────────────── 9. RÉINSTALLER (PROFIL PC) ───────────────────────────
App.pages.reinstall = async function (root) {
  let plan = [];
  let importLabel = '';

  const render = () => {
    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">Réinstaller ou migrer un PC</h1>
          <p class="page-sub">Emportez vos réglages, vos logiciels winget, votre démarrage et vos apps à écarter dans un fichier JSON lisible sans donnée personnelle.</p>
        </div>
      </div>

      <div class="grid-2 mb-12">
        <div class="glass-card stack-sm">
          <h3>Exporter ce PC</h3>
          <p class="muted small">Enregistre un instantané de vos réglages, programmes coupés au démarrage et logiciels winget.</p>
          <div class="row-actions mt-8">
            <button class="btn btn-primary" id="re-export">${ico('download')} Exporter le profil (.json)</button>
            <button class="btn btn-ghost" id="re-drivers">Sauvegarder les pilotes (Outils)</button>
          </div>
        </div>
        <div class="glass-card stack-sm">
          <h3>Importer sur un Windows neuf</h3>
          <p class="muted small">${importLabel ? esc(importLabel) : 'Compare un profil à ce PC et vous laisse cocher exactement ce qui doit être appliqué.'}</p>
          <div class="row-actions mt-8">
            <button class="btn btn-primary" id="re-import">${ico('folder')} Ouvrir un profil (.json)</button>
          </div>
        </div>
      </div>

      ${plan.length ? `
        <div class="glass-card stack">
          <div class="row-between">
            <div>
              <h3>Plan d'import (${plan.length} changements possibles)</h3>
              <label class="chk-inline small"><input type="checkbox" id="re-rp" ${App.boot?.is_admin ? 'checked' : 'disabled'} /> Créer un point de restauration</label>
            </div>
            <button class="btn btn-primary" id="re-apply">Appliquer la sélection</button>
          </div>
          <div class="item-list">
            ${plan.map((r, idx) => `
              <label class="item-row" style="cursor:pointer">
                <input type="checkbox" class="re-chk" data-idx="${idx}" ${r.selected ? 'checked' : ''} ${r.available ? '' : 'disabled'} />
                <div class="item-main">
                  <div class="item-title">
                    <span>${esc(r.label)}</span>
                    <span class="badge badge-neutral">${esc(r.group)}</span>
                  </div>
                  <div class="item-desc">${esc(r.note)}</div>
                </div>
              </label>
            `).join('')}
          </div>
        </div>
      ` : ''}
    `;
    hydrateIcons(root);
    document.getElementById('re-drivers').onclick = () => navigate('tools');
    document.getElementById('re-export').onclick = async () => {
      const name = `OptiTech-profil-${App.boot?.machine || 'PC'}.json`;
      const p = await api('pick_save', { title: 'Enregistrer le profil', ext: 'json', default_name: name });
      if (p.path) await runJob('Export du profil PC', 'profile_export', { path: p.path });
    };
    document.getElementById('re-import').onclick = async () => {
      const p = await api('pick_file', { title: 'Ouvrir un profil OptiTech', ext: 'json' });
      if (!p.path) return;
      const r = await runJob('Analyse du profil', 'profile_import', { path: p.path });
      if (r.ok && r.result) {
        plan = r.result.plan || [];
        importLabel = `Profil chargé (${r.result.machine || 'PC'})`;
        render();
      }
    };
    const appBtn = document.getElementById('re-apply');
    if (appBtn) {
      appBtn.onclick = async () => {
        root.querySelectorAll('.re-chk').forEach((c) => { plan[Number(c.dataset.idx)].selected = c.checked; });
        const n = plan.filter((x) => x.selected && x.available).length;
        if (!n) return;
        const ok = await confirmModal({ title: 'Appliquer ce profil ?', body: `${n} changement(s) vont être appliqués.`, okLabel: 'Appliquer' });
        if (!ok) return;
        await runJob('Application du profil', 'profile_apply', { rows: plan, restore_point: document.getElementById('re-rp').checked });
        plan = [];
        render();
      };
    }
  };
  render();
};

// ─────────────────────────── 10. USB ET ISO ───────────────────────────
App.pages.usb = async function (root, initialTab = 0) {
  root.innerHTML = `<div class="loading-center"><div class="spinner"></div></div>`;
  let includeExt = false;
  let data = await api('usb_data', { include_external: includeExt });
  let tab = initialTab;
  let flashImg = '';
  let isoProbeDesc = '';
  let customIso = '';
  let customEditions = [];
  let multiImages = [];
  let esdFiles = [];
  let esdLangs = [];
  let hashResult = null;

  const render = () => {
    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">USB, ISO & Dual-boot Linux</h1>
          <p class="page-sub">Liste blanche stricte USB/SD uniquement (jamais le disque système), re-vérification matérielle avant écriture et confirmation « EFFACER ».</p>
        </div>
        <button class="btn btn-sm" id="usb-refresh">${ico('refresh')} Actualiser les clés</button>
      </div>

      <div class="tabs">
        ${['Clé bootable', 'Créer ISO', 'ISO personnalisée', 'Multiboot (Ventoy)', 'Télécharger Windows', 'Vérifier SHA-256', 'Linux sans USB (Hop)'].map((lbl, i) =>
          `<button class="tab-btn ${tab === i ? 'active' : ''}" data-t="${i}">${lbl}</button>`
        ).join('')}
      </div>

      ${tab === 0 ? `
        <div class="glass-card stack">
          <div class="row">
            <input type="text" id="fl-img" class="input-grow" placeholder="Image ISO / IMG…" value="${esc(flashImg)}" />
            <button class="btn" id="fl-pick">${ico('folder')} Choisir une image</button>
          </div>
          ${isoProbeDesc ? `<div class="badge badge-info">${esc(isoProbeDesc)}</div>` : ''}
          <div class="row">
            <select id="fl-disk" class="input-grow">
              ${data.disks.map((d, i) => `<option value="${i}">${esc(d.display)}</option>`).join('') || '<option value="">Aucune clé USB détectée</option>'}
            </select>
            <label class="chk-inline small"><input type="checkbox" id="fl-ext" ${includeExt ? 'checked' : ''} /> Inclure disques USB externes</label>
          </div>
          <div class="row">
            <label class="chk-inline"><input type="radio" name="flmode" value="mbr" checked /> Windows (UEFI + BIOS)</label>
            <label class="chk-inline"><input type="radio" name="flmode" value="gpt" /> Windows UEFI seul (GPT)</label>
            <label class="chk-inline"><input type="radio" name="flmode" value="raw" /> Image brute / Linux (DD)</label>
          </div>
          <div class="grid-2">
            <label class="chk-inline"><input type="checkbox" id="u-hw" /> Lever les blocages TPM / Secure Boot / RAM (Win11)</label>
            <label class="chk-inline"><input type="checkbox" id="u-nro" /> Passer le compte Microsoft obligatoire (BypassNRO)</label>
            <label class="chk-inline"><input type="checkbox" id="u-bl" /> Empêcher le chiffrement BitLocker auto</label>
            <label class="chk-inline"><input type="checkbox" id="u-priv" /> Répondre « Non » aux questions de confidentialité</label>
            <label class="chk-inline"><input type="checkbox" id="fl-copy" checked /> Copier OptiTech + Kit de secours sur la clé</label>
            <label class="chk-inline"><input type="checkbox" id="fl-ver" checked /> Vérifier les fichiers de démarrage après écriture</label>
          </div>
          <div class="row">
            <input type="text" id="u-acct" placeholder="Compte local à créer (optionnel, ex. Paul)" style="width:280px" />
            <button class="btn btn-danger" id="fl-go" ${!data.is_admin || !data.disks.length ? 'disabled' : ''}>${ico('usb')} Effacer et créer la clé</button>
          </div>
        </div>
      ` : tab === 1 ? `
        <div class="glass-card stack">
          <h3>Créer une image ISO (IMAPI2 intégré à Windows)</h3>
          <div class="row">
            <input type="text" id="iso-src" class="input-grow" placeholder="Dossier source…" />
            <button class="btn" id="iso-pick-src">Dossier</button>
          </div>
          <div class="row">
            <input type="text" id="iso-out" class="input-grow" placeholder="Fichier .iso de sortie…" />
            <button class="btn" id="iso-pick-out">Enregistrer sous…</button>
          </div>
          <div class="row">
            <input type="text" id="iso-lbl" value="WINDOWS_OPTITECH" placeholder="Nom de volume" />
            <label class="chk-inline"><input type="checkbox" id="iso-np" /> Démarrer sans « Appuyez sur une touche »</label>
            <button class="btn btn-primary" id="iso-go">Créer l'ISO</button>
          </div>
        </div>
      ` : tab === 2 ? `
        <div class="glass-card stack">
          <h3>ISO Windows personnalisée (édition unique, sans bloatware, pilotes injectés)</h3>
          <div class="row">
            <input type="text" id="ci-src" class="input-grow" value="${esc(customIso)}" placeholder="ISO Windows source…" />
            <button class="btn" id="ci-pick">Choisir ISO</button>
            <button class="btn btn-primary" id="ci-read" ${!data.is_admin ? 'disabled' : ''}>Lire les éditions</button>
          </div>
          <div class="row">
            <select id="ci-ed" class="input-grow">
              ${customEditions.map((e) => `<option value="${e.index}">${e.index} — ${esc(e.name)}</option>`).join('') || '<option value="1">Lisez d’abord les éditions de l’ISO</option>'}
            </select>
            <input type="text" id="ci-out" class="input-grow" placeholder="Chemin ISO personnalisée de sortie…" />
            <button class="btn" id="ci-pick-out">Sortie</button>
          </div>
          <div class="row">
            <label class="chk-inline"><input type="checkbox" id="ci-bloat" checked /> Retirer les apps préinstallées de l'image</label>
            <label class="chk-inline"><input type="checkbox" id="ci-drv" /> Injecter les pilotes de ce PC</label>
            <label class="chk-inline"><input type="checkbox" id="ci-opti" checked /> Inclure OptiTech + Kit de secours</label>
          </div>
          <div><button class="btn btn-primary" id="ci-go" ${!data.is_admin ? 'disabled' : ''}>Générer l'ISO personnalisée</button></div>
        </div>
      ` : tab === 3 ? `
        <div class="glass-card stack">
          <h3>Clé multiboot Ventoy (plusieurs ISO Windows/Linux sur une seule clé)</h3>
          <div class="row">
            <select id="mb-disk" class="input-grow">
              ${data.disks.map((d, i) => `<option value="${i}">${esc(d.display)}</option>`).join('') || '<option value="">Aucune clé USB détectée</option>'}
            </select>
            <label class="chk-inline"><input type="checkbox" id="mb-gpt" checked /> Table GPT (UEFI)</label>
            <button class="btn" id="mb-add">Ajouter des ISO (${multiImages.length})</button>
          </div>
          ${multiImages.length ? `<div class="muted small">${multiImages.map((p) => esc(p.split(/[\\/]/).pop())).join(' · ')}</div>` : ''}
          <div class="row-actions">
            <button class="btn btn-danger" id="mb-new" ${!data.is_admin || !data.disks.length ? 'disabled' : ''}>Installer Ventoy (efface la clé)</button>
            ${data.ventoy_keys.length ? `
              <select id="mb-existing">${data.ventoy_keys.map((k) => `<option value="${esc(k)}">Clé Ventoy ${esc(k)}</option>`).join('')}</select>
              <button class="btn btn-primary" id="mb-copy" ${!multiImages.length ? 'disabled' : ''}>Ajouter sur la clé Ventoy</button>
            ` : ''}
          </div>
        </div>
      ` : tab === 4 ? `
        <div class="glass-card stack">
          <h3>Télécharger Windows 11 / 10 officiel (catalogue Microsoft ESD + SHA-1)</h3>
          <div class="row">
            <select id="wd-prod">${data.products.map((p) => `<option value="${esc(p.id)}">${esc(p.name)}</option>`).join('')}</select>
            <button class="btn btn-primary" id="wd-read">Lire le catalogue Microsoft</button>
          </div>
          ${esdLangs.length ? `
            <div class="row">
              <select id="wd-lang">${esdLangs.map((l) => `<option value="${esc(l.code)}" ${l.code === 'fr-fr' ? 'selected' : ''}>${esc(l.name)}</option>`).join('')}</select>
              <select id="wd-arch"><option value="x64">x64</option><option value="x86">x86</option></select>
              <label class="chk-inline"><input type="checkbox" id="wd-hp" checked /> Famille et Pro uniquement (ISO plus légère)</label>
            </div>
            <div class="row">
              <input type="text" id="wd-out" class="input-grow" placeholder="Où enregistrer l'ISO Windows…" />
              <button class="btn" id="wd-pick">Enregistrer sous…</button>
              <button class="btn btn-primary" id="wd-go" ${!data.is_admin ? 'disabled' : ''}>Télécharger & créer l'ISO</button>
            </div>
          ` : '<p class="muted small">Lisez d’abord le catalogue officiel de Microsoft en HTTPS (aucune clé ni compte requis).</p>'}
        </div>
      ` : tab === 5 ? `
        <div class="glass-card stack">
          <h3>Vérifier l'intégrité d'un fichier (SHA-256)</h3>
          <div class="row">
            <input type="text" id="hs-file" class="input-grow" placeholder="Fichier ISO ou programme à vérifier…" />
            <button class="btn" id="hs-pick">Choisir</button>
          </div>
          <div class="row">
            <input type="text" id="hs-exp" class="input-grow mono" placeholder="Empreinte SHA-256 attendue (optionnel)" />
            <button class="btn btn-primary" id="hs-go">Calculer SHA-256</button>
          </div>
          ${hashResult ? `
            <div class="item-row">
              <div class="item-main">
                <div class="mono">${esc(hashResult.sha256)}</div>
              </div>
              ${hashResult.matches === true ? '<span class="badge badge-ok">Identique</span>' : hashResult.matches === false ? '<span class="badge badge-bad">Différente !</span>' : ''}
            </div>
          ` : ''}
        </div>
      ` : `
        <div class="glass-card stack">
          <div class="row-between">
            <div>
              <h3>Installer Linux en dual-boot sans clé USB (Hop)</h3>
              <p class="muted small" style="margin:0">Hop (Arjun-Ingole/hop) prépare une partition de démarrage UEFI directement depuis Windows.</p>
            </div>
            <div class="row-actions">
              <button class="btn btn-sm" id="hop-dm">Gestion des disques</button>
              <button class="btn btn-sm btn-ghost" id="hop-gh">${ico('external')} GitHub</button>
              <button class="btn btn-primary btn-sm" id="hop-go">${data.hop_exe ? 'Lancer Hop' : 'Télécharger & lancer Hop'}</button>
            </div>
          </div>
          <div class="item-list">
            ${data.hop_checks.map((c) => `
              <div class="item-row">
                <div class="item-main">
                  <div class="item-title"><span class="badge badge-${esc(c.level)}">${c.level.toUpperCase()}</span> ${esc(c.title)}</div>
                  <div class="item-desc">${esc(c.detail)}</div>
                </div>
              </div>
            `).join('')}
          </div>
        </div>
      `}
    `;
    hydrateIcons(root);
    root.querySelectorAll('.tab-btn').forEach((b) => (b.onclick = () => { tab = Number(b.dataset.t); render(); }));
    document.getElementById('usb-refresh').onclick = async () => {
      data = await api('usb_data', { include_external: includeExt });
      render();
      toast('Liste USB actualisée.');
    };

    if (tab === 0) {
      document.getElementById('fl-ext').onchange = async (e) => {
        includeExt = e.target.checked;
        data = await api('usb_data', { include_external: includeExt });
        render();
      };
      document.getElementById('fl-pick').onclick = async () => {
        const p = await api('pick_file', { title: 'Choisir une image ISO ou IMG', ext: 'iso,img' });
        if (p.path) {
          flashImg = p.path;
          try { isoProbeDesc = (await api('usb_inspect_iso', { path: p.path })).description; } catch { isoProbeDesc = ''; }
          render();
        }
      };
      document.getElementById('fl-go').onclick = async () => {
        const idx = Number(document.getElementById('fl-disk').value);
        const disk = data.disks[idx];
        const img = document.getElementById('fl-img').value.trim();
        if (!disk || !img) { toast('Choisissez une image et une clé USB.', 'warn'); return; }
        const ok = await confirmModal({
          title: `Effacer ${disk.model} ?`,
          body: `Tout le contenu de ${disk.display} sera définitivement effacé.`,
          okLabel: 'Effacer et créer la clé',
          danger: true,
          typeWord: 'EFFACER',
        });
        if (!ok) return;
        const mode = root.querySelector('input[name="flmode"]:checked').value;
        await runJob('Création de la clé USB bootable', 'usb_flash', {
          image: img,
          disk,
          mode,
          verify: document.getElementById('fl-ver').checked,
          copy_optitech: document.getElementById('fl-copy').checked,
          unattend: {
            bypass_hardware: document.getElementById('u-hw').checked,
            bypass_online_account: document.getElementById('u-nro').checked,
            local_account: document.getElementById('u-acct').value.trim(),
            no_bitlocker: document.getElementById('u-bl').checked,
            skip_privacy: document.getElementById('u-priv').checked,
            use_current_locale: true,
          },
        });
      };
    } else if (tab === 1) {
      document.getElementById('iso-pick-src').onclick = async () => { const p = await api('pick_folder', { title: 'Dossier source' }); if (p.path) document.getElementById('iso-src').value = p.path; };
      document.getElementById('iso-pick-out').onclick = async () => { const p = await api('pick_save', { title: 'Enregistrer l’ISO', ext: 'iso', default_name: 'OptiTech.iso' }); if (p.path) document.getElementById('iso-out').value = p.path; };
      document.getElementById('iso-go').onclick = () => runJob('Création ISO', 'usb_create_iso', {
        src_dir: document.getElementById('iso-src').value,
        out_iso: document.getElementById('iso-out').value,
        label: document.getElementById('iso-lbl').value,
        no_prompt: document.getElementById('iso-np').checked,
      });
    } else if (tab === 2) {
      document.getElementById('ci-pick').onclick = async () => { const p = await api('pick_file', { title: 'ISO Windows', ext: 'iso' }); if (p.path) { customIso = p.path; document.getElementById('ci-src').value = p.path; } };
      document.getElementById('ci-pick-out').onclick = async () => { const p = await api('pick_save', { title: 'ISO personnalisée', ext: 'iso', default_name: 'Windows-OptiTech.iso' }); if (p.path) document.getElementById('ci-out').value = p.path; };
      document.getElementById('ci-read').onclick = async () => {
        customIso = document.getElementById('ci-src').value;
        if (!customIso) return;
        const r = await runJob('Lecture des éditions', 'usb_read_editions', { iso: customIso });
        if (r.ok && r.result?.editions) { customEditions = r.result.editions; render(); }
      };
      document.getElementById('ci-go').onclick = () => runJob('ISO personnalisée', 'usb_custom_iso', {
        source_iso: document.getElementById('ci-src').value,
        out_iso: document.getElementById('ci-out').value,
        work_dir: App.boot?.data_dir || '',
        edition_index: Number(document.getElementById('ci-ed').value) || 1,
        remove_bloat: document.getElementById('ci-bloat').checked,
        inject_drivers: document.getElementById('ci-drv').checked,
        copy_optitech: document.getElementById('ci-opti').checked,
        unattend: { bypass_hardware: false, bypass_online_account: false, local_account: '', no_bitlocker: false, skip_privacy: false, use_current_locale: true },
      });
    } else if (tab === 3) {
      document.getElementById('mb-add').onclick = async () => {
        const p = await api('pick_file', { title: 'Ajouter des ISO', ext: 'iso,img,wim', multi: true });
        if (p.paths?.length) { multiImages = [...new Set([...multiImages, ...p.paths])]; render(); }
      };
      document.getElementById('mb-new').onclick = async () => {
        const disk = data.disks[Number(document.getElementById('mb-disk').value)];
        if (!disk) return;
        const ok = await confirmModal({
          title: `Effacer ${disk.model} ?`,
          body: `Tout le contenu de ${disk.display} sera effacé et remplacé par Ventoy.`,
          okLabel: 'Effacer et installer Ventoy',
          danger: true,
          typeWord: 'EFFACER',
        });
        if (!ok) return;
        await runJob('Clé multiboot Ventoy', 'usb_multiboot_install', { disk, gpt: document.getElementById('mb-gpt').checked, images: multiImages });
      };
      const cp = document.getElementById('mb-copy');
      if (cp) cp.onclick = () => runJob('Ajout d’ISO sur Ventoy', 'usb_multiboot_add', { root: document.getElementById('mb-existing').value, images: multiImages });
    } else if (tab === 4) {
      document.getElementById('wd-read').onclick = async () => {
        const r = await runJob('Catalogue Microsoft', 'usb_win_catalog', { product_id: document.getElementById('wd-prod').value });
        if (r.ok && r.result) { esdFiles = r.result.files || []; esdLangs = r.result.languages || []; render(); }
      };
      const wp = document.getElementById('wd-pick');
      if (wp) wp.onclick = async () => { const p = await api('pick_save', { title: 'Enregistrer l’ISO', ext: 'iso', default_name: 'Windows11-fr-x64.iso' }); if (p.path) document.getElementById('wd-out').value = p.path; };
      const wg = document.getElementById('wd-go');
      if (wg) wg.onclick = () => runJob('Téléchargement Windows', 'usb_win_download', {
        lang: document.getElementById('wd-lang').value,
        arch: document.getElementById('wd-arch').value,
        label: document.getElementById('wd-prod').value === 'win10' ? 'Windows10' : 'Windows11',
        out_iso: document.getElementById('wd-out').value,
        home_pro_only: document.getElementById('wd-hp').checked,
      });
    } else if (tab === 5) {
      document.getElementById('hs-pick').onclick = async () => { const p = await api('pick_file', { title: 'Fichier à vérifier' }); if (p.path) document.getElementById('hs-file').value = p.path; };
      document.getElementById('hs-go').onclick = async () => {
        const f = document.getElementById('hs-file').value.trim();
        if (!f) return;
        const r = await runJob('Calcul SHA-256', 'usb_hash', { path: f, expected: document.getElementById('hs-exp').value });
        if (r.ok && r.result) { hashResult = r.result; render(); }
      };
    } else if (tab === 6) {
      document.getElementById('hop-dm').onclick = () => api('open_url', { url: 'diskmgmt.msc' });
      document.getElementById('hop-gh').onclick = () => api('open_url', { url: 'https://github.com/Arjun-Ingole/hop' });
      document.getElementById('hop-go').onclick = () => runJob('Hop (Linux sans USB)', 'usb_hop_launch');
    }
  };
  render();
};

// ─────────────────────────── 11. DIAGNOSTIC ───────────────────────────
App.pages.diagnostic = async function (root) {
  root.innerHTML = `<div class="loading-center"><div class="spinner"></div><p class="muted">Lecture des capteurs, disques et stabilité…</p></div>`;
  const data = await api('diagnostic_data');
  let cmpRows = [];
  let cmpNote = '';
  let aIdx = Math.max(0, data.metrics.length - 2);
  let bIdx = Math.max(0, data.metrics.length - 1);
  if (data.metrics.length > 0) {
    const cmp = await api('metrics_compare', { a: aIdx, b: bIdx });
    cmpRows = cmp.rows || [];
    cmpNote = cmp.note || '';
  }

  root.innerHTML = `
    <div class="page-head">
      <div>
        <h1 class="page-title">Diagnostic du PC</h1>
        <p class="page-sub">Mesures factuelles avant/après, mémoire vive, batteries sans fil, réseau, stabilité 30 jours et santé des SSD/HDD.</p>
      </div>
      <div class="row-actions">
        <button class="btn btn-primary" id="dg-measure">${ico('activity')} Prendre une mesure</button>
        ${data.metrics.length ? `<button class="btn btn-ghost" id="dg-clear">Effacer les mesures</button>` : ''}
      </div>
    </div>

    <div class="stack">
      <div class="glass-card">
        <div class="row-between mb-12">
          <h3>Comparaison Avant / Après</h3>
          ${data.metrics.length > 1 ? `
            <div class="row">
              <select id="dg-a">${data.metrics.map((m) => `<option value="${m.index}" ${m.index === aIdx ? 'selected' : ''}>${esc(m.label)}</option>`).join('')}</select>
              <span class="muted">→</span>
              <select id="dg-b">${data.metrics.map((m) => `<option value="${m.index}" ${m.index === bIdx ? 'selected' : ''}>${esc(m.label)}</option>`).join('')}</select>
            </div>
          ` : ''}
        </div>
        ${cmpRows.length ? `
          <div class="table-wrap">
            <table class="data-table">
              <thead><tr><th>Indicateur</th><th>Avant</th><th>Après</th><th>Écart</th></tr></thead>
              <tbody id="dg-cmp-body">
                ${cmpRows.map((r) => `<tr><td>${esc(r.name)}</td><td>${esc(r.before)}</td><td>${esc(r.after)}</td><td><span class="badge badge-${esc(r.level)}">${esc(r.delta)}</span></td></tr>`).join('')}
              </tbody>
            </table>
          </div>
          <p class="muted small mt-8" id="dg-cmp-note">${esc(cmpNote)}</p>
        ` : '<p class="muted">Aucune mesure enregistrée. Prenez une première mesure avant vos optimisations, puis une seconde après redémarrage.</p>'}
      </div>

      <div class="grid-2">
        <div class="glass-card">
          <h3>Programmes les plus gourmands en RAM</h3>
          <div class="item-list mt-8">
            ${data.processes.map((p) => `
              <div class="item-row">
                <div class="item-main" style="overflow:hidden">
                  <div class="item-title" style="flex-wrap:nowrap">
                    <span class="truncate" title="${esc(p.name)}">${esc(p.name)}</span>
                    ${p.count_text ? `<span class="muted small" style="flex-shrink:0">${esc(p.count_text)}</span>` : ''}
                  </div>
                </div>
                <div class="bar-mini"><div style="width:${Math.min(100, p.share)}%"></div></div>
                <span class="mono" style="flex-shrink:0">${esc(p.mem_text)}</span>
                ${p.can_reveal ? `<button class="btn btn-sm btn-ghost" data-rev="${esc(p.exe_path)}">${ico('folder')}</button>` : ''}
              </div>
            `).join('') || '<p class="muted">Aucun processus lu.</p>'}
          </div>
        </div>

        <div class="glass-card stack-sm">
          <div class="row-between">
            <h3>Batteries sans fil (Bluetooth & Xbox)</h3>
            <button class="btn btn-sm" id="dg-bhub">${data.battery_hub_ready ? 'Lancer BatteryHub' : 'Installer BatteryHub (2,4 GHz)'}</button>
          </div>
          ${data.battery_text ? `<div class="badge badge-info">${esc(data.battery_text)}</div>` : ''}
          <div class="item-list mt-8">
            ${data.wireless.map((w) => `
              <div class="item-row">
                <div class="item-main">
                  <div class="item-title">${ico('bluetooth')} ${esc(w.name)}</div>
                  <div class="item-desc">${esc(w.detail)}</div>
                </div>
                <span class="badge badge-${esc(w.level)}">${esc(w.percent_text)}</span>
              </div>
            `).join('') || '<p class="muted small">Aucun périphérique Bluetooth/XInput avec batterie détecté. Pour les dongles USB 2,4 GHz (Logitech, Razer, SteelSeries), utilisez BatteryHub ci-dessus.</p>'}
          </div>
        </div>
      </div>

      <div class="grid-2">
        <div class="glass-card">
          <h3>Réseau actif</h3>
          <div class="item-list mt-8">
            ${data.networks.map((n) => `
              <div class="item-row">
                <div class="item-main">
                  <div class="item-title">${esc(n.name)} <span class="badge badge-neutral">${esc(n.kind)}</span></div>
                  <div class="item-desc">${esc(n.detail)}</div>
                </div>
              </div>
            `).join('') || '<p class="muted">Aucune carte réseau active.</p>'}
          </div>
        </div>

        <div class="glass-card">
          <h3>Stabilité Windows (30 derniers jours)</h3>
          <div class="item-list mt-8">
            ${data.crashes.map((c) => `
              <div class="item-row">
                <div class="item-main">
                  <div class="item-title"><span class="badge badge-${esc(c.level)}">${esc(c.kind)}</span> <span class="muted small">${esc(c.when)}</span></div>
                  <div class="item-desc">${esc(c.detail)}</div>
                </div>
              </div>
            `).join('') || '<div class="badge badge-ok">Aucun arrêt imprévu ni écran bleu ces 30 derniers jours.</div>'}
          </div>
        </div>
      </div>

      <div class="glass-card">
        <h3>Santé des disques physiques (SMART / NVMe)</h3>
        <div class="grid-2 mt-8">
          ${data.disks.map((d) => `
            <div class="item-row" style="flex-direction:column;align-items:stretch">
              <div class="row-between">
                <div><strong>${esc(d.name)}</strong> <span class="muted small">${esc(d.sub)}</span></div>
                <span class="badge badge-${esc(d.level)}">${d.level === 'ok' ? 'Sain' : d.level === 'warn' ? 'Attention' : 'Défaillant'}</span>
              </div>
              <div class="small muted">${esc(d.verdict)}</div>
              <div class="facts-grid mt-8">
                ${d.facts.map((f) => `<div class="fact-row"><span>${esc(f.key)}</span><span>${esc(f.value)}</span></div>`).join('')}
              </div>
            </div>
          `).join('') || '<p class="muted">Aucun compteur disque lu.</p>'}
        </div>
      </div>
    </div>
  `;
  hydrateIcons(root);
  root.querySelectorAll('[data-rev]').forEach((b) => (b.onclick = () => api('reveal_path', { path: b.dataset.rev })));
  document.getElementById('dg-measure').onclick = async () => {
    toast('Capture de 3 secondes en cours…', 'info');
    await api('metrics_capture');
    toast('Mesure enregistrée.');
    navigate('diagnostic');
  };
  const clr = document.getElementById('dg-clear');
  if (clr) clr.onclick = async () => { await api('metrics_clear'); navigate('diagnostic'); };
  document.getElementById('dg-bhub').onclick = () => runJob('Wireless Device Battery Monitor', 'module_run', { id: 'batteryhub' });

  const updateCmp = async () => {
    const a = Number(document.getElementById('dg-a').value);
    const b = Number(document.getElementById('dg-b').value);
    const cmp = await api('metrics_compare', { a, b });
    document.getElementById('dg-cmp-body').innerHTML = (cmp.rows || [])
      .map((r) => `<tr><td>${esc(r.name)}</td><td>${esc(r.before)}</td><td>${esc(r.after)}</td><td><span class="badge badge-${esc(r.level)}">${esc(r.delta)}</span></td></tr>`)
      .join('');
    document.getElementById('dg-cmp-note').textContent = cmp.note || '';
  };
  if (document.getElementById('dg-a')) {
    document.getElementById('dg-a').onchange = updateCmp;
    document.getElementById('dg-b').onchange = updateCmp;
  }
};

// ─────────────────────────── 12. OUTILS ───────────────────────────
App.pages.tools = async function (root) {
  root.innerHTML = `<div class="loading-center"><div class="spinner"></div></div>`;
  const data = await api('tools_data');
  let dnsList = data.dns_candidates;
  let dnsSum = data.dns_summary;
  let plans = data.power_plans;
  let updateInfo = null;

  const render = () => {
    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">Outils système & Paramètres</h1>
          <p class="page-sub">Réparation Windows officielle, benchmark DNS réel, compatibilité Windows 11, modes d'alimentation et mises à jour.</p>
        </div>
      </div>

      <div class="stack">
        <div class="grid-3">
          ${data.tools.map((t) => `
            <div class="glass-card stack-sm">
              <div class="row-between">
                <div class="row" style="gap:8px">${ico(t.icon)} <strong>${esc(t.title)}</strong></div>
              </div>
              <p class="muted small" style="margin:0">${esc(t.desc)}</p>
              <div class="row-between" style="margin-top:auto;padding-top:6px">
                <span class="muted small">${esc(t.duration)}</span>
                <button class="btn btn-sm ${t.can_run ? 'btn-primary' : ''}" data-tool="${esc(t.id)}" ${t.can_run ? '' : 'disabled'}>${t.can_run ? 'Lancer' : 'Admin'}</button>
              </div>
            </div>
          `).join('')}
        </div>

        <div class="glass-card stack-sm">
          <div class="row-between">
            <div>
              <h3>Benchmark & configuration DNS</h3>
              <p class="muted small" style="margin:0">${esc(dnsSum)}</p>
            </div>
            <div class="row-actions">
              <button class="btn btn-sm btn-primary" id="dns-bench">${ico('globe')} Mesurer la latence</button>
              <button class="btn btn-sm btn-ghost" id="dns-rst" ${App.boot?.is_admin ? '' : 'disabled'}>Rétablir d'origine</button>
            </div>
          </div>
          <div class="item-list mt-8">
            ${dnsList.map((d) => `
              <div class="item-row">
                <div class="item-main">
                  <div class="item-title">
                    <span>${esc(d.name)}</span>
                    <span class="mono small muted">${esc(d.primary)} / ${esc(d.secondary)}</span>
                    ${d.is_best ? '<span class="badge badge-ok">Le plus rapide</span>' : ''}
                  </div>
                  <div class="item-desc">${esc(d.note)}</div>
                </div>
                <span class="mono" style="font-weight:650">${esc(d.ms_text)}</span>
                <button class="btn btn-sm" data-dns-p="${esc(d.primary)}" data-dns-s="${esc(d.secondary)}" ${App.boot?.is_admin ? '' : 'disabled'}>Utiliser</button>
              </div>
            `).join('')}
          </div>
        </div>

        <div class="grid-2">
          <div class="glass-card stack-sm">
            <h3>Compatibilité Windows 11</h3>
            <div class="item-list mt-8">
              ${data.win11_checks.map((c) => `
                <div class="item-row">
                  <div class="item-main">
                    <div class="item-title"><span class="badge badge-${esc(c.level)}">${c.level === 'ok' ? 'OK' : c.level === 'bad' ? 'Non' : c.level === 'warn' ? 'Attention' : 'Info'}</span> ${esc(c.title)}</div>
                    <div class="item-desc">${esc(c.detail)}</div>
                  </div>
                </div>
              `).join('')}
            </div>
          </div>

          <div class="glass-card stack-sm">
            <div class="row-between">
              <h3>Modes d'alimentation Windows</h3>
              <button class="btn btn-sm" id="pwr-ult" ${App.boot?.is_admin ? '' : 'disabled'}>Débloquer Performances optimales</button>
            </div>
            <div class="item-list mt-8">
              ${plans.map((p) => `
                <div class="item-row">
                  <div class="item-main">
                    <div class="item-title">${esc(p.name)}</div>
                    <div class="item-desc mono">${esc(p.guid)}</div>
                  </div>
                  <button class="btn btn-sm ${p.is_active ? 'btn-ghost' : 'btn-primary'}" data-pwr="${esc(p.guid)}" data-pwr-n="${esc(p.name)}" ${p.can_activate ? '' : 'disabled'}>${esc(p.state_label)}</button>
                </div>
              `).join('') || '<p class="muted">Plans d’alimentation non lus.</p>'}
            </div>
          </div>
        </div>

        <div class="glass-card row-between">
          <div>
            <h3>OptiTech ${esc(data.version)} (Moteur natif Rust)</h3>
            <label class="chk-inline small mt-8"><input type="checkbox" id="upd-auto" ${data.auto_update ? 'checked' : ''} /> Vérifier automatiquement les mises à jour sur GitHub</label>
          </div>
          <div class="row-actions">
            <button class="btn btn-sm" id="upd-check">Vérifier maintenant</button>
            ${updateInfo ? `<button class="btn btn-sm btn-primary" id="upd-install">Installer ${esc(updateInfo.version_text)}</button>` : ''}
            <button class="btn btn-sm btn-ghost" id="open-logs">${ico('folder')} Dossier des journaux</button>
          </div>
        </div>
      </div>
    `;
    hydrateIcons(root);

    root.querySelectorAll('[data-tool]').forEach((b) => {
      b.onclick = async () => {
        const t = data.tools.find((x) => x.id === b.dataset.tool);
        if (!t) return;
        if (t.confirm) {
          const ok = await confirmModal({ title: t.title, body: t.confirm, okLabel: 'Continuer' });
          if (!ok) return;
        }
        let folder = null;
        if (t.pick_folder) {
          const r = await api('pick_folder', { title: t.title });
          if (!r.path) return;
          folder = r.path;
        }
        await runJob(t.title, 'tool_run', { id: t.id, folder });
      };
    });

    document.getElementById('dns-bench').onclick = async () => {
      const r = await runJob('Benchmark DNS', 'dns_benchmark');
      if (r.ok && r.result?.results) { dnsList = r.result.results; render(); }
    };
    document.getElementById('dns-rst').onclick = async () => {
      const r = await runJob('Restauration DNS', 'dns_restore');
      if (r.ok && r.result?.summary) { dnsSum = r.result.summary; render(); }
    };
    root.querySelectorAll('[data-dns-p]').forEach((b) => {
      b.onclick = async () => {
        const r = await runJob(`DNS ${b.dataset.dnsP}`, 'dns_apply', { primary: b.dataset.dnsP, secondary: b.dataset.dnsS });
        if (r.ok && r.result?.summary) { dnsSum = r.result.summary; render(); }
      };
    });

    root.querySelectorAll('[data-pwr]').forEach((b) => {
      b.onclick = async () => {
        const r = await api('power_set', { guid: b.dataset.pwr, name: b.dataset.pwrN });
        plans = r.power_plans;
        toast(`Mode activé : ${b.dataset.pwrN}`);
        render();
      };
    });
    document.getElementById('pwr-ult').onclick = async () => {
      const r = await api('power_unlock_ultimate');
      plans = r.power_plans;
      toast(r.ok ? 'Plan Performances optimales débloqué !' : 'Non disponible sur ce PC.', r.ok ? 'ok' : 'warn');
      render();
    };
    document.getElementById('upd-auto').onchange = (e) => api('update_set_auto', { enabled: e.target.checked });
    document.getElementById('upd-check').onclick = async () => {
      try {
        const r = await api('update_check', { force: true });
        if (r.available && r.info) {
          updateInfo = r.info;
          toast(`Nouvelle version disponible : OptiTech ${r.info.version_text} !`);
          render();
        } else {
          toast('Vous utilisez déjà la dernière version d’OptiTech.');
        }
      } catch (e) { toast(e.message, 'bad'); }
    };
    const inst = document.getElementById('upd-install');
    if (inst) inst.onclick = () => runJob('Mise à jour OptiTech', 'update_install');
    document.getElementById('open-logs').onclick = () => api('open_path', { path: App.boot?.logs_dir || '' });
  };
  render();
};

// ─────────────────────────── 13. HISTORIQUE ───────────────────────────
App.pages.history = async function (root) {
  const data = await api('history_data');
  let query = '';

  const render = () => {
    const q = query.trim().toLowerCase();
    const list = data.entries.filter((e) => !q || e.title.toLowerCase().includes(q) || e.action.toLowerCase().includes(q));
    root.innerHTML = `
      <div class="page-head">
        <div>
          <h1 class="page-title">Historique & Retour arrière</h1>
          <p class="page-sub">${data.entries.length} événement(s) consigné(s) · ${data.backups_count} réglage(s) Windows sauvegardé(s).</p>
        </div>
        <div class="row-actions">
          <input type="text" id="hs-q" placeholder="Filtrer l'historique…" value="${esc(query)}" />
          <button class="btn" id="hs-export">${ico('download')} Exporter</button>
          ${data.backups_count > 0 ? `<button class="btn btn-danger" id="hs-undo">Tout annuler (${data.backups_count})</button>` : ''}
        </div>
      </div>
      <div class="glass-card">
        <div class="item-list">
          ${list.map((e) => `
            <div class="item-row">
              <div class="item-main">
                <div class="item-title">${esc(e.title)}</div>
                <div class="item-desc">${esc(e.when_text)}</div>
              </div>
              <span class="badge badge-neutral">${esc(e.action)}</span>
            </div>
          `).join('') || '<p class="muted">Aucune opération enregistrée pour le moment.</p>'}
        </div>
      </div>
    `;
    hydrateIcons(root);
    document.getElementById('hs-q').oninput = (e) => { query = e.target.value; render(); };
    document.getElementById('hs-export').onclick = async () => {
      const p = await api('pick_save', { title: 'Exporter l’historique', ext: 'txt', default_name: 'OptiTech-historique.txt' });
      if (p.path) { await api('history_export', { path: p.path }); toast('Historique exporté.'); }
    };
    const undo = document.getElementById('hs-undo');
    if (undo) {
      undo.onclick = async () => {
        const ok = await confirmModal({
          title: 'Tout annuler ?',
          body: `Restaurer les ${data.backups_count} réglages Windows modifiés par OptiTech ?`,
          okLabel: 'Tout annuler',
          danger: true,
        });
        if (!ok) return;
        await runJob('Annulation complète', 'tweaks_revert_all');
        navigate('history');
      };
    }
  };
  render();
};
