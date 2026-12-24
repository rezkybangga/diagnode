/* ==========================================================================
   DiagNode — Real-time Hardware Monitoring & Diagnostics Frontend (NobleUI Light)
   ========================================================================== */

const state = {
  token: localStorage.getItem('diagnode_token') || null,
  user: null,
  users: [],
  view: 'dashboard',
  selectedMac: null,
  devices: [],
  stats: null,
  networks: [],
  sites: [],
  mikrotikScript: '',
  searchQuery: '',
  filterCategory: 'all',
  filterType: 'all',
  filterInfraType: 'all',
  filterSiteCategory: 'all',
  filterDept: 'all',
  filterOnline: 'all',
  agentPlatformTab: 'windows',
  shieldConfig: { custom_blacklist: [], custom_whitelist: [], builtin_count: 0 },
  recoveryMac: null,
  apViewMode: 'table',
  apQuickFilter: 'all',
  pcViewMode: 'table',
  pcQuickFilter: 'all',
  swViewMode: 'table',
  swQuickFilter: 'all',
  charts: {},
  sse: null,
  pollTimer: null,
  logMac: null,
  autoPingTimer: null,
  logRefreshTimer: null,
  pingLines: [],
  downNotifiedAt: {},
  registerTab: 'pc_laptop',
  logFilterCategory: 'all',
  logFilterSite: 'all',
  logFilterLevel: 'all',
  globalLogs: [],
  scannedHosts: [],
  livePingPoints: [],
  livePingChart: null,
  lastLiveState: null,
  downStartedAt: null,
  liveOutageEvents: [],
};

// -------------------- Theme (Light / Dark) --------------------
function applySavedTheme() {
  const saved = localStorage.getItem('diagnode_theme') || 'light';
  const isDark = saved === 'dark';
  document.body.classList.toggle('dark-theme', isDark);
  const btn = document.getElementById('themeToggleBtn');
  if (btn) {
    btn.innerHTML = isDark ? '<i data-feather="sun"></i>' : '<i data-feather="moon"></i>';
    btn.title = isDark ? 'Ganti ke Mode Light' : 'Ganti ke Mode Dark';
  }
  if (window.feather) feather.replace();
}

function toggleTheme() {
  const isDark = !document.body.classList.contains('dark-theme');
  localStorage.setItem('diagnode_theme', isDark ? 'dark' : 'light');
  applySavedTheme();
  renderCurrentView();
}

// -------------------- Live DOWN Alert Toast (Non-Intrusive, Bottom-Left) --------------------
function showDownAlertToast(d) {
  const container = document.getElementById('toastContainer');
  if (!container) return;
  // Batasi maksimal 1 notifikasi DOWN aktif di layar agar tidak menumpuk & mengganggu klik menu
  container.querySelectorAll('.toast.down-alert').forEach((old) => old.remove());
  const el = document.createElement('div');
  el.className = 'toast down-alert';
  el.style.paddingRight = '26px';
  el.innerHTML = `
    <button type="button" class="toast-close-btn" onclick="this.parentElement.remove()" title="Tutup notifikasi">&times;</button>
    <div style="font-weight:600;color:#ff809f;font-size:12.5px;">&#9888; DOWN: ${esc(d.operator_name)}</div>
    <div style="font-size:11.5px;color:#e2e8f0;margin-top:2px;">
      IP ${esc(d.static_ip)} (${esc(d.department)}) tidak merespons.
    </div>
    <button type="button" class="toast-action-btn" onclick="openDownNoteModal('${esc(d.mac_address)}'); this.parentElement.remove();">
      Beri Catatan / Hentikan Notif
    </button>
  `;
  container.appendChild(el);
  setTimeout(() => el.remove(), 7000);
}

function checkDownDeviceNotifications(devices) {
  const now = Date.now();
  // Jangan tampilkan notif DOWN saat user sedang membuka dropdown menu Aksi atau modal
  if (document.getElementById('floatingActionMenu')) return;
  const downInfra = devices.filter(
    (d) =>
      isNetworkInfraType(d.device_type) &&
      d.adopted !== false &&
      !d.online &&
      !(d.down_mute_note && d.down_mute_note.trim())
  );
  for (const d of downInfra) {
    const lastTs = state.downNotifiedAt[d.mac_address] || 0;
    if (now - lastTs >= 60000) {
      state.downNotifiedAt[d.mac_address] = now;
      showDownAlertToast(d);
      break;
    }
  }
}

function openDownNoteModal(mac) {
  const d = state.devices.find((x) => x.mac_address === mac);
  if (!d) return;
  document.getElementById('downNoteMac').value = d.mac_address;
  document.getElementById('downNoteTargetInfo').innerHTML =
    `Perangkat: <strong>${esc(d.operator_name)}</strong> (<span class="mono">${esc(d.static_ip)}</span> &bull; ${esc(d.department)})`;
  document.getElementById('downNoteInput').value = d.down_mute_note || '';
  document.getElementById('downNoteModal').classList.remove('hidden');
  if (window.feather) feather.replace();
}

function closeDownNoteModal() {
  document.getElementById('downNoteModal').classList.add('hidden');
}

async function submitDownNote(e) {
  e.preventDefault();
  const mac = document.getElementById('downNoteMac').value;
  const note = document.getElementById('downNoteInput').value.trim();
  if (!note) return;
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}/down-note`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ note }),
    });
    closeDownNoteModal();
    showToast('Catatan tersimpan — notifikasi DOWN perangkat ini dihentikan.', 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

function isAdmin() {
  return state.user?.role === 'admin';
}

// -------------------- Utilities --------------------
function esc(str) {
  if (str === null || str === undefined) return '';
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function showToast(msg, type = 'info') {
  const container = document.getElementById('toastContainer');
  const el = document.createElement('div');
  el.className = `toast ${type}`;
  el.textContent = msg;
  container.appendChild(el);
  setTimeout(() => el.remove(), 4000);
}

function destroyCharts() {
  Object.values(state.charts).forEach((c) => {
    try { c.destroy(); } catch (_) {}
  });
  state.charts = {};
}

function healthBadge(health) {
  if (!health) return '<span class="badge badge-neutral">Menunggu</span>';
  const map = {
    high_performance: ['badge-high', 'High Performance (Aman)'],
    medium_performance: ['badge-medium', 'Medium Performance'],
    low_performance: ['badge-low', 'Low Performance'],
    emergency: ['badge-emergency', 'DARURAT'],
  };
  const [cls, label] = map[health.category] || ['badge-neutral', health.label];
  return `<span class="badge ${cls}">${health.score}% &bull; ${label}</span>`;
}

function healthPercentBadge(health) {
  if (!health) return '<span class="badge badge-neutral" title="Menunggu data">-</span>';
  const map = {
    high_performance: ['badge-high', 'High Performance (Aman)'],
    medium_performance: ['badge-medium', 'Medium Performance'],
    low_performance: ['badge-low', 'Low Performance'],
    emergency: ['badge-emergency', 'DARURAT'],
  };
  const [cls, label] = map[health.category] || ['badge-neutral', health.label];
  return `<span class="badge ${cls}" style="font-weight:700;min-width:46px;justify-content:center;" title="${esc(label)}">${health.score}%</span>`;
}

function deviceTypeBadge(type) {
  switch (type) {
    case 'laptop':
      return '<span class="badge badge-primary">Laptop</span>';
    case 'access_point':
      return '<span class="badge badge-high">Access Point</span>';
    case 'switch_manage':
      return '<span class="badge badge-medium">Switch Manage</span>';
    case 'router':
      return '<span class="badge badge-primary">Router</span>';
    default:
      return '<span class="badge badge-neutral">PC</span>';
  }
}

function isNetworkInfraType(type) {
  return type === 'access_point' || type === 'switch_manage' || type === 'router';
}

function closeActionMenu() {
  document.getElementById('floatingActionMenu')?.remove();
}

function openActionMenu(event, mac) {
  event.stopPropagation();
  const existing = document.getElementById('floatingActionMenu');
  if (existing && existing.dataset.mac === mac) {
    existing.remove();
    return;
  }
  closeActionMenu();

  const d = state.devices.find((x) => x.mac_address === mac);
  if (!d) return;
  const isAdopted = d.adopted !== false;
  const isInfra = isNetworkInfraType(d.device_type);

  const menu = document.createElement('div');
  menu.id = 'floatingActionMenu';
  menu.className = 'action-menu';
  menu.dataset.mac = mac;

  menu.innerHTML = `
    ${
      !isAdopted
        ? `<button class="action-menu-item success" onclick="closeActionMenu(); openAdoptModal('${esc(mac)}')">
             &#10003; Adopt Perangkat
           </button>
           <button class="action-menu-item" disabled title="Lakukan Adopt terlebih dahulu">
             &#128269; Detail Diagnostik
           </button>`
        : `<button class="action-menu-item" disabled title="Perangkat sudah di-adopt">
             &#10003; Adopted
           </button>
           <button class="action-menu-item" onclick="closeActionMenu(); navigate('detail', '${esc(mac)}')">
             &#128269; Detail Diagnostik
           </button>`
    }
    ${
      isInfra
        ? `<button class="action-menu-item" onclick="closeActionMenu(); triggerProbe('${esc(mac)}')">
             &#9889; Cek Kesehatan (Probe)
           </button>
           <button class="action-menu-item" onclick="closeActionMenu(); openRebootApModal('${esc(mac)}')">
             &#8635; Reboot / Jadwal (SSH)
           </button>`
        : ''
    }
    ${
      !isInfra && isAdopted
        ? `<button class="action-menu-item" onclick="closeActionMenu(); triggerDeviceScan('${esc(mac)}')">
             &#128737; Scan Virus (Defender)
           </button>
           <button class="action-menu-item" onclick="closeActionMenu(); state.recoveryMac='${esc(mac)}'; navigate('recovery')">
             &#128190; Data Recovery
           </button>`
        : ''
    }
    ${
      !d.online && d.adopted !== false
        ? `<button class="action-menu-item" onclick="closeActionMenu(); openDownNoteModal('${esc(mac)}')">
             &#128221; Catatan DOWN (Hentikan Notif)
           </button>`
        : ''
    }
    <button class="action-menu-item" onclick="closeActionMenu(); openLogModal('${esc(mac)}')">
      &#128225; Log &amp; Live Ping
    </button>
    <button class="action-menu-item" onclick="closeActionMenu(); openEditModal('${esc(mac)}')">
      &#9998; Edit Data / IP
    </button>
    <div class="action-menu-sep"></div>
    <button class="action-menu-item danger" onclick="closeActionMenu(); forgetDevice('${esc(mac)}', '${esc(d.operator_name)}')">
      &#10005; Forget (Unbind)
    </button>
  `;

  document.body.appendChild(menu);
  const rect = event.currentTarget.getBoundingClientRect();
  const menuW = menu.offsetWidth || 180;
  const menuH = menu.offsetHeight || 190;
  let left = rect.right - menuW;
  let top = rect.bottom + 4;
  if (left < 8) left = 8;
  if (top + menuH > window.innerHeight - 8) {
    top = Math.max(8, rect.top - menuH - 4);
  }
  menu.style.left = `${left}px`;
  menu.style.top = `${top}px`;
}

document.addEventListener('click', (e) => {
  if (!e.target.closest('.action-dropdown') && !e.target.closest('#floatingActionMenu')) {
    closeActionMenu();
  }
});

function scoreColorClass(score) {
  if (score >= 80) return 'bg-high';
  if (score >= 50) return 'bg-medium';
  if (score >= 30) return 'bg-low';
  return 'bg-crit';
}

function scoreHex(score) {
  if (score >= 80) return '#05a34a';
  if (score >= 50) return '#fbbc06';
  if (score >= 30) return '#f97316';
  return '#ff3366';
}

function powerStatusBadge(online, large = false) {
  const sz = large ? ' lg' : '';
  return online
    ? `<span class="power-badge on${sz}" title="Perangkat sedang nyala / aktif"><span class="power-dot"></span> UP</span>`
    : `<span class="power-badge off${sz}" title="Perangkat non-aktif (sleep / shutdown)"><span class="power-dot"></span> DOWN</span>`;
}

function siteOptionsHtml(selected = '') {
  const names = state.sites.map((s) => s.name);
  const opts = state.sites
    .map(
      (s) =>
        `<option value="${esc(s.name)}" ${selected === s.name ? 'selected' : ''}>[${esc(s.category)}] ${esc(s.name)}</option>`
    )
    .join('');
  const extra =
    selected && !names.includes(selected) && selected !== 'Belum Ditetapkan'
      ? `<option value="${esc(selected)}" selected>${esc(selected)}</option>`
      : '';
  return `<option value="" disabled ${!selected || selected === 'Belum Ditetapkan' ? 'selected' : ''}>-- Pilih Site / Group --</option>${opts}${extra}`;
}

function usageColorClass(pct) {
  if (pct >= 85) return 'bg-crit';
  if (pct >= 70) return 'bg-medium';
  return 'bg-high';
}

function statusPill(text) {
  const t = (text || '').toLowerCase();
  if (t.includes('pass') || t.includes('normal') || t.includes('healthy')) {
    return `<span class="badge badge-high">${esc(text)}</span>`;
  }
  if (t.includes('fail') || t.includes('krit') || t.includes('critical') || t.includes('drop') || t.includes('overheat')) {
    return `<span class="badge badge-emergency">${esc(text)}</span>`;
  }
  return `<span class="badge badge-medium">${esc(text)}</span>`;
}

function formatTimeAgo(iso) {
  if (!iso) return 'Belum pernah';
  const diffSec = Math.max(0, Math.floor((Date.now() - new Date(iso).getTime()) / 1000));
  if (diffSec < 60) return `${diffSec} dtk lalu`;
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)} mnt lalu`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)} jam lalu`;
  return new Date(iso).toLocaleString('id-ID');
}

function formatUptime(secs) {
  if (!secs || secs < 0) return '-';
  const mo = Math.floor(secs / (30 * 86400));
  const d = Math.floor((secs % (30 * 86400)) / 86400);
  const h = Math.floor((secs % 86400) / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (mo > 0) return d > 0 ? `${mo} bln ${d} hari` : `${mo} bln ${h} jam`;
  if (d > 0) return h > 0 ? `${d} hari ${h} jam` : `${d} hari`;
  if (h > 0) return m > 0 ? `${h} jam ${m} mnt` : `${h} jam`;
  if (m > 0) return `${m} mnt`;
  return '<1 mnt';
}

function deviceUptimeHtml(d) {
  const nowMs = Date.now();
  if (d.online) {
    let secs = 0;
    if (!isNetworkInfraType(d.device_type) && d.latest_telemetry?.specs?.uptime_secs > 0) {
      secs = d.latest_telemetry.specs.uptime_secs;
    } else {
      const refIso = d.status_changed_at || d.created_at || d.last_seen;
      if (refIso) secs = Math.max(0, Math.floor((nowMs - new Date(refIso).getTime()) / 1000));
    }
    return `<div class="text-muted" style="font-size:11px;margin-top:3px;" title="Durasi aktif (Uptime)">Up: <strong>${formatUptime(secs)}</strong></div>`;
  }
  const downIso = d.status_changed_at || d.last_seen || d.created_at;
  if (!downIso) return `<div class="text-muted" style="font-size:11px;margin-top:3px;">Belum pernah UP</div>`;
  const downSecs = Math.max(0, Math.floor((nowMs - new Date(downIso).getTime()) / 1000));
  return `<div class="text-muted" style="font-size:11px;margin-top:3px;" title="Durasi sejak DOWN">Down: <strong>${formatUptime(downSecs)}</strong></div>`;
}

// -------------------- API Calls & Auth --------------------
function authHeaders(extra = {}) {
  const h = { ...extra };
  if (state.token) h['Authorization'] = `Bearer ${state.token}`;
  return h;
}

async function fetchJSON(url, opts = {}) {
  const res = await fetch(url, {
    ...opts,
    headers: authHeaders(opts.headers || {}),
  });
  if (res.status === 401 && url !== '/api/auth/login') {
    forceLogout('Sesi berakhir. Silakan login kembali.');
    throw new Error('Unauthorized');
  }
  if (!res.ok) {
    let errText = `HTTP ${res.status}`;
    try {
      const data = await res.json();
      if (data.error) errText = data.error;
    } catch (_) {}
    throw new Error(errText);
  }
  return res.json();
}

function getInitials(name) {
  return (
    (name || 'US')
      .split(' ')
      .filter(Boolean)
      .slice(0, 2)
      .map((s) => s[0].toUpperCase())
      .join('') || 'US'
  );
}

function renderAvatarInner(fullName, avatarUrl) {
  if (avatarUrl && avatarUrl.trim()) {
    return `<img src="${esc(avatarUrl)}" alt="${esc(fullName)}" class="avatar-img" />`;
  }
  return esc(getInitials(fullName));
}

function saveUserAvatarCache(username, fullName, avatarUrl) {
  if (!username) return;
  try {
    const key = username.trim().toLowerCase();
    const map = JSON.parse(localStorage.getItem('diagnode_avatar_map') || '{}');
    if (avatarUrl && avatarUrl.trim()) {
      map[key] = { full_name: fullName || username, avatar_url: avatarUrl };
    } else {
      delete map[key];
    }
    localStorage.setItem('diagnode_avatar_map', JSON.stringify(map));
  } catch (_) {}
}

let _avatarLookupTimer = null;
function updateLoginHeaderAvatar(username) {
  const wrap = document.getElementById('loginAvatarWrap');
  const el = document.getElementById('loginHeaderAvatar');
  if (!wrap || !el) return;
  const key = (username || '').trim().toLowerCase();
  if (!key) {
    wrap.classList.add('hidden');
    return;
  }
  try {
    const map = JSON.parse(localStorage.getItem('diagnode_avatar_map') || '{}');
    const entry = map[key];
    if (entry && entry.avatar_url) {
      el.innerHTML = renderAvatarInner(entry.full_name || key, entry.avatar_url);
      wrap.classList.remove('hidden');
    } else {
      wrap.classList.add('hidden');
    }
  } catch (_) {
    wrap.classList.add('hidden');
  }
  if (_avatarLookupTimer) clearTimeout(_avatarLookupTimer);
  _avatarLookupTimer = setTimeout(async () => {
    try {
      const res = await fetch(`/api/auth/avatar?username=${encodeURIComponent(key)}`);
      if (!res.ok) return;
      const data = await res.json();
      const currentKey = (document.getElementById('loginUsername')?.value || '').trim().toLowerCase();
      if (currentKey !== key) return;
      if (data.avatar_url) {
        saveUserAvatarCache(key, data.full_name, data.avatar_url);
        el.innerHTML = renderAvatarInner(data.full_name || key, data.avatar_url);
        wrap.classList.remove('hidden');
      } else {
        wrap.classList.add('hidden');
      }
    } catch (_) {}
  }, 250);
}

function updateNavbarUser() {
  const u = state.user;
  if (!u) return;
  saveUserAvatarCache(u.username, u.full_name, u.avatar_url);
  const avatarBox = document.getElementById('userAvatar');
  const avatarImg = document.getElementById('userAvatarImg');
  const avatarTxt = document.getElementById('userAvatarText');
  const hasPhoto = Boolean(u.avatar_url && u.avatar_url.trim());
  if (avatarImg && avatarTxt) {
    if (hasPhoto) {
      avatarImg.src = u.avatar_url;
      avatarImg.alt = u.full_name || u.username;
      avatarImg.classList.remove('hidden');
      avatarTxt.classList.add('hidden');
      if (avatarBox) avatarBox.style.background = 'transparent';
    } else {
      avatarImg.removeAttribute('src');
      avatarImg.classList.add('hidden');
      avatarTxt.textContent = getInitials(u.full_name);
      avatarTxt.classList.remove('hidden');
      if (avatarBox) avatarBox.style.background = '';
    }
  } else if (avatarBox) {
    avatarBox.innerHTML = renderAvatarInner(u.full_name, u.avatar_url);
  }
  const nameEl = document.getElementById('userFullName');
  if (nameEl) nameEl.textContent = u.full_name;
  const roleEl = document.getElementById('userRoleLabel');
  if (roleEl) roleEl.textContent = u.role === 'admin' ? 'Admin' : 'Teknisi';
  // Manajemen User tampil untuk Admin & Teknisi (Teknisi hanya bisa ubah password sendiri)
  document.getElementById('navUsersItem')?.classList.remove('hidden');
}

function openOwnProfileModal() {
  if (!state.user?.id) return;
  if (!state.users.find((x) => x.id === state.user.id)) {
    state.users.push(state.user);
  }
  openEditUserModal(state.user.id);
}

function loadRememberedLogin() {
  try {
    const raw = localStorage.getItem('diagnode_remember_creds');
    const uEl = document.getElementById('loginUsername');
    const pEl = document.getElementById('loginPassword');
    const rEl = document.getElementById('loginRemember');
    if (raw && uEl && pEl && rEl) {
      const parsed = JSON.parse(atob(raw));
      uEl.value = parsed.username || '';
      pEl.value = parsed.password || '';
      rEl.checked = true;
      updateLoginHeaderAvatar(uEl.value);
    } else if (uEl) {
      updateLoginHeaderAvatar(uEl.value);
    }
  } catch (_) {}
}

function showLoginScreen(errorMsg = '') {
  if (state.sse) {
    state.sse.close();
    state.sse = null;
  }
  if (state.pollTimer) {
    clearInterval(state.pollTimer);
    state.pollTimer = null;
  }
  document.getElementById('mainApp')?.classList.add('hidden');
  document.getElementById('loginScreen')?.classList.remove('hidden');
  loadRememberedLogin();
  const errEl = document.getElementById('loginError');
  if (errEl) {
    errEl.textContent = errorMsg;
    errEl.classList.toggle('hidden', !errorMsg);
  }
  if (window.feather) feather.replace();
}

function showMainApp() {
  document.getElementById('loginScreen')?.classList.add('hidden');
  document.getElementById('mainApp')?.classList.remove('hidden');
  updateNavbarUser();
  if (window.feather) feather.replace();
}

function forceLogout(reason = '') {
  state.token = null;
  state.user = null;
  localStorage.removeItem('diagnode_token');
  showLoginScreen(reason);
}

async function submitLogin(e) {
  e.preventDefault();
  const btn = document.getElementById('loginBtn');
  const errEl = document.getElementById('loginError');
  errEl.classList.add('hidden');
  btn.disabled = true;

  const username = document.getElementById('loginUsername').value.trim();
  const password = document.getElementById('loginPassword').value;
  const remember = Boolean(document.getElementById('loginRemember')?.checked);

  try {
    const data = await fetchJSON('/api/auth/login', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ username, password }),
    });
    state.token = data.token;
    state.user = data.user;
    localStorage.setItem('diagnode_token', data.token);
    if (remember) {
      try {
        localStorage.setItem('diagnode_remember_creds', btoa(JSON.stringify({ username, password })));
      } catch (_) {}
    } else {
      localStorage.removeItem('diagnode_remember_creds');
      document.getElementById('loginPassword').value = '';
    }
    showMainApp();
    await startAuthenticatedSession();
    showToast(`Selamat datang, ${data.user.full_name}!`, 'success');
  } catch (err) {
    errEl.textContent = err.message;
    errEl.classList.remove('hidden');
  } finally {
    btn.disabled = false;
  }
}

async function handleLogout() {
  try {
    if (state.token) {
      await fetch('/api/auth/logout', { method: 'POST', headers: authHeaders() });
    }
  } catch (_) {}
  forceLogout('');
  showToast('Anda telah keluar dari aplikasi', 'info');
}

async function startAuthenticatedSession() {
  await refreshAll(true, true);
  connectSSE();
  if (state.pollTimer) clearInterval(state.pollTimer);
  state.pollTimer = setInterval(() => refreshAll(true, false), 10000);
}

function isFormViewOrTyping() {
  if (['sites', 'register', 'network', 'users', 'agent', 'shield', 'recovery'].includes(state.view)) return true;
  const active = document.activeElement;
  const content = document.getElementById('appContent');
  if (active && content && content.contains(active)) {
    const tag = active.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
  }
  return false;
}

async function refreshAll(silent = false, forceRender = false) {
  if (!state.token) return;
  try {
    const reqs = [
      fetchJSON('/api/stats'),
      fetchJSON('/api/devices'),
      fetchJSON('/api/networks'),
      fetchJSON('/api/sites'),
      fetchJSON('/api/users'),
    ];
    const [stats, devices, networks, sites, users] = await Promise.all(reqs);
    state.stats = stats;
    state.devices = devices;
    state.networks = networks;
    state.sites = sites || [];
    if (users) {
      state.users = users;
      users.forEach((u) => saveUserAvatarCache(u.username, u.full_name, u.avatar_url));
      const freshMe = users.find((x) => x.id === state.user?.id);
      if (freshMe) {
        state.user = freshMe;
        updateNavbarUser();
      }
    }

    const alertCount = (stats.emergency_count || 0) + (stats.low_performance_count || 0);
    const badge = document.getElementById('sidebarAlertBadge');
    const bellDot = document.getElementById('bellDot');
    if (badge) badge.textContent = alertCount;
    if (bellDot) bellDot.classList.toggle('hidden', alertCount === 0);

    // Update Server CPU % pill in top navbar
    const cpuEl = document.getElementById('serverCpuText');
    const cpuPill = document.getElementById('serverCpuPill');
    if (cpuEl && typeof stats.server_cpu_pct === 'number') {
      cpuEl.textContent = `CPU: ${stats.server_cpu_pct.toFixed(1)}%`;
      if (cpuPill) {
        cpuPill.title = `Server CPU: ${stats.server_cpu_pct.toFixed(1)}% | Server RAM: ${(stats.server_ram_pct || 0).toFixed(1)}%`;
      }
    }

    // Trigger real-time DOWN notifications for registered devices without a mute note
    checkDownDeviceNotifications(devices);

    // Jangan timpa DOM form saat user sedang mengetik di halaman Site/Group, Blok IP, Registrasi, atau User
    if (forceRender || !silent || !isFormViewOrTyping()) {
      renderCurrentView();
    }
    if (!silent) showToast('Data telemetry diperbarui', 'success');
  } catch (err) {
    if (!silent && err.message !== 'Unauthorized') {
      showToast(`Gagal memuat data: ${err.message}`, 'error');
    }
  }
}

function connectSSE() {
  if (!state.token) return;
  if (state.sse) state.sse.close();
  const pill = document.getElementById('livePill');
  const text = document.getElementById('liveText');

  const es = new EventSource(`/api/events?token=${encodeURIComponent(state.token)}`);
  es.onopen = () => {
    pill.classList.remove('disconnected');
    text.textContent = 'Live Real-time';
  };
  es.onmessage = (ev) => {
    try {
      const evt = JSON.parse(ev.data);
      if (evt.type === 'telemetry') {
        showToast(`Telemetry masuk dari ${evt.mac} (Skor ${evt.score}%)`, 'info');
      }
    } catch (_) {}
    refreshAll(true);
  };
  es.onerror = () => {
    pill.classList.add('disconnected');
    text.textContent = 'Reconnecting...';
  };
  state.sse = es;
}

// -------------------- Navigation --------------------
function navigate(view, mac = null) {
  state.view = view;
  state.selectedMac = mac;
  document.querySelectorAll('.sidebar .nav-link').forEach((el) => {
    const target = el.getAttribute('data-view');
    el.classList.toggle('active', target === view || (view === 'detail' && target === 'devices'));
  });
  document.getElementById('sidebar').classList.remove('open');
  renderCurrentView();
}

function handleGlobalSearch(val) {
  state.searchQuery = val.trim().toLowerCase();
  if (['dashboard', 'devices', 'access_points', 'network_devices', 'alerts'].includes(state.view)) {
    renderCurrentView();
  }
}

function getSiteCategoryForDevice(d) {
  const found = state.sites.find((s) => s.name === d.department);
  return found?.category || '';
}

function getAllSiteCategories() {
  return [...new Set(state.sites.map((s) => s.category).filter(Boolean))].sort();
}

function resetDeviceFilters() {
  state.filterCategory = 'all';
  state.filterOnline = 'all';
  state.filterType = 'all';
  state.filterInfraType = 'all';
  state.filterSiteCategory = 'all';
  state.filterDept = 'all';
  renderCurrentView();
}

function filteredDevices(extraOnlyAlerts = false) {
  return state.devices.filter((d) => {
    if (extraOnlyAlerts) {
      const cat = d.overall_health?.category;
      if (cat !== 'emergency' && cat !== 'low_performance') return false;
    }
    if (state.filterCategory !== 'all' && !extraOnlyAlerts) {
      if ((d.overall_health?.category || 'pending') !== state.filterCategory) return false;
    }
    if (state.filterType !== 'all' && d.device_type !== state.filterType) return false;
    if (state.filterSiteCategory !== 'all' && getSiteCategoryForDevice(d) !== state.filterSiteCategory) return false;
    if (state.filterDept !== 'all' && d.department !== state.filterDept) return false;
    if (state.filterOnline === 'on' && !d.online) return false;
    if (state.filterOnline === 'off' && d.online) return false;
    if (state.searchQuery) {
      const hay = [
        d.operator_name,
        d.mac_address,
        d.static_ip,
        d.last_reported_ip,
        d.department,
        d.location,
        d.latest_telemetry?.specs?.hostname,
      ]
        .join(' ')
        .toLowerCase();
      if (!hay.includes(state.searchQuery)) return false;
    }
    return true;
  });
}

function renderCurrentView() {
  closeActionMenu();
  destroyCharts();
  const root = document.getElementById('appContent');
  if (state.view === 'dashboard') renderDashboard(root);
  else if (state.view === 'devices') renderDevices(root);
  else if (state.view === 'access_points') renderAccessPoints(root);
  else if (state.view === 'network_devices') renderNetworkDevices(root);
  else if (state.view === 'detail') renderDeviceDetail(root);
  else if (state.view === 'register') renderRegister(root);
  else if (state.view === 'sites') renderSites(root);
  else if (state.view === 'network') renderNetwork(root);
  else if (state.view === 'logs' || state.view === 'alerts') renderLogs(root);
  else if (state.view === 'shield') renderShield(root);
  else if (state.view === 'recovery') renderRecovery(root);
  else if (state.view === 'agent') renderAgentGuide(root);
  else if (state.view === 'users') renderUsers(root);

  if (window.feather) feather.replace();
}

// -------------------- View: Dashboard --------------------
function renderDashboard(root) {
  const s = state.stats || {
    total_devices: 0,
    online_devices: 0,
    offline_devices: 0,
    high_performance_count: 0,
    medium_performance_count: 0,
    low_performance_count: 0,
    emergency_count: 0,
    average_health_score: 0,
    average_cpu_temp: 0,
    ip_mismatch_count: 0,
  };
  const list = filteredDevices();

  // Compute complete breakdown by category
  const aps = state.devices.filter((d) => d.device_type === 'access_point');
  const apUp = aps.filter((d) => d.online).length;
  const apDown = aps.length - apUp;

  const netDevs = state.devices.filter((d) => d.device_type === 'switch_manage' || d.device_type === 'router');
  const netUp = netDevs.filter((d) => d.online).length;
  const netDown = netDevs.length - netUp;

  const pcs = state.devices.filter((d) => d.device_type === 'pc' || d.device_type === 'laptop');
  const pcUp = pcs.filter((d) => d.online).length;
  const pcDown = pcs.length - pcUp;

  // Per-site complete breakdown
  const allSiteNames = [
    ...new Set([...state.sites.map((x) => x.name), ...state.devices.map((d) => d.department)]),
  ].filter(Boolean).sort();

  const siteSummaryRows = allSiteNames
    .map((siteName) => {
      const sd = state.devices.filter((d) => d.department === siteName);
      const sAp = sd.filter((d) => d.device_type === 'access_point');
      const sApUp = sAp.filter((d) => d.online).length;
      const sApDown = sAp.length - sApUp;

      const sNet = sd.filter((d) => d.device_type === 'switch_manage' || d.device_type === 'router');
      const sNetUp = sNet.filter((d) => d.online).length;
      const sNetDown = sNet.length - sNetUp;

      const sPc = sd.filter((d) => d.device_type === 'pc' || d.device_type === 'laptop');
      const sPcUp = sPc.filter((d) => d.online).length;
      const sPcDown = sPc.length - sPcUp;

      const scored = sd.filter((d) => d.overall_health);
      const avgScore = scored.length
        ? Math.round(scored.reduce((acc, d) => acc + d.overall_health.score, 0) / scored.length)
        : 0;
      const hasDownInfra = sApDown > 0 || sNetDown > 0;

      return `
        <tr>
          <td>
            <strong style="color:var(--text-main);">${esc(siteName)}</strong>
            <div class="text-muted" style="font-size:11.5px;">Total ${sd.length} perangkat</div>
          </td>
          <td>
            <strong>${sAp.length}</strong> AP &nbsp;
            <span class="badge badge-high">${sApUp} UP</span>
            ${sApDown > 0 ? `<span class="badge badge-emergency">${sApDown} DOWN</span>` : `<span class="badge badge-neutral">0 DOWN</span>`}
          </td>
          <td>
            <strong>${sNet.length}</strong> Unit &nbsp;
            <span class="badge badge-high">${sNetUp} UP</span>
            ${sNetDown > 0 ? `<span class="badge badge-emergency">${sNetDown} DOWN</span>` : `<span class="badge badge-neutral">0 DOWN</span>`}
          </td>
          <td>
            <strong>${sPc.length}</strong> Unit &nbsp;
            <span class="badge badge-high">${sPcUp} UP</span>
            <span class="badge badge-neutral">${sPcDown} DOWN</span>
          </td>
          <td>${scored.length ? healthPercentBadge({ score: avgScore, category: avgScore >= 80 ? 'high_performance' : avgScore >= 50 ? 'medium_performance' : avgScore >= 30 ? 'low_performance' : 'emergency', label: `${avgScore}%` }) : '-'}</td>
          <td>
            ${hasDownInfra ? '<span class="badge badge-emergency">Ada AP/Switch DOWN</span>' : '<span class="badge badge-high">Normal</span>'}
          </td>
        </tr>
      `;
    })
    .join('');

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Dashboard Ulasan Lengkap Infrastruktur &amp; Hardware</h3>
        <p class="page-subtitle">Ringkasan real-time Access Point, Switch Manage, Router, dan PC/Laptop per Site / Group</p>
      </div>
    </div>

    <div class="grid-4">
      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title">Total Access Point</span>
            <div class="kpi-icon-box success"><i data-feather="wifi"></i></div>
          </div>
          <div class="kpi-value">${aps.length}</div>
          <div class="kpi-meta">
            <span class="power-badge on"><span class="power-dot"></span> ${apUp} UP</span>
            <span class="badge ${apDown > 0 ? 'badge-emergency' : 'badge-neutral'}">${apDown} DOWN</span>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title">Switch &amp; Router</span>
            <div class="kpi-icon-box primary"><i data-feather="server"></i></div>
          </div>
          <div class="kpi-value">${netDevs.length}</div>
          <div class="kpi-meta">
            <span class="power-badge on"><span class="power-dot"></span> ${netUp} UP</span>
            <span class="badge ${netDown > 0 ? 'badge-emergency' : 'badge-neutral'}">${netDown} DOWN</span>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title">PC &amp; Laptop</span>
            <div class="kpi-icon-box warning"><i data-feather="monitor"></i></div>
          </div>
          <div class="kpi-value">${pcs.length}</div>
          <div class="kpi-meta">
            <span class="power-badge on"><span class="power-dot"></span> ${pcUp} UP</span>
            <span class="power-badge off"><span class="power-dot"></span> ${pcDown} DOWN</span>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title">Darurat &amp; Kesehatan</span>
            <div class="kpi-icon-box danger"><i data-feather="alert-octagon"></i></div>
          </div>
          <div class="kpi-value" style="color:${s.emergency_count > 0 ? 'var(--danger)' : 'var(--success)'};">${s.average_health_score}%</div>
          <div class="kpi-meta">${s.emergency_count} Darurat &bull; ${s.low_performance_count} Low &bull; ${s.high_performance_count} Aman</div>
        </div>
      </div>
    </div>

    <!-- Ulasan Lengkap Per Site / Group -->
    <div class="card">
      <div class="card-body">
        <div class="card-header-flex">
          <span class="card-title"><i data-feather="map-pin"></i> Ulasan Lengkap Per Site / Group (Access Point, Switch/Router &amp; PC/Laptop)</span>
          <span class="badge badge-primary">${allSiteNames.length} Site Aktif</span>
        </div>
        <div class="table-responsive">
          <table class="noble-table">
            <thead>
              <tr>
                <th>Site / Group</th>
                <th>Access Point (UP / DOWN)</th>
                <th>Switch &amp; Router (UP / DOWN)</th>
                <th>PC &amp; Laptop (UP / DOWN)</th>
                <th>Rata-rata</th>
                <th>Status Site</th>
              </tr>
            </thead>
            <tbody>${siteSummaryRows || '<tr><td colspan="6" class="text-muted" style="text-align:center;">Belum ada data site.</td></tr>'}</tbody>
          </table>
        </div>
      </div>
    </div>

    <div class="grid-12">
      <div class="card col-7">
        <div class="card-body">
          <div class="card-header-flex">
            <span class="card-title"><i data-feather="bar-chart-2"></i> Skor Kesehatan &amp; Suhu per Perangkat</span>
            <span class="badge badge-primary">Total ${s.total_devices} Perangkat (${s.online_devices} UP)</span>
          </div>
          <div id="fleetBarChart" style="min-height:285px;"></div>
        </div>
      </div>

      <div class="card col-5">
        <div class="card-body">
          <div class="card-header-flex">
            <span class="card-title"><i data-feather="pie-chart"></i> Distribusi Kesehatan Instansi</span>
          </div>
          <div id="healthDonutChart" style="min-height:285px;"></div>
        </div>
      </div>
    </div>
  `;

  initDashboardCharts(s);
}

function initDashboardCharts(stats) {
  const barEl = document.getElementById('fleetBarChart');
  const donutEl = document.getElementById('healthDonutChart');
  const isDark = document.body.classList.contains('dark-theme');
  const gridColor = isDark ? '#172340' : '#f1f3f5';
  const labelColor = isDark ? '#9aa7c0' : '#7987a1';

  if (barEl && window.ApexCharts) {
    const sample = state.devices.slice(0, 12);
    const labels = sample.map((d) => d.operator_name.split(',')[0].slice(0, 14));
    const scores = sample.map((d) => d.overall_health?.score ?? 0);
    const temps = sample.map((d) => Math.round(d.latest_telemetry?.cpu_diag?.temperature_c ?? 0));

    state.charts.fleetBar = new ApexCharts(barEl, {
      chart: { type: 'bar', height: 280, toolbar: { show: false }, fontFamily: 'Roboto, sans-serif', background: 'transparent' },
      theme: { mode: isDark ? 'dark' : 'light' },
      series: [
        { name: 'Skor Kesehatan (%)', data: scores },
        { name: 'Suhu (°C)', data: temps },
      ],
      colors: ['#6571ff', '#ff3366'],
      plotOptions: { bar: { borderRadius: 4, columnWidth: '48%' } },
      dataLabels: { enabled: false },
      xaxis: { categories: labels, labels: { style: { colors: labelColor, fontSize: '11px' } } },
      yaxis: { max: 100, labels: { style: { colors: labelColor } } },
      grid: { borderColor: gridColor },
      legend: { position: 'top', labels: { colors: labelColor } },
    });
    state.charts.fleetBar.render();
  }

  if (donutEl && window.ApexCharts) {
    state.charts.healthDonut = new ApexCharts(donutEl, {
      chart: { type: 'donut', height: 280, fontFamily: 'Roboto, sans-serif', background: 'transparent' },
      theme: { mode: isDark ? 'dark' : 'light' },
      labels: ['High (80–100%)', 'Medium (50–79%)', 'Low (30–49%)', 'Darurat (<30%)'],
      series: [
        stats.high_performance_count,
        stats.medium_performance_count,
        stats.low_performance_count,
        stats.emergency_count,
      ],
      colors: ['#05a34a', '#fbbc06', '#f97316', '#ff3366'],
      legend: { position: 'bottom', labels: { colors: labelColor } },
      plotOptions: {
        pie: {
          donut: {
            size: '65%',
            labels: {
              show: true,
              total: {
                show: true,
                label: 'Rata-rata',
                color: labelColor,
                formatter: () => `${stats.average_health_score}%`,
              },
            },
          },
        },
      },
    });
    state.charts.healthDonut.render();
  }
}

function renderDeviceTableHtml(list) {
  if (!list.length) {
    return `<p class="text-muted" style="padding:20px 0;text-align:center;">Tidak ada perangkat yang cocok dengan filter.</p>`;
  }

  const rows = list
    .map((d) => {
      const t = d.latest_telemetry;
      const h = d.overall_health;
      const cpuTemp = t ? `${t.cpu_diag.temperature_c.toFixed(1)}°C` : '-';
      const psu = t ? statusPill(t.power_diag.psu_status) : '-';
      const storageSummary =
        t && t.storage_diags.length
          ? (() => {
              const minH = Math.min(...t.storage_diags.map((s) => s.health_percent));
              const partCnt = (t.active_partitions || []).length;
              return `<strong>${minH}%</strong><div class="text-muted" style="font-size:11.5px;">${t.storage_diags.length} disk${partCnt ? ` &bull; ${partCnt} partisi` : ''}</div>`;
            })()
          : '-';
      const memStatus = t ? statusPill(t.memory_diag.memtest_status) : '-';
      const batInfo =
        d.device_type === 'laptop'
          ? t?.battery_diag?.present
            ? `${t.battery_diag.health_percent}% (${t.battery_diag.cycle_count} cyc)`
            : 'N/A'
          : '<span class="text-muted">AC Desktop</span>';

      const netInfo = (() => {
        const n = t?.network_diag;
        if (!n) return '<span class="text-muted">-</span>';
        if (n.connection_type === 'WiFi') {
          const stdShort = n.wifi_standard || 'WiFi';
          return `
            <div>
              <span class="badge badge-primary">WiFi</span>
              <strong style="font-size:12px;margin-left:3px;">${n.link_speed_mbps} Mbps</strong>
            </div>
            <div class="text-muted" style="font-size:11px;margin-top:3px;">
              ${esc(stdShort)}${n.wifi_signal_pct ? ` &bull; ${n.wifi_signal_pct}%` : ''}
            </div>
          `;
        }
        const speedBadge = n.is_gigabit_link
          ? `<span class="badge badge-high">1 Gbps (Gigabit)</span>`
          : `<span class="badge badge-medium">${n.link_speed_mbps || 100} Mbps</span>`;
        const warnNote =
          !n.is_gigabit_link && n.driver_supports_gigabit
            ? `<div style="font-size:10.5px;color:var(--warning-dark);margin-top:2px;">Driver Gigabit (Link 100M)</div>`
            : `<div class="text-muted" style="font-size:11px;margin-top:2px;">${n.driver_supports_gigabit ? 'Driver Gigabit' : 'Fast Ethernet'}</div>`;
        return `
          <div><span class="badge badge-neutral">LAN</span> ${speedBadge}</div>
          ${warnNote}
        `;
      })();

      const agentStatusBadge = (() => {
        if (d.online && t) {
          return `<span class="badge badge-high">Agent Ready</span><div class="text-muted" style="font-size:11px;margin-top:2px;">Terinstall &amp; Aktif</div>`;
        }
        if (t) {
          return `<span class="badge badge-medium">Agent Offline</span><div class="text-muted" style="font-size:11px;margin-top:2px;">Terinstall (Standby)</div>`;
        }
        return `<span class="badge badge-emergency">Belum Terinstall</span><div class="text-muted" style="font-size:11px;margin-top:2px;">Menunggu Agent</div>`;
      })();

      const isAdopted = d.adopted !== false;

      return `
        <tr class="${!isAdopted ? 'row-pending' : ''}">
          <td>
            ${powerStatusBadge(d.online)}
            ${deviceUptimeHtml(d)}
            ${!d.online && d.down_mute_note ? `<div class="badge badge-neutral" style="margin-top:3px;font-size:10.5px;white-space:normal;" title="Notif dihentikan">&#128263; ${esc(d.down_mute_note)}</div>` : ''}
          </td>
          <td>${agentStatusBadge}</td>
          <td>
            <div style="font-weight:500;color:var(--text-main);">
              ${esc(d.operator_name)}
              ${!isAdopted ? '<span class="badge badge-medium" style="margin-left:5px;">Menunggu Adopt</span>' : ''}
            </div>
            <div class="text-muted" style="font-size:12px;">${esc(d.department)} &bull; ${esc(d.location)}</div>
          </td>
          <td>
            ${deviceTypeBadge(d.device_type)}
            <div class="mono" style="margin-top:3px;">${esc(t?.specs?.hostname || 'Belum lapor')}</div>
          </td>
          <td>
            <div class="mono">${esc(d.mac_address)}</div>
            <div class="mono text-muted" style="font-size:11.5px;">
              IP: ${esc(d.static_ip)}
              ${d.ip_mismatch ? '<span class="badge badge-emergency" style="margin-left:4px;">IP Berubah</span>' : ''}
            </div>
          </td>
          <td><strong>${cpuTemp}</strong></td>
          <td>${psu}</td>
          <td>${storageSummary}</td>
          <td>${memStatus}</td>
          <td>${batInfo}</td>
          <td>${netInfo}</td>
          <td>${healthPercentBadge(h)}</td>
          <td>
            <div class="action-dropdown">
              <button type="button" class="btn btn-outline-primary btn-sm" onclick="openActionMenu(event, '${esc(d.mac_address)}')">
                Aksi &#9662;
              </button>
            </div>
          </td>
        </tr>
      `;
    })
    .join('');

  return `
    <div class="table-responsive">
      <table class="noble-table">
        <thead>
          <tr>
            <th>Status Device</th>
            <th>Status Agent</th>
            <th>Operator / Site Group</th>
            <th>Perangkat</th>
            <th>MAC (Permanen) &amp; IP</th>
            <th>Suhu CPU</th>
            <th>PSU / Listrik</th>
            <th>Storage</th>
            <th>MemTest</th>
            <th>Baterai</th>
            <th>Jaringan</th>
            <th>Kesehatan</th>
            <th>Aksi</th>
          </tr>
        </thead>
        <tbody>${rows}</tbody>
      </table>
    </div>
  `;
}

// -------------------- View: Devices List (PC & Laptop — Modern Enterprise NOC Style) --------------------
function renderDevices(root) {
  const siteCats = getAllSiteCategories();
  const allPcs = state.devices.filter((d) => {
    if (d.device_type !== 'pc' && d.device_type !== 'laptop') return false;
    if (d.adopted === false && (!d.latest_telemetry || d.latest_telemetry.infra_diag)) return false;
    return true;
  });

  const totalPc = allPcs.length;
  const upPc = allPcs.filter((d) => d.online).length;
  const downPc = totalPc - upPc;
  const desktopCnt = allPcs.filter((d) => d.device_type === 'pc').length;
  const laptopCnt = allPcs.filter((d) => d.device_type === 'laptop').length;
  const pendingCnt = allPcs.filter((d) => d.adopted === false).length;
  const alertCnt = allPcs.filter(
    (d) => d.overall_health?.category === 'emergency' || d.overall_health?.category === 'low_performance'
  ).length;
  const agentReadyCnt = allPcs.filter((d) => d.online && d.latest_telemetry).length;
  const scoredPcs = allPcs.filter((d) => d.overall_health);
  const avgHealth = scoredPcs.length
    ? Math.round(scoredPcs.reduce((a, d) => a + d.overall_health.score, 0) / scoredPcs.length)
    : 0;
  const tempPcs = allPcs.filter((d) => d.latest_telemetry?.cpu_diag?.temperature_c > 0);
  const avgTemp = tempPcs.length
    ? (tempPcs.reduce((a, d) => a + d.latest_telemetry.cpu_diag.temperature_c, 0) / tempPcs.length).toFixed(1)
    : '-';
  const availPct = totalPc > 0 ? Math.round((upPc / totalPc) * 100) : 0;

  const siteNames = [
    ...new Set([
      ...state.sites
        .filter((s) => state.filterSiteCategory === 'all' || s.category === state.filterSiteCategory)
        .map((s) => s.name),
      ...allPcs
        .filter((d) => state.filterSiteCategory === 'all' || getSiteCategoryForDevice(d) === state.filterSiteCategory)
        .map((d) => d.department),
    ]),
  ].filter(Boolean).sort();

  const list = filteredDevices().filter((d) => {
    if (d.device_type !== 'pc' && d.device_type !== 'laptop') return false;
    if (d.adopted === false && (!d.latest_telemetry || d.latest_telemetry.infra_diag)) return false;
    if (state.pcQuickFilter === 'up' && !d.online) return false;
    if (state.pcQuickFilter === 'down' && d.online) return false;
    if (state.pcQuickFilter === 'pc' && d.device_type !== 'pc') return false;
    if (state.pcQuickFilter === 'laptop' && d.device_type !== 'laptop') return false;
    if (state.pcQuickFilter === 'pending' && d.adopted !== false) return false;
    if (
      state.pcQuickFilter === 'alert' &&
      d.overall_health?.category !== 'emergency' &&
      d.overall_health?.category !== 'low_performance'
    ) {
      return false;
    }
    return true;
  });

  const renderHealthMeter = (h) => {
    if (!h) return '<span class="badge badge-neutral">Menunggu</span>';
    const sc = h.score ?? 0;
    const color = scoreHex(sc);
    const shortLbl =
      h.category === 'high_performance'
        ? 'High'
        : h.category === 'medium_performance'
        ? 'Medium'
        : h.category === 'low_performance'
        ? 'Low'
        : 'Darurat';
    return `
      <div class="ap-health-wrap">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;">
          <strong style="font-size:13px;color:${color};">${sc}%</strong>
          <span style="font-size:11px;font-weight:600;color:${color};">${shortLbl}</span>
        </div>
        <div class="ap-health-bar">
          <div class="ap-health-fill" style="width:${Math.min(100, sc)}%;background:${color};"></div>
        </div>
      </div>
    `;
  };

  const tableRows = list
    .map((d) => {
      const t = d.latest_telemetry;
      const h = d.overall_health;
      const isAdopted = d.adopted !== false;
      const cpuTempVal = t?.cpu_diag?.temperature_c;
      const cpuTempColor =
        cpuTempVal == null ? 'var(--text-muted)' : cpuTempVal >= 80 ? 'var(--danger)' : cpuTempVal >= 70 ? 'var(--warning-dark)' : 'var(--success)';
      const cpuTemp = cpuTempVal != null ? `${cpuTempVal.toFixed(1)}°C` : '-';
      const storageMin =
        t && t.storage_diags.length ? Math.min(...t.storage_diags.map((s) => s.health_percent)) : null;
      const batInfo =
        d.device_type === 'laptop' && t?.battery_diag?.present
          ? `Bat ${t.battery_diag.health_percent}%`
          : d.device_type === 'laptop'
          ? 'Laptop'
          : 'AC Desktop';
      const n = t?.network_diag;
      const netLine = n
        ? n.connection_type === 'WiFi'
          ? `<span class="badge badge-primary" style="font-size:10px;padding:1px 6px;">WiFi</span> <strong class="mono" style="font-size:11.5px;">${n.link_speed_mbps}M</strong>`
          : `<span class="badge ${n.is_gigabit_link ? 'badge-high' : 'badge-medium'}" style="font-size:10px;padding:1px 6px;">LAN ${n.is_gigabit_link ? '1G' : (n.link_speed_mbps || 100) + 'M'}</span>`
        : '<span class="text-muted">-</span>';
      const agentPill =
        d.online && t
          ? '<span class="badge badge-high" style="padding:1px 6px;font-size:10px;">Agent Ready</span>'
          : t
          ? '<span class="badge badge-medium" style="padding:1px 6px;font-size:10px;">Standby</span>'
          : '<span class="badge badge-emergency" style="padding:1px 6px;font-size:10px;">Belum Agent</span>';
      const shieldPill = d.shield_adblock
        ? '<span class="badge badge-primary" style="padding:1px 6px;font-size:10px;" title="DiagNode Shield Ad-Blocker Aktif">Shield</span>'
        : '';

      return `
        <tr class="ap-row ${d.online ? 'is-up' : 'is-down'}">
          <td>
            <div class="ap-identity">
              <div class="ap-icon-orb ${d.online ? 'up' : 'down'}">
                <i data-feather="${d.device_type === 'laptop' ? 'laptop' : 'monitor'}"></i>
              </div>
              <div>
                <div class="ap-name">
                  ${esc(d.operator_name)}
                  ${!isAdopted ? '<span class="badge badge-medium" style="margin-left:5px;font-size:10px;">Menunggu Adopt</span>' : ''}
                </div>
                <div class="ap-subline">
                  <span>${esc(d.department)}</span>
                  <span>&bull;</span>
                  <span>${esc(d.location)}</span>
                </div>
              </div>
            </div>
          </td>
          <td>
            ${powerStatusBadge(d.online)}
            ${deviceUptimeHtml(d)}
          </td>
          <td>
            <div class="mono" style="font-weight:600;font-size:12.5px;color:var(--text-main);">${esc(t?.specs?.hostname || 'Belum lapor')}</div>
            <div style="display:flex;align-items:center;gap:4px;flex-wrap:wrap;margin-top:4px;">
              ${deviceTypeBadge(d.device_type)}
              ${agentPill}
              ${shieldPill}
            </div>
          </td>
          <td>
            <span class="ap-ip-chip mono">${esc(d.static_ip)}</span>
            ${d.ip_mismatch ? '<span class="badge badge-emergency" style="font-size:10px;margin-left:3px;">Berubah</span>' : ''}
            <div class="mono text-muted" style="font-size:11px;margin-top:4px;">${esc(d.mac_address)}</div>
          </td>
          <td>
            <div style="font-size:12.5px;">CPU: <strong style="color:${cpuTempColor};">${cpuTemp}</strong> &bull; PSU: ${t ? statusPill(t.power_diag.psu_status) : '-'}</div>
            <div class="text-muted" style="font-size:11px;margin-top:3px;">
              Disk: <strong>${storageMin != null ? `${storageMin}%` : '-'}</strong> &bull; RAM: <strong>${t ? esc(t.memory_diag.memtest_status) : '-'}</strong> &bull; ${batInfo}
            </div>
          </td>
          <td>${netLine}</td>
          <td>${renderHealthMeter(h)}</td>
          <td>
            <div class="ap-quick-actions">
              ${
                !isAdopted
                  ? `<button type="button" class="btn btn-success btn-sm" onclick="openAdoptModal('${esc(d.mac_address)}')" style="padding:5px 9px;">Adopt</button>`
                  : `<button type="button" class="ap-icon-act" onclick="navigate('detail', '${esc(d.mac_address)}')" title="Detail Diagnostik Hardware">
                       <i data-feather="eye"></i>
                     </button>
                     <button type="button" class="ap-icon-act" onclick="triggerDeviceScan('${esc(d.mac_address)}')" title="Scan Virus (Defender)">
                       <i data-feather="shield"></i>
                     </button>`
              }
              <button type="button" class="ap-icon-act" onclick="openLogModal('${esc(d.mac_address)}')" title="Live Ping &amp; Log">
                <i data-feather="terminal"></i>
              </button>
              <div class="action-dropdown">
                <button type="button" class="btn btn-outline-primary btn-sm" onclick="openActionMenu(event, '${esc(d.mac_address)}')" style="padding:5px 9px;">
                  Aksi &#9662;
                </button>
              </div>
            </div>
          </td>
        </tr>
      `;
    })
    .join('');

  const cardItems = list
    .map((d) => {
      const t = d.latest_telemetry;
      const h = d.overall_health;
      const isAdopted = d.adopted !== false;
      const cpuTemp = t?.cpu_diag?.temperature_c != null ? `${t.cpu_diag.temperature_c.toFixed(1)}°C` : '-';
      const storageMin =
        t && t.storage_diags.length ? `${Math.min(...t.storage_diags.map((s) => s.health_percent))}%` : '-';
      const n = t?.network_diag;
      const netStr = n ? `${n.connection_type} ${n.link_speed_mbps}M` : '-';

      return `
        <div class="ap-card-item ${d.online ? 'is-up' : 'is-down'}">
          <div style="display:flex;align-items:flex-start;justify-content:space-between;gap:10px;">
            <div class="ap-identity">
              <div class="ap-icon-orb ${d.online ? 'up' : 'down'}">
                <i data-feather="${d.device_type === 'laptop' ? 'laptop' : 'monitor'}"></i>
              </div>
              <div>
                <div class="ap-name">${esc(d.operator_name)}</div>
                <div class="ap-subline">${esc(d.department)} &bull; ${esc(d.location)}</div>
              </div>
            </div>
            ${powerStatusBadge(d.online)}
          </div>

          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
            <span class="ap-ip-chip mono">${esc(d.static_ip)}</span>
            <span class="mono text-muted" style="font-size:11px;">${esc(t?.specs?.hostname || d.mac_address)}</span>
          </div>

          <div class="ap-card-metrics">
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Uptime / Status</div>
              <div class="ap-metric-val" style="font-size:12px;">${deviceUptimeHtml(d)}</div>
            </div>
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">CPU &amp; PSU</div>
              <div class="ap-metric-val" style="font-size:12px;">${cpuTemp} &bull; ${esc(t?.power_diag?.psu_status || '-')}</div>
            </div>
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Storage &amp; RAM</div>
              <div class="ap-metric-val" style="font-size:12px;">Disk ${storageMin} &bull; ${esc(t?.memory_diag?.memtest_status || '-')}</div>
            </div>
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Jaringan</div>
              <div class="ap-metric-val" style="font-size:12px;">${esc(netStr)}</div>
            </div>
          </div>

          <div>${renderHealthMeter(h)}</div>

          <div class="ap-card-footer">
            <div style="display:flex;gap:4px;flex-wrap:wrap;">
              ${deviceTypeBadge(d.device_type)}
              ${!isAdopted ? '<span class="badge badge-medium" style="font-size:10px;">Pending Adopt</span>' : ''}
            </div>
            <div class="ap-quick-actions">
              ${
                !isAdopted
                  ? `<button type="button" class="btn btn-success btn-sm" onclick="openAdoptModal('${esc(d.mac_address)}')" style="padding:4px 8px;">Adopt</button>`
                  : `<button type="button" class="ap-icon-act" onclick="navigate('detail', '${esc(d.mac_address)}')" title="Detail">
                       <i data-feather="eye"></i>
                     </button>`
              }
              <button type="button" class="ap-icon-act" onclick="openLogModal('${esc(d.mac_address)}')" title="Log &amp; Ping">
                <i data-feather="terminal"></i>
              </button>
              <div class="action-dropdown">
                <button type="button" class="btn btn-outline-primary btn-sm" onclick="openActionMenu(event, '${esc(d.mac_address)}')" style="padding:4px 8px;">
                  Aksi &#9662;
                </button>
              </div>
            </div>
          </div>
        </div>
      `;
    })
    .join('');

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Monitoring PC &amp; Laptop</h3>
        <p class="page-subtitle">NOC Real-time Hardware Diagnostics — Kesehatan CPU, PSU, Storage, RAM, Baterai, Jaringan &amp; Shield Agent</p>
      </div>
      <div class="header-actions">
        <button class="btn btn-light" onclick="refreshAll(false, true)">
          <i data-feather="refresh-cw"></i> Refresh
        </button>
        <button class="btn btn-primary" onclick="state.registerTab='pc_laptop'; navigate('register')">
          <i data-feather="plus"></i> Daftarkan PC / Laptop
        </button>
      </div>
    </div>

    <!-- Modern Enterprise KPI Strip -->
    <div class="ap-kpi-grid">
      <div class="ap-kpi-card">
        <div>
          <div class="ap-kpi-label">Total PC &amp; Laptop</div>
          <div class="ap-kpi-num">${totalPc}</div>
          <div class="ap-kpi-sub">${desktopCnt} PC &bull; ${laptopCnt} Laptop &bull; ${agentReadyCnt} Agent Ready</div>
        </div>
        <div class="kpi-icon-box primary"><i data-feather="monitor"></i></div>
      </div>

      <div class="ap-kpi-card kpi-up">
        <div>
          <div class="ap-kpi-label">Online (UP)</div>
          <div class="ap-kpi-num" style="color:var(--success);">${upPc}</div>
          <div class="ap-kpi-sub">${availPct}% Perangkat Aktif</div>
        </div>
        <div class="kpi-icon-box success"><i data-feather="check-circle"></i></div>
      </div>

      <div class="ap-kpi-card kpi-down">
        <div>
          <div class="ap-kpi-label">Offline / Perlu Perhatian</div>
          <div class="ap-kpi-num" style="color:${alertCnt > 0 ? 'var(--danger)' : 'var(--text-main)'};">${downPc}</div>
          <div class="ap-kpi-sub">${alertCnt} Low/Darurat &bull; ${pendingCnt} Menunggu Adopt</div>
        </div>
        <div class="kpi-icon-box danger"><i data-feather="alert-triangle"></i></div>
      </div>

      <div class="ap-kpi-card kpi-clients">
        <div>
          <div class="ap-kpi-label">Rata-rata Kesehatan</div>
          <div class="ap-kpi-num" style="color:${scoreHex(avgHealth)};">${avgHealth}%</div>
          <div class="ap-kpi-sub">Avg Suhu CPU: <strong class="mono">${avgTemp}°C</strong></div>
        </div>
        <div class="kpi-icon-box primary"><i data-feather="cpu"></i></div>
      </div>
    </div>

    <div class="card">
      <div class="card-body">
        <!-- Quick Filter Pills & View Switcher -->
        <div class="ap-toolbar-top">
          <div class="ap-quick-pills">
            <button type="button" class="ap-pill-btn ${state.pcQuickFilter === 'all' ? 'active' : ''}" onclick="state.pcQuickFilter='all'; state.filterOnline='all'; state.filterType='all'; renderCurrentView();">
              Semua <span class="ap-pill-count">${totalPc}</span>
            </button>
            <button type="button" class="ap-pill-btn pill-up ${state.pcQuickFilter === 'up' ? 'active' : ''}" onclick="state.pcQuickFilter='up'; state.filterOnline='all'; renderCurrentView();">
              UP <span class="ap-pill-count">${upPc}</span>
            </button>
            <button type="button" class="ap-pill-btn pill-down ${state.pcQuickFilter === 'down' ? 'active' : ''}" onclick="state.pcQuickFilter='down'; state.filterOnline='all'; renderCurrentView();">
              DOWN <span class="ap-pill-count">${downPc}</span>
            </button>
            <button type="button" class="ap-pill-btn ${state.pcQuickFilter === 'pc' ? 'active' : ''}" onclick="state.pcQuickFilter='pc'; state.filterType='all'; renderCurrentView();">
              PC <span class="ap-pill-count">${desktopCnt}</span>
            </button>
            <button type="button" class="ap-pill-btn ${state.pcQuickFilter === 'laptop' ? 'active' : ''}" onclick="state.pcQuickFilter='laptop'; state.filterType='all'; renderCurrentView();">
              Laptop <span class="ap-pill-count">${laptopCnt}</span>
            </button>
            ${
              alertCnt > 0
                ? `<button type="button" class="ap-pill-btn pill-down ${state.pcQuickFilter === 'alert' ? 'active' : ''}" onclick="state.pcQuickFilter='alert'; renderCurrentView();">
                     Low/Darurat <span class="ap-pill-count">${alertCnt}</span>
                   </button>`
                : ''
            }
            ${
              pendingCnt > 0
                ? `<button type="button" class="ap-pill-btn ${state.pcQuickFilter === 'pending' ? 'active' : ''}" onclick="state.pcQuickFilter='pending'; renderCurrentView();">
                     Pending Adopt <span class="ap-pill-count">${pendingCnt}</span>
                   </button>`
                : ''
            }
          </div>

          <div class="ap-view-toggle">
            <button type="button" class="ap-view-btn ${state.pcViewMode !== 'grid' ? 'active' : ''}" onclick="state.pcViewMode='table'; renderCurrentView();">
              <i data-feather="list" style="width:14px;height:14px;"></i> Tabel
            </button>
            <button type="button" class="ap-view-btn ${state.pcViewMode === 'grid' ? 'active' : ''}" onclick="state.pcViewMode='grid'; renderCurrentView();">
              <i data-feather="grid" style="width:14px;height:14px;"></i> Kartu
            </button>
          </div>
        </div>

        <!-- Detailed Filters -->
        <div class="filter-bar">
          <select class="form-control" style="max-width:210px;" onchange="state.filterCategory=this.value; renderCurrentView();">
            <option value="all" ${state.filterCategory === 'all' ? 'selected' : ''}>Semua Kategori Performa</option>
            <option value="high_performance" ${state.filterCategory === 'high_performance' ? 'selected' : ''}>High Performance (80–100%)</option>
            <option value="medium_performance" ${state.filterCategory === 'medium_performance' ? 'selected' : ''}>Medium Performance (50–79%)</option>
            <option value="low_performance" ${state.filterCategory === 'low_performance' ? 'selected' : ''}>Low Performance (30–49%)</option>
            <option value="emergency" ${state.filterCategory === 'emergency' ? 'selected' : ''}>Darurat (&lt;30%)</option>
          </select>

          <select class="form-control" style="max-width:180px;" onchange="state.filterOnline=this.value; state.pcQuickFilter='all'; renderCurrentView();">
            <option value="all" ${state.filterOnline === 'all' ? 'selected' : ''}>Semua Status Device</option>
            <option value="on" ${state.filterOnline === 'on' ? 'selected' : ''}>UP (Nyala / Aktif)</option>
            <option value="off" ${state.filterOnline === 'off' ? 'selected' : ''}>DOWN (Sleep / Shutdown)</option>
          </select>

          <select class="form-control" style="max-width:155px;" onchange="state.filterType=this.value; state.pcQuickFilter='all'; renderCurrentView();">
            <option value="all" ${state.filterType === 'all' ? 'selected' : ''}>PC &amp; Laptop</option>
            <option value="pc" ${state.filterType === 'pc' ? 'selected' : ''}>PC Desktop</option>
            <option value="laptop" ${state.filterType === 'laptop' ? 'selected' : ''}>Laptop</option>
          </select>

          <select class="form-control" style="max-width:185px;" onchange="state.filterSiteCategory=this.value; state.filterDept='all'; renderCurrentView();">
            <option value="all" ${state.filterSiteCategory === 'all' ? 'selected' : ''}>Semua Kategori Site</option>
            ${siteCats.map((cat) => `<option value="${esc(cat)}" ${state.filterSiteCategory === cat ? 'selected' : ''}>${esc(cat)}</option>`).join('')}
          </select>

          <select class="form-control" style="max-width:225px;" onchange="state.filterDept=this.value; renderCurrentView();">
            <option value="all">Semua Site / Group</option>
            ${siteNames.map((dep) => `<option value="${esc(dep)}" ${state.filterDept === dep ? 'selected' : ''}>${esc(dep)}</option>`).join('')}
          </select>

          <button type="button" class="btn btn-light btn-sm" onclick="state.pcQuickFilter='all'; resetDeviceFilters()">Reset</button>
          <span class="badge badge-neutral ms-auto">Menampilkan ${list.length} / ${totalPc} Unit</span>
        </div>

        ${
          list.length
            ? state.pcViewMode === 'grid'
              ? `<div class="ap-cards-grid">${cardItems}</div>`
              : `<div class="table-responsive">
                   <table class="ap-table">
                     <thead>
                       <tr>
                         <th>Operator &amp; Site</th>
                         <th>Status &amp; Uptime</th>
                         <th>Hostname &amp; Agent</th>
                         <th>IP &amp; MAC</th>
                         <th>Hardware Vitals</th>
                         <th>Jaringan</th>
                         <th>Performa</th>
                         <th>Aksi Cepat</th>
                       </tr>
                     </thead>
                     <tbody>${tableRows}</tbody>
                   </table>
                 </div>`
            : `<p class="text-muted" style="text-align:center;padding:34px 0;">
                 Tidak ada PC atau Laptop yang cocok dengan filter saat ini.
               </p>`
        }
      </div>
    </div>
  `;
}

// -------------------- View: Access Point (Modern Enterprise NOC Style) --------------------
function renderAccessPoints(root) {
  const siteCats = getAllSiteCategories();
  const allAps = state.devices.filter((d) => d.device_type === 'access_point');
  const totalAp = allAps.length;
  const upAp = allAps.filter((d) => d.online).length;
  const downAp = totalAp - upAp;
  const sshReadyCnt = allAps.filter((d) => d.ssh_username && d.ssh_username.trim()).length;
  const autoRebootCnt = allAps.filter((d) => d.auto_reboot_enabled).length;
  const totalClients = allAps.reduce((acc, d) => acc + (d.latest_telemetry?.infra_diag?.active_clients || 0), 0);
  const latencies = allAps
    .map((d) => d.latest_telemetry?.infra_diag?.ping_latency_ms)
    .filter((v) => typeof v === 'number' && v >= 0);
  const avgPing = latencies.length
    ? (latencies.reduce((a, b) => a + b, 0) / latencies.length).toFixed(1)
    : '-';
  const availPct = totalAp > 0 ? Math.round((upAp / totalAp) * 100) : 0;

  const siteNames = [
    ...new Set([
      ...state.sites
        .filter((s) => state.filterSiteCategory === 'all' || s.category === state.filterSiteCategory)
        .map((s) => s.name),
      ...allAps
        .filter((d) => state.filterSiteCategory === 'all' || getSiteCategoryForDevice(d) === state.filterSiteCategory)
        .map((d) => d.department),
    ]),
  ].filter(Boolean).sort();

  const list = allAps.filter((d) => {
    if (state.apQuickFilter === 'up' && !d.online) return false;
    if (state.apQuickFilter === 'down' && d.online) return false;
    if (state.apQuickFilter === 'ssh' && !(d.ssh_username && d.ssh_username.trim())) return false;
    if (state.apQuickFilter === 'sched' && !d.auto_reboot_enabled) return false;
    if (state.filterCategory !== 'all') {
      if ((d.overall_health?.category || 'pending') !== state.filterCategory) return false;
    }
    if (state.filterOnline === 'on' && !d.online) return false;
    if (state.filterOnline === 'off' && d.online) return false;
    if (state.filterSiteCategory !== 'all' && getSiteCategoryForDevice(d) !== state.filterSiteCategory) return false;
    if (state.filterDept !== 'all' && d.department !== state.filterDept) return false;
    if (state.searchQuery) {
      const hay = `${d.operator_name} ${d.mac_address} ${d.static_ip} ${d.department} ${d.location} ${d.notes} ${d.device_model || ''}`.toLowerCase();
      if (!hay.includes(state.searchQuery)) return false;
    }
    return true;
  });

  const renderLatencyPill = (ms) => {
    if (ms == null) return '<span class="text-muted mono" style="font-size:11.5px;">Ping: -</span>';
    const cls = ms <= 15 ? 'var(--success)' : ms <= 60 ? 'var(--warning-dark)' : 'var(--danger)';
    return `<span class="mono" style="font-size:11.5px;font-weight:600;color:${cls};">${ms.toFixed(1)} ms</span>`;
  };

  const renderHealthMeter = (h) => {
    if (!h) return '<span class="badge badge-neutral">Menunggu</span>';
    const sc = h.score ?? 0;
    const color = scoreHex(sc);
    const shortLbl =
      h.category === 'high_performance'
        ? 'High'
        : h.category === 'medium_performance'
        ? 'Medium'
        : h.category === 'low_performance'
        ? 'Low'
        : 'Darurat';
    return `
      <div class="ap-health-wrap">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;">
          <strong style="font-size:13px;color:${color};">${sc}%</strong>
          <span style="font-size:11px;font-weight:600;color:${color};">${shortLbl}</span>
        </div>
        <div class="ap-health-bar">
          <div class="ap-health-fill" style="width:${Math.min(100, sc)}%;background:${color};"></div>
        </div>
      </div>
    `;
  };

  const tableRows = list
    .map((d) => {
      const t = d.latest_telemetry;
      const inf = t?.infra_diag;
      const h = d.overall_health;
      const vendorModel = inf ? `${esc(inf.vendor)} ${esc(inf.model)}` : esc(d.device_model || d.notes || 'Access Point');
      const uplink = inf
        ? `<span class="badge ${inf.uplink_speed_mbps >= 1000 ? 'badge-high' : 'badge-medium'}" style="font-size:11px;">${esc(inf.uplink_label)}</span>`
        : '<span class="text-muted">-</span>';
      const triggerLbl = (d.probe_mode || 'ping').toUpperCase().replace('_', '+');
      const hasSsh = Boolean(d.ssh_username && d.ssh_username.trim());
      const sshBadge = hasSsh
        ? '<span class="badge badge-high" style="padding:1px 6px;font-size:10px;" title="Kredensial SSH tersimpan permanen">SSH</span>'
        : '';
      const schedBadge = d.auto_reboot_enabled
        ? `<span class="badge badge-medium" style="padding:1px 6px;font-size:10px;" title="Auto-Restart setiap ${d.auto_reboot_interval_days || 7} hari jam ${esc(d.auto_reboot_time || '03:00')} WIB">&#8635; ${d.auto_reboot_interval_days || 7}h @ ${esc(d.auto_reboot_time || '03:00')}</span>`
        : '';

      return `
        <tr class="ap-row ${d.online ? 'is-up' : 'is-down'}">
          <td>
            <div class="ap-identity">
              <div class="ap-icon-orb ${d.online ? 'up' : 'down'}" title="${d.online ? 'Online / UP' : 'Offline / DOWN'}">
                <i data-feather="${d.online ? 'wifi' : 'wifi-off'}"></i>
              </div>
              <div>
                <div class="ap-name">${esc(d.operator_name)}</div>
                <div class="ap-subline">
                  <span>${esc(d.department)}</span>
                  <span>&bull;</span>
                  <span>${esc(d.location)}</span>
                </div>
                ${!d.online && d.down_mute_note ? `<div class="badge badge-neutral" style="margin-top:4px;font-size:10.5px;white-space:normal;">&#128263; ${esc(d.down_mute_note)}</div>` : ''}
              </div>
            </div>
          </td>
          <td>
            ${powerStatusBadge(d.online)}
            ${deviceUptimeHtml(d)}
          </td>
          <td>
            <div style="font-weight:500;font-size:13px;color:var(--text-main);">${vendorModel}</div>
            <div style="display:flex;align-items:center;gap:4px;flex-wrap:wrap;margin-top:4px;">
              <span class="badge badge-neutral mono" style="padding:1px 6px;font-size:10px;">FW ${esc(inf?.firmware_version || '-')}</span>
              <span class="badge badge-primary" style="padding:1px 6px;font-size:10px;">${triggerLbl}</span>
              ${sshBadge}
              ${schedBadge}
            </div>
          </td>
          <td>
            <span class="ap-ip-chip mono">${esc(d.static_ip)}</span>
            <div class="mono text-muted" style="font-size:11px;margin-top:4px;">${esc(d.mac_address)}</div>
          </td>
          <td>
            <div>${uplink}</div>
            <div style="margin-top:4px;">${renderLatencyPill(inf?.ping_latency_ms)}</div>
          </td>
          <td>
            <div style="font-size:12.5px;"><strong>${inf ? inf.active_clients : 0}</strong> <span class="text-muted">client</span></div>
            <div class="text-muted" style="font-size:11px;margin-top:2px;">
              ${inf ? `${inf.board_temp_c.toFixed(0)}°C &bull; ${inf.poe_watts > 0 ? `${inf.poe_watts.toFixed(1)}W PoE` : 'DC'}` : '-'}
            </div>
          </td>
          <td>${renderHealthMeter(h)}</td>
          <td>
            <div class="ap-quick-actions">
              <button type="button" class="ap-icon-act" onclick="triggerProbe('${esc(d.mac_address)}')" title="Cek Kesehatan / Probe Sekarang">
                <i data-feather="activity"></i>
              </button>
              <button type="button" class="ap-icon-act act-reboot" onclick="openRebootApModal('${esc(d.mac_address)}')" title="SSH Reboot &amp; Jadwal Auto-Restart">
                <i data-feather="rotate-cw"></i>
              </button>
              <button type="button" class="ap-icon-act" onclick="openLogModal('${esc(d.mac_address)}')" title="Live Ping &amp; Log">
                <i data-feather="terminal"></i>
              </button>
              <div class="action-dropdown">
                <button type="button" class="btn btn-outline-primary btn-sm" onclick="openActionMenu(event, '${esc(d.mac_address)}')" style="padding:5px 9px;">
                  Aksi &#9662;
                </button>
              </div>
            </div>
          </td>
        </tr>
      `;
    })
    .join('');

  const cardItems = list
    .map((d) => {
      const inf = d.latest_telemetry?.infra_diag;
      const h = d.overall_health;
      const vendorModel = inf ? `${esc(inf.vendor)} ${esc(inf.model)}` : esc(d.device_model || d.notes || 'Access Point');
      const hasSsh = Boolean(d.ssh_username && d.ssh_username.trim());
      return `
        <div class="ap-card-item ${d.online ? 'is-up' : 'is-down'}">
          <div style="display:flex;align-items:flex-start;justify-content:space-between;gap:10px;">
            <div class="ap-identity">
              <div class="ap-icon-orb ${d.online ? 'up' : 'down'}">
                <i data-feather="${d.online ? 'wifi' : 'wifi-off'}"></i>
              </div>
              <div>
                <div class="ap-name">${esc(d.operator_name)}</div>
                <div class="ap-subline">${esc(d.department)} &bull; ${esc(d.location)}</div>
              </div>
            </div>
            ${powerStatusBadge(d.online)}
          </div>

          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
            <span class="ap-ip-chip mono">${esc(d.static_ip)}</span>
            <span class="mono text-muted" style="font-size:11px;">${esc(d.mac_address)}</span>
          </div>

          <div class="ap-card-metrics">
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Uptime / Status</div>
              <div class="ap-metric-val" style="font-size:12px;">${deviceUptimeHtml(d)}</div>
            </div>
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Uplink &amp; Ping</div>
              <div class="ap-metric-val" style="font-size:12px;">${inf ? esc(inf.uplink_label) : '-'} &bull; ${renderLatencyPill(inf?.ping_latency_ms)}</div>
            </div>
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Model / FW</div>
              <div class="ap-metric-val" style="font-size:11.5px;">${vendorModel}</div>
            </div>
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Client &amp; PoE</div>
              <div class="ap-metric-val" style="font-size:12px;">${inf ? `${inf.active_clients} client &bull; ${inf.poe_watts > 0 ? `${inf.poe_watts.toFixed(1)}W` : 'DC'}` : '-'}</div>
            </div>
          </div>

          <div>${renderHealthMeter(h)}</div>

          <div class="ap-card-footer">
            <div style="display:flex;gap:4px;flex-wrap:wrap;">
              ${hasSsh ? '<span class="badge badge-high" style="font-size:10px;">SSH OK</span>' : ''}
              ${d.auto_reboot_enabled ? `<span class="badge badge-medium" style="font-size:10px;">&#8635; ${d.auto_reboot_interval_days || 7}h @ ${esc(d.auto_reboot_time || '03:00')}</span>` : ''}
            </div>
            <div class="ap-quick-actions">
              <button type="button" class="ap-icon-act" onclick="triggerProbe('${esc(d.mac_address)}')" title="Probe">
                <i data-feather="activity"></i>
              </button>
              <button type="button" class="ap-icon-act act-reboot" onclick="openRebootApModal('${esc(d.mac_address)}')" title="SSH Reboot">
                <i data-feather="rotate-cw"></i>
              </button>
              <button type="button" class="ap-icon-act" onclick="openLogModal('${esc(d.mac_address)}')" title="Log &amp; Ping">
                <i data-feather="terminal"></i>
              </button>
              <div class="action-dropdown">
                <button type="button" class="btn btn-outline-primary btn-sm" onclick="openActionMenu(event, '${esc(d.mac_address)}')" style="padding:4px 8px;">
                  Aksi &#9662;
                </button>
              </div>
            </div>
          </div>
        </div>
      `;
    })
    .join('');

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Monitoring Access Point</h3>
        <p class="page-subtitle">NOC Real-time Wireless Infrastructure — Status UP/DOWN, Uptime, Uplink, PoE, Performa &amp; SSH Auto-Restart</p>
      </div>
      <div class="header-actions">
        <button class="btn btn-light" onclick="refreshAll(false, true)">
          <i data-feather="refresh-cw"></i> Refresh
        </button>
        <button class="btn btn-primary" onclick="state.registerTab='access_point'; navigate('register')">
          <i data-feather="plus"></i> Tambah Access Point
        </button>
      </div>
    </div>

    <!-- Modern Enterprise KPI Strip -->
    <div class="ap-kpi-grid">
      <div class="ap-kpi-card">
        <div>
          <div class="ap-kpi-label">Total Access Point</div>
          <div class="ap-kpi-num">${totalAp}</div>
          <div class="ap-kpi-sub">${sshReadyCnt} SSH Ready &bull; ${autoRebootCnt} Auto-Reboot</div>
        </div>
        <div class="kpi-icon-box primary"><i data-feather="wifi"></i></div>
      </div>

      <div class="ap-kpi-card kpi-up">
        <div>
          <div class="ap-kpi-label">Online (UP)</div>
          <div class="ap-kpi-num" style="color:var(--success);">${upAp}</div>
          <div class="ap-kpi-sub">${availPct}% Ketersediaan Jaringan</div>
        </div>
        <div class="kpi-icon-box success"><i data-feather="check-circle"></i></div>
      </div>

      <div class="ap-kpi-card kpi-down">
        <div>
          <div class="ap-kpi-label">Offline (DOWN)</div>
          <div class="ap-kpi-num" style="color:${downAp > 0 ? 'var(--danger)' : 'var(--text-main)'};">${downAp}</div>
          <div class="ap-kpi-sub">${downAp > 0 ? 'Perlu pengecekan segera' : 'Seluruh AP aktif normal'}</div>
        </div>
        <div class="kpi-icon-box danger"><i data-feather="wifi-off"></i></div>
      </div>

      <div class="ap-kpi-card kpi-clients">
        <div>
          <div class="ap-kpi-label">Client &amp; Rata-rata Ping</div>
          <div class="ap-kpi-num">${totalClients}</div>
          <div class="ap-kpi-sub">Avg Latency: <strong class="mono">${avgPing} ms</strong></div>
        </div>
        <div class="kpi-icon-box primary"><i data-feather="users"></i></div>
      </div>
    </div>

    <div class="card">
      <div class="card-body">
        <!-- Quick Filter Pills & View Switcher -->
        <div class="ap-toolbar-top">
          <div class="ap-quick-pills">
            <button type="button" class="ap-pill-btn ${state.apQuickFilter === 'all' ? 'active' : ''}" onclick="state.apQuickFilter='all'; state.filterOnline='all'; renderCurrentView();">
              Semua <span class="ap-pill-count">${totalAp}</span>
            </button>
            <button type="button" class="ap-pill-btn pill-up ${state.apQuickFilter === 'up' ? 'active' : ''}" onclick="state.apQuickFilter='up'; state.filterOnline='all'; renderCurrentView();">
              UP <span class="ap-pill-count">${upAp}</span>
            </button>
            <button type="button" class="ap-pill-btn pill-down ${state.apQuickFilter === 'down' ? 'active' : ''}" onclick="state.apQuickFilter='down'; state.filterOnline='all'; renderCurrentView();">
              DOWN <span class="ap-pill-count">${downAp}</span>
            </button>
            <button type="button" class="ap-pill-btn ${state.apQuickFilter === 'ssh' ? 'active' : ''}" onclick="state.apQuickFilter='ssh'; renderCurrentView();">
              SSH Ready <span class="ap-pill-count">${sshReadyCnt}</span>
            </button>
            <button type="button" class="ap-pill-btn ${state.apQuickFilter === 'sched' ? 'active' : ''}" onclick="state.apQuickFilter='sched'; renderCurrentView();">
              Auto-Reboot <span class="ap-pill-count">${autoRebootCnt}</span>
            </button>
          </div>

          <div class="ap-view-toggle">
            <button type="button" class="ap-view-btn ${state.apViewMode !== 'grid' ? 'active' : ''}" onclick="state.apViewMode='table'; renderCurrentView();">
              <i data-feather="list" style="width:14px;height:14px;"></i> Tabel
            </button>
            <button type="button" class="ap-view-btn ${state.apViewMode === 'grid' ? 'active' : ''}" onclick="state.apViewMode='grid'; renderCurrentView();">
              <i data-feather="grid" style="width:14px;height:14px;"></i> Kartu
            </button>
          </div>
        </div>

        <!-- Detailed Filters -->
        <div class="filter-bar">
          <select class="form-control" style="max-width:210px;" onchange="state.filterCategory=this.value; renderCurrentView();">
            <option value="all" ${state.filterCategory === 'all' ? 'selected' : ''}>Semua Kategori Performa</option>
            <option value="high_performance" ${state.filterCategory === 'high_performance' ? 'selected' : ''}>High Performance (80–100%)</option>
            <option value="medium_performance" ${state.filterCategory === 'medium_performance' ? 'selected' : ''}>Medium Performance (50–79%)</option>
            <option value="low_performance" ${state.filterCategory === 'low_performance' ? 'selected' : ''}>Low Performance (30–49%)</option>
            <option value="emergency" ${state.filterCategory === 'emergency' ? 'selected' : ''}>Darurat (&lt;30%)</option>
          </select>

          <select class="form-control" style="max-width:185px;" onchange="state.filterOnline=this.value; state.apQuickFilter='all'; renderCurrentView();">
            <option value="all" ${state.filterOnline === 'all' ? 'selected' : ''}>Semua Status Device</option>
            <option value="on" ${state.filterOnline === 'on' ? 'selected' : ''}>UP (Aktif / Online)</option>
            <option value="off" ${state.filterOnline === 'off' ? 'selected' : ''}>DOWN (Putus / Offline)</option>
          </select>

          <select class="form-control" style="max-width:185px;" onchange="state.filterSiteCategory=this.value; state.filterDept='all'; renderCurrentView();">
            <option value="all" ${state.filterSiteCategory === 'all' ? 'selected' : ''}>Semua Kategori Site</option>
            ${siteCats.map((cat) => `<option value="${esc(cat)}" ${state.filterSiteCategory === cat ? 'selected' : ''}>${esc(cat)}</option>`).join('')}
          </select>

          <select class="form-control" style="max-width:230px;" onchange="state.filterDept=this.value; renderCurrentView();">
            <option value="all">Semua Site / Group</option>
            ${siteNames.map((dep) => `<option value="${esc(dep)}" ${state.filterDept === dep ? 'selected' : ''}>${esc(dep)}</option>`).join('')}
          </select>

          <button type="button" class="btn btn-light btn-sm" onclick="state.apQuickFilter='all'; resetDeviceFilters()">Reset</button>
          <span class="badge badge-neutral ms-auto">Menampilkan ${list.length} / ${totalAp} AP</span>
        </div>

        ${
          list.length
            ? state.apViewMode === 'grid'
              ? `<div class="ap-cards-grid">${cardItems}</div>`
              : `<div class="table-responsive">
                   <table class="ap-table">
                     <thead>
                       <tr>
                         <th>Access Point &amp; Lokasi</th>
                         <th>Status &amp; Uptime</th>
                         <th>Perangkat &amp; Fitur</th>
                         <th>IP &amp; MAC</th>
                         <th>Uplink &amp; Ping</th>
                         <th>Client &amp; Daya</th>
                         <th>Performa</th>
                         <th>Aksi Cepat</th>
                       </tr>
                     </thead>
                     <tbody>${tableRows}</tbody>
                   </table>
                 </div>`
            : `<p class="text-muted" style="text-align:center;padding:34px 0;">
                 Tidak ada Access Point yang cocok dengan filter saat ini.
               </p>`
        }
      </div>
    </div>
  `;
}

// -------------------- View: Switch Manage & Router (Modern Enterprise NOC Style) --------------------
function renderNetworkDevices(root) {
  const siteCats = getAllSiteCategories();
  const allNet = state.devices.filter((d) => d.device_type === 'switch_manage' || d.device_type === 'router');
  const totalNet = allNet.length;
  const upNet = allNet.filter((d) => d.online).length;
  const downNet = totalNet - upNet;
  const swCnt = allNet.filter((d) => d.device_type === 'switch_manage').length;
  const rtCnt = allNet.filter((d) => d.device_type === 'router').length;
  const sshReadyCnt = allNet.filter((d) => d.ssh_username && d.ssh_username.trim()).length;
  const autoRebootCnt = allNet.filter((d) => d.auto_reboot_enabled).length;
  const totalActivePorts = allNet.reduce((acc, d) => acc + (d.latest_telemetry?.infra_diag?.active_clients || 0), 0);
  const latencies = allNet
    .map((d) => d.latest_telemetry?.infra_diag?.ping_latency_ms)
    .filter((v) => typeof v === 'number' && v >= 0);
  const avgPing = latencies.length
    ? (latencies.reduce((a, b) => a + b, 0) / latencies.length).toFixed(1)
    : '-';
  const availPct = totalNet > 0 ? Math.round((upNet / totalNet) * 100) : 0;

  const siteNames = [
    ...new Set([
      ...state.sites
        .filter((s) => state.filterSiteCategory === 'all' || s.category === state.filterSiteCategory)
        .map((s) => s.name),
      ...allNet
        .filter((d) => state.filterSiteCategory === 'all' || getSiteCategoryForDevice(d) === state.filterSiteCategory)
        .map((d) => d.department),
    ]),
  ].filter(Boolean).sort();

  const list = allNet.filter((d) => {
    if (state.swQuickFilter === 'up' && !d.online) return false;
    if (state.swQuickFilter === 'down' && d.online) return false;
    if (state.swQuickFilter === 'switch_manage' && d.device_type !== 'switch_manage') return false;
    if (state.swQuickFilter === 'router' && d.device_type !== 'router') return false;
    if (state.swQuickFilter === 'ssh' && !(d.ssh_username && d.ssh_username.trim())) return false;
    if (state.swQuickFilter === 'sched' && !d.auto_reboot_enabled) return false;
    if (state.filterInfraType !== 'all' && d.device_type !== state.filterInfraType) return false;
    if (state.filterCategory !== 'all') {
      if ((d.overall_health?.category || 'pending') !== state.filterCategory) return false;
    }
    if (state.filterOnline === 'on' && !d.online) return false;
    if (state.filterOnline === 'off' && d.online) return false;
    if (state.filterSiteCategory !== 'all' && getSiteCategoryForDevice(d) !== state.filterSiteCategory) return false;
    if (state.filterDept !== 'all' && d.department !== state.filterDept) return false;
    if (state.searchQuery) {
      const hay = `${d.operator_name} ${d.mac_address} ${d.static_ip} ${d.department} ${d.location} ${d.notes} ${d.device_model || ''}`.toLowerCase();
      if (!hay.includes(state.searchQuery)) return false;
    }
    return true;
  });

  const renderLatencyPill = (ms) => {
    if (ms == null) return '<span class="text-muted mono" style="font-size:11.5px;">Ping: -</span>';
    const cls = ms <= 15 ? 'var(--success)' : ms <= 60 ? 'var(--warning-dark)' : 'var(--danger)';
    return `<span class="mono" style="font-size:11.5px;font-weight:600;color:${cls};">${ms.toFixed(1)} ms</span>`;
  };

  const renderHealthMeter = (h) => {
    if (!h) return '<span class="badge badge-neutral">Menunggu</span>';
    const sc = h.score ?? 0;
    const color = scoreHex(sc);
    const shortLbl =
      h.category === 'high_performance'
        ? 'High'
        : h.category === 'medium_performance'
        ? 'Medium'
        : h.category === 'low_performance'
        ? 'Low'
        : 'Darurat';
    return `
      <div class="ap-health-wrap">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;">
          <strong style="font-size:13px;color:${color};">${sc}%</strong>
          <span style="font-size:11px;font-weight:600;color:${color};">${shortLbl}</span>
        </div>
        <div class="ap-health-bar">
          <div class="ap-health-fill" style="width:${Math.min(100, sc)}%;background:${color};"></div>
        </div>
      </div>
    `;
  };

  const tableRows = list
    .map((d) => {
      const t = d.latest_telemetry;
      const inf = t?.infra_diag;
      const h = d.overall_health;
      const vendorModel = inf ? `${esc(inf.vendor)} ${esc(inf.model)}` : esc(d.device_model || d.notes || '-');
      const uplink = inf
        ? `<span class="badge ${inf.uplink_speed_mbps >= 1000 ? 'badge-high' : 'badge-medium'}" style="font-size:11px;">${esc(inf.uplink_label)}</span>`
        : '<span class="text-muted">-</span>';
      const portsSummary = inf
        ? d.device_type === 'switch_manage'
          ? `<strong>${inf.active_clients}/${inf.total_ports}</strong> <span class="text-muted">Port UP</span>`
          : `<strong>${inf.active_clients}</strong> <span class="text-muted">Leases</span>`
        : '-';
      const cpuTemp = inf
        ? `CPU ${inf.cpu_usage_pct.toFixed(0)}% &bull; ${inf.board_temp_c.toFixed(0)}°C`
        : '-';
      const openPorts =
        inf && inf.open_ports.length
          ? inf.open_ports.map((p) => `<span class="badge badge-neutral mono" style="padding:1px 5px;font-size:10px;margin:1px;">${p}</span>`).join(' ')
          : '';
      const triggerLbl = (d.probe_mode || 'ping').toUpperCase().replace('_', '+');
      const hasSsh = Boolean(d.ssh_username && d.ssh_username.trim());
      const sshBadge = hasSsh
        ? '<span class="badge badge-high" style="padding:1px 6px;font-size:10px;" title="Kredensial SSH tersimpan permanen">SSH</span>'
        : '';
      const schedBadge = d.auto_reboot_enabled
        ? `<span class="badge badge-medium" style="padding:1px 6px;font-size:10px;" title="Auto-Restart setiap ${d.auto_reboot_interval_days || 7} hari jam ${esc(d.auto_reboot_time || '03:00')} WIB">&#8635; ${d.auto_reboot_interval_days || 7}h @ ${esc(d.auto_reboot_time || '03:00')}</span>`
        : '';

      return `
        <tr class="ap-row ${d.online ? 'is-up' : 'is-down'}">
          <td>
            <div class="ap-identity">
              <div class="ap-icon-orb ${d.online ? 'up' : 'down'}">
                <i data-feather="${d.device_type === 'router' ? 'share-2' : 'server'}"></i>
              </div>
              <div>
                <div class="ap-name">${esc(d.operator_name)}</div>
                <div class="ap-subline">
                  <span>${esc(d.department)}</span>
                  <span>&bull;</span>
                  <span>${esc(d.location)}</span>
                </div>
                ${!d.online && d.down_mute_note ? `<div class="badge badge-neutral" style="margin-top:4px;font-size:10.5px;white-space:normal;">&#128263; ${esc(d.down_mute_note)}</div>` : ''}
              </div>
            </div>
          </td>
          <td>
            ${powerStatusBadge(d.online)}
            ${deviceUptimeHtml(d)}
          </td>
          <td>
            <div style="font-weight:500;font-size:13px;color:var(--text-main);">${vendorModel}</div>
            <div style="display:flex;align-items:center;gap:4px;flex-wrap:wrap;margin-top:4px;">
              ${deviceTypeBadge(d.device_type)}
              <span class="badge badge-primary" style="padding:1px 6px;font-size:10px;">${triggerLbl}</span>
              ${sshBadge}
              ${schedBadge}
            </div>
          </td>
          <td>
            <span class="ap-ip-chip mono">${esc(d.static_ip)}</span>
            <div class="mono text-muted" style="font-size:11px;margin-top:4px;">${esc(d.mac_address)}</div>
          </td>
          <td>
            <div>${uplink}</div>
            <div style="margin-top:4px;">${renderLatencyPill(inf?.ping_latency_ms)}</div>
          </td>
          <td>
            <div style="font-size:12.5px;">${portsSummary}</div>
            <div class="text-muted" style="font-size:11px;margin-top:2px;">${cpuTemp}</div>
            ${openPorts ? `<div style="margin-top:3px;">${openPorts}</div>` : ''}
          </td>
          <td>${renderHealthMeter(h)}</td>
          <td>
            <div class="ap-quick-actions">
              <button type="button" class="ap-icon-act" onclick="triggerProbe('${esc(d.mac_address)}')" title="Cek Kesehatan / Probe Sekarang">
                <i data-feather="activity"></i>
              </button>
              <button type="button" class="ap-icon-act act-reboot" onclick="openRebootApModal('${esc(d.mac_address)}')" title="SSH Reboot &amp; Jadwal Auto-Restart">
                <i data-feather="rotate-cw"></i>
              </button>
              <button type="button" class="ap-icon-act" onclick="openLogModal('${esc(d.mac_address)}')" title="Live Ping &amp; Log">
                <i data-feather="terminal"></i>
              </button>
              <div class="action-dropdown">
                <button type="button" class="btn btn-outline-primary btn-sm" onclick="openActionMenu(event, '${esc(d.mac_address)}')" style="padding:5px 9px;">
                  Aksi &#9662;
                </button>
              </div>
            </div>
          </td>
        </tr>
      `;
    })
    .join('');

  const cardItems = list
    .map((d) => {
      const inf = d.latest_telemetry?.infra_diag;
      const h = d.overall_health;
      const vendorModel = inf ? `${esc(inf.vendor)} ${esc(inf.model)}` : esc(d.device_model || d.notes || '-');
      const hasSsh = Boolean(d.ssh_username && d.ssh_username.trim());
      const portsSummary = inf
        ? d.device_type === 'switch_manage'
          ? `${inf.active_clients}/${inf.total_ports} Port UP`
          : `${inf.active_clients} Leases`
        : '-';
      return `
        <div class="ap-card-item ${d.online ? 'is-up' : 'is-down'}">
          <div style="display:flex;align-items:flex-start;justify-content:space-between;gap:10px;">
            <div class="ap-identity">
              <div class="ap-icon-orb ${d.online ? 'up' : 'down'}">
                <i data-feather="${d.device_type === 'router' ? 'share-2' : 'server'}"></i>
              </div>
              <div>
                <div class="ap-name">${esc(d.operator_name)}</div>
                <div class="ap-subline">${esc(d.department)} &bull; ${esc(d.location)}</div>
              </div>
            </div>
            ${powerStatusBadge(d.online)}
          </div>

          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
            <span class="ap-ip-chip mono">${esc(d.static_ip)}</span>
            <span class="mono text-muted" style="font-size:11px;">${esc(d.mac_address)}</span>
          </div>

          <div class="ap-card-metrics">
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Uptime / Status</div>
              <div class="ap-metric-val" style="font-size:12px;">${deviceUptimeHtml(d)}</div>
            </div>
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Uplink &amp; Ping</div>
              <div class="ap-metric-val" style="font-size:12px;">${inf ? esc(inf.uplink_label) : '-'} &bull; ${renderLatencyPill(inf?.ping_latency_ms)}</div>
            </div>
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Model</div>
              <div class="ap-metric-val" style="font-size:11.5px;">${vendorModel}</div>
            </div>
            <div class="ap-metric-box">
              <div class="ap-metric-lbl">Port &amp; CPU</div>
              <div class="ap-metric-val" style="font-size:12px;">${portsSummary} ${inf ? `&bull; ${inf.board_temp_c.toFixed(0)}°C` : ''}</div>
            </div>
          </div>

          <div>${renderHealthMeter(h)}</div>

          <div class="ap-card-footer">
            <div style="display:flex;gap:4px;flex-wrap:wrap;">
              ${deviceTypeBadge(d.device_type)}
              ${hasSsh ? '<span class="badge badge-high" style="font-size:10px;">SSH OK</span>' : ''}
              ${d.auto_reboot_enabled ? `<span class="badge badge-medium" style="font-size:10px;">&#8635; ${d.auto_reboot_interval_days || 7}h @ ${esc(d.auto_reboot_time || '03:00')}</span>` : ''}
            </div>
            <div class="ap-quick-actions">
              <button type="button" class="ap-icon-act" onclick="triggerProbe('${esc(d.mac_address)}')" title="Probe">
                <i data-feather="activity"></i>
              </button>
              <button type="button" class="ap-icon-act act-reboot" onclick="openRebootApModal('${esc(d.mac_address)}')" title="SSH Reboot">
                <i data-feather="rotate-cw"></i>
              </button>
              <button type="button" class="ap-icon-act" onclick="openLogModal('${esc(d.mac_address)}')" title="Log &amp; Ping">
                <i data-feather="terminal"></i>
              </button>
              <div class="action-dropdown">
                <button type="button" class="btn btn-outline-primary btn-sm" onclick="openActionMenu(event, '${esc(d.mac_address)}')" style="padding:4px 8px;">
                  Aksi &#9662;
                </button>
              </div>
            </div>
          </div>
        </div>
      `;
    })
    .join('');

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Monitoring Switch Manage &amp; Router</h3>
        <p class="page-subtitle">NOC Real-time Core Switching &amp; Routing — Status UP/DOWN, Uptime, Port, Uplink, Performa &amp; SSH Auto-Restart</p>
      </div>
      <div class="header-actions">
        <button class="btn btn-light" onclick="refreshAll(false, true)">
          <i data-feather="refresh-cw"></i> Refresh
        </button>
        <button class="btn btn-primary" onclick="state.registerTab='switch_router'; navigate('register')">
          <i data-feather="plus"></i> Tambah Switch / Router
        </button>
      </div>
    </div>

    <!-- Modern Enterprise KPI Strip -->
    <div class="ap-kpi-grid">
      <div class="ap-kpi-card">
        <div>
          <div class="ap-kpi-label">Total Switch &amp; Router</div>
          <div class="ap-kpi-num">${totalNet}</div>
          <div class="ap-kpi-sub">${swCnt} Switch &bull; ${rtCnt} Router &bull; ${sshReadyCnt} SSH Ready</div>
        </div>
        <div class="kpi-icon-box primary"><i data-feather="server"></i></div>
      </div>

      <div class="ap-kpi-card kpi-up">
        <div>
          <div class="ap-kpi-label">Online (UP)</div>
          <div class="ap-kpi-num" style="color:var(--success);">${upNet}</div>
          <div class="ap-kpi-sub">${availPct}% Ketersediaan Jaringan</div>
        </div>
        <div class="kpi-icon-box success"><i data-feather="check-circle"></i></div>
      </div>

      <div class="ap-kpi-card kpi-down">
        <div>
          <div class="ap-kpi-label">Offline (DOWN)</div>
          <div class="ap-kpi-num" style="color:${downNet > 0 ? 'var(--danger)' : 'var(--text-main)'};">${downNet}</div>
          <div class="ap-kpi-sub">${downNet > 0 ? 'Perlu pengecekan segera' : 'Seluruh Switch/Router normal'}</div>
        </div>
        <div class="kpi-icon-box danger"><i data-feather="alert-octagon"></i></div>
      </div>

      <div class="ap-kpi-card kpi-clients">
        <div>
          <div class="ap-kpi-label">Port Aktif &amp; Avg Ping</div>
          <div class="ap-kpi-num">${totalActivePorts}</div>
          <div class="ap-kpi-sub">Avg Latency: <strong class="mono">${avgPing} ms</strong> &bull; ${autoRebootCnt} Auto-Reboot</div>
        </div>
        <div class="kpi-icon-box primary"><i data-feather="activity"></i></div>
      </div>
    </div>

    <div class="card">
      <div class="card-body">
        <!-- Quick Filter Pills & View Switcher -->
        <div class="ap-toolbar-top">
          <div class="ap-quick-pills">
            <button type="button" class="ap-pill-btn ${state.swQuickFilter === 'all' ? 'active' : ''}" onclick="state.swQuickFilter='all'; state.filterOnline='all'; state.filterInfraType='all'; renderCurrentView();">
              Semua <span class="ap-pill-count">${totalNet}</span>
            </button>
            <button type="button" class="ap-pill-btn pill-up ${state.swQuickFilter === 'up' ? 'active' : ''}" onclick="state.swQuickFilter='up'; state.filterOnline='all'; renderCurrentView();">
              UP <span class="ap-pill-count">${upNet}</span>
            </button>
            <button type="button" class="ap-pill-btn pill-down ${state.swQuickFilter === 'down' ? 'active' : ''}" onclick="state.swQuickFilter='down'; state.filterOnline='all'; renderCurrentView();">
              DOWN <span class="ap-pill-count">${downNet}</span>
            </button>
            <button type="button" class="ap-pill-btn ${state.swQuickFilter === 'switch_manage' ? 'active' : ''}" onclick="state.swQuickFilter='switch_manage'; state.filterInfraType='all'; renderCurrentView();">
              Switch <span class="ap-pill-count">${swCnt}</span>
            </button>
            <button type="button" class="ap-pill-btn ${state.swQuickFilter === 'router' ? 'active' : ''}" onclick="state.swQuickFilter='router'; state.filterInfraType='all'; renderCurrentView();">
              Router <span class="ap-pill-count">${rtCnt}</span>
            </button>
            <button type="button" class="ap-pill-btn ${state.swQuickFilter === 'ssh' ? 'active' : ''}" onclick="state.swQuickFilter='ssh'; renderCurrentView();">
              SSH Ready <span class="ap-pill-count">${sshReadyCnt}</span>
            </button>
            <button type="button" class="ap-pill-btn ${state.swQuickFilter === 'sched' ? 'active' : ''}" onclick="state.swQuickFilter='sched'; renderCurrentView();">
              Auto-Reboot <span class="ap-pill-count">${autoRebootCnt}</span>
            </button>
          </div>

          <div class="ap-view-toggle">
            <button type="button" class="ap-view-btn ${state.swViewMode !== 'grid' ? 'active' : ''}" onclick="state.swViewMode='table'; renderCurrentView();">
              <i data-feather="list" style="width:14px;height:14px;"></i> Tabel
            </button>
            <button type="button" class="ap-view-btn ${state.swViewMode === 'grid' ? 'active' : ''}" onclick="state.swViewMode='grid'; renderCurrentView();">
              <i data-feather="grid" style="width:14px;height:14px;"></i> Kartu
            </button>
          </div>
        </div>

        <!-- Detailed Filters -->
        <div class="filter-bar">
          <select class="form-control" style="max-width:210px;" onchange="state.filterCategory=this.value; renderCurrentView();">
            <option value="all" ${state.filterCategory === 'all' ? 'selected' : ''}>Semua Kategori Performa</option>
            <option value="high_performance" ${state.filterCategory === 'high_performance' ? 'selected' : ''}>High Performance (80–100%)</option>
            <option value="medium_performance" ${state.filterCategory === 'medium_performance' ? 'selected' : ''}>Medium Performance (50–79%)</option>
            <option value="low_performance" ${state.filterCategory === 'low_performance' ? 'selected' : ''}>Low Performance (30–49%)</option>
            <option value="emergency" ${state.filterCategory === 'emergency' ? 'selected' : ''}>Darurat (&lt;30%)</option>
          </select>

          <select class="form-control" style="max-width:180px;" onchange="state.filterOnline=this.value; state.swQuickFilter='all'; renderCurrentView();">
            <option value="all" ${state.filterOnline === 'all' ? 'selected' : ''}>Semua Status Device</option>
            <option value="on" ${state.filterOnline === 'on' ? 'selected' : ''}>UP (Aktif / Online)</option>
            <option value="off" ${state.filterOnline === 'off' ? 'selected' : ''}>DOWN (Putus / Offline)</option>
          </select>

          <select class="form-control" style="max-width:165px;" onchange="state.filterInfraType=this.value; state.swQuickFilter='all'; renderCurrentView();">
            <option value="all" ${state.filterInfraType === 'all' ? 'selected' : ''}>Switch &amp; Router</option>
            <option value="switch_manage" ${state.filterInfraType === 'switch_manage' ? 'selected' : ''}>Switch Manage</option>
            <option value="router" ${state.filterInfraType === 'router' ? 'selected' : ''}>Router</option>
          </select>

          <select class="form-control" style="max-width:185px;" onchange="state.filterSiteCategory=this.value; state.filterDept='all'; renderCurrentView();">
            <option value="all" ${state.filterSiteCategory === 'all' ? 'selected' : ''}>Semua Kategori Site</option>
            ${siteCats.map((cat) => `<option value="${esc(cat)}" ${state.filterSiteCategory === cat ? 'selected' : ''}>${esc(cat)}</option>`).join('')}
          </select>

          <select class="form-control" style="max-width:225px;" onchange="state.filterDept=this.value; renderCurrentView();">
            <option value="all">Semua Site / Group</option>
            ${siteNames.map((dep) => `<option value="${esc(dep)}" ${state.filterDept === dep ? 'selected' : ''}>${esc(dep)}</option>`).join('')}
          </select>

          <button type="button" class="btn btn-light btn-sm" onclick="state.swQuickFilter='all'; resetDeviceFilters()">Reset</button>
          <span class="badge badge-neutral ms-auto">Menampilkan ${list.length} / ${totalNet} Unit</span>
        </div>

        ${
          list.length
            ? state.swViewMode === 'grid'
              ? `<div class="ap-cards-grid">${cardItems}</div>`
              : `<div class="table-responsive">
                   <table class="ap-table">
                     <thead>
                       <tr>
                         <th>Switch / Router &amp; Lokasi</th>
                         <th>Status &amp; Uptime</th>
                         <th>Tipe &amp; Fitur</th>
                         <th>IP &amp; MAC</th>
                         <th>Uplink &amp; Ping</th>
                         <th>Port, CPU &amp; Layanan</th>
                         <th>Performa</th>
                         <th>Aksi Cepat</th>
                       </tr>
                     </thead>
                     <tbody>${tableRows}</tbody>
                   </table>
                 </div>`
            : `<p class="text-muted" style="text-align:center;padding:34px 0;">
                 Tidak ada Switch Manage atau Router yang cocok dengan filter saat ini.
               </p>`
        }
      </div>
    </div>
  `;
}

async function triggerProbe(mac) {
  try {
    showToast('Menjalankan Probe (Ping & Port Check)...', 'info');
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}/probe`, { method: 'POST' });
    showToast('Cek kesehatan (Probe) berhasil diperbarui!', 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(`Probe gagal: ${err.message}`, 'error');
  }
}

// -------------------- View: Device Detail --------------------
async function renderDeviceDetail(root) {
  const d = state.devices.find((x) => x.mac_address === state.selectedMac);
  if (!d) {
    root.innerHTML = `<div class="card"><div class="card-body">Perangkat tidak ditemukan. <button class="btn btn-light btn-sm" onclick="navigate('devices')">Kembali</button></div></div>`;
    return;
  }

  const t = d.latest_telemetry;
  const h = d.overall_health;
  const catClass =
    h?.category === 'high_performance'
      ? 'high'
      : h?.category === 'medium_performance'
      ? 'medium'
      : h?.category === 'low_performance'
      ? 'low'
      : 'emergency';

  root.innerHTML = `
    <div class="page-header">
      <div>
        <button class="btn btn-light btn-sm" style="margin-bottom:8px;" onclick="navigate('devices')">
          <i data-feather="arrow-left"></i> Kembali ke Daftar
        </button>
        <div style="display:flex;align-items:center;gap:12px;flex-wrap:wrap;">
          <h3 class="page-title">${esc(d.operator_name)} — ${esc(t?.specs?.hostname || d.mac_address)}</h3>
          ${powerStatusBadge(d.online, true)}
        </div>
        <p class="page-subtitle">${esc(d.department)} &bull; ${esc(d.location)} &bull; Terakhir aktif: ${formatTimeAgo(d.last_seen)}</p>
      </div>
      <div class="header-actions">
        <button class="btn btn-light" onclick="openEditModal('${esc(d.mac_address)}')">
          <i data-feather="edit-2"></i> Edit Data / IP
        </button>
        ${
          isNetworkInfraType(d.device_type)
            ? `<button class="btn btn-primary" onclick="triggerProbe('${esc(d.mac_address)}')">
                 <i data-feather="radio"></i> Cek Kesehatan (Probe)
               </button>`
            : `<button class="btn btn-outline-primary" onclick="triggerSimulate('${esc(d.mac_address)}')">
                 <i data-feather="zap"></i> Simulasi Diagnostik
               </button>`
        }
        ${
          isNetworkInfraType(d.device_type)
            ? `<button class="btn btn-outline-primary" onclick="openRebootApModal('${esc(d.mac_address)}')">
                 <i data-feather="rotate-cw"></i> Reboot / Jadwal (SSH)
               </button>`
            : ''
        }
        <button class="btn btn-light" onclick="openLogModal('${esc(d.mac_address)}')">
          <i data-feather="terminal"></i> Log &amp; Ping
        </button>
        <button class="btn btn-danger-outline" onclick="forgetDevice('${esc(d.mac_address)}', '${esc(d.operator_name)}')">
          <i data-feather="x-circle"></i> Forget
        </button>
      </div>
    </div>

    <!-- Top Identity & Overall Health Review -->
    <div class="grid-12">
      <div class="card col-8">
        <div class="card-body">
          <div class="card-header-flex">
            <span class="card-title"><i data-feather="shield"></i> Ulasan Kesehatan Menyeluruh</span>
            ${healthBadge(h)}
          </div>
          ${
            h
              ? `
                <div class="review-box ${catClass}">
                  <div style="font-weight:500;margin-bottom:4px;">${esc(h.summary_review)}</div>
                  <ul class="rec-list">
                    ${h.recommendations.map((r) => `<li><span>&bull;</span><span>${esc(r)}</span></li>`).join('')}
                  </ul>
                </div>
              `
              : `<div class="review-box">Menunggu agent mengirim data telemetry pertama untuk MAC <strong>${esc(d.mac_address)}</strong>.</div>`
          }

          <div class="grid-2" style="margin-bottom:0;margin-top:14px;">
            <div class="spec-list">
              <div class="spec-row"><span class="spec-key">Operator / Pemakai</span><span class="spec-val">${esc(d.operator_name)}</span></div>
              <div class="spec-row"><span class="spec-key">MAC Address (Permanen)</span><span class="spec-val mono">${esc(d.mac_address)}</span></div>
              <div class="spec-row"><span class="spec-key">Static IP (MikroTik LAN)</span><span class="spec-val mono">${esc(d.static_ip)}</span></div>
              <div class="spec-row"><span class="spec-key">IP Terdeteksi Agent</span><span class="spec-val mono">${esc(d.last_reported_ip || '-')} ${d.ip_mismatch ? '<span class="badge badge-emergency">Mismatch</span>' : ''}</span></div>
            </div>
            <div class="spec-list">
              <div class="spec-row"><span class="spec-key">Blok Jaringan / Subnet</span><span class="spec-val mono">${esc(d.network_block)} ${d.in_allowed_subnet ? '<span class="badge badge-high">Valid</span>' : '<span class="badge badge-emergency">Di Luar Blok</span>'}</span></div>
              <div class="spec-row"><span class="spec-key">Tipe Perangkat</span><span class="spec-val">${deviceTypeBadge(d.device_type)}</span></div>
              <div class="spec-row"><span class="spec-key">Sistem Operasi</span><span class="spec-val">${esc(t ? `${t.specs.os_name} ${t.specs.os_version}` : '-')}</span></div>
              <div class="spec-row"><span class="spec-key">Uptime</span><span class="spec-val">${t ? formatUptime(t.specs.uptime_secs) : '-'}</span></div>
            </div>
          </div>
        </div>
      </div>

      <div class="card col-4">
        <div class="card-body" style="text-align:center;">
          <div class="card-title" style="justify-content:center;margin-bottom:8px;">Skor Kesehatan Total</div>
          <div id="overallGaugeChart" style="min-height:220px;"></div>
          <div class="text-muted" style="font-size:12px;">
            80–100% High &bull; 50–79% Medium &bull; 30–49% Low &bull; &lt;30% Darurat
          </div>
        </div>
      </div>
    </div>

    ${t ? (t.infra_diag ? renderInfraDiagnosticsCard(t, d.device_type) : renderHardwareDiagnosticsGrid(t, d.device_type)) : ''}

    <!-- History Chart -->
    <div class="card">
      <div class="card-body">
        <div class="card-header-flex">
          <span class="card-title"><i data-feather="trending-up"></i> Riwayat Skor Kesehatan &amp; Suhu CPU</span>
        </div>
        <div id="deviceHistoryChart" style="min-height:260px;"></div>
      </div>
    </div>
  `;

  if (window.feather) feather.replace();

  // Render radial gauge
  const gaugeEl = document.getElementById('overallGaugeChart');
  if (gaugeEl && window.ApexCharts) {
    const score = h ? h.score : 0;
    state.charts.gauge = new ApexCharts(gaugeEl, {
      chart: { type: 'radialBar', height: 230, fontFamily: 'Roboto, sans-serif' },
      series: [score],
      colors: [scoreHex(score)],
      plotOptions: {
        radialBar: {
          hollow: { size: '64%' },
          dataLabels: {
            name: { show: true, fontSize: '12px', color: '#7987a1' },
            value: { fontSize: '30px', fontWeight: 700, formatter: (v) => `${v}%` },
          },
        },
      },
      labels: [h ? h.category.replace('_', ' ').toUpperCase() : 'NO DATA'],
    });
    state.charts.gauge.render();
  }

  // Fetch and render history
  try {
    const history = await fetchJSON(`/api/devices/${encodeURIComponent(d.mac_address)}/history?limit=30`);
    const histEl = document.getElementById('deviceHistoryChart');
    if (histEl && window.ApexCharts && history.length) {
      state.charts.history = new ApexCharts(histEl, {
        chart: { type: 'area', height: 255, toolbar: { show: false }, fontFamily: 'Roboto, sans-serif' },
        series: [
          { name: 'Skor Kesehatan (%)', data: history.map((p) => p.overall_score) },
          { name: 'Suhu CPU (°C)', data: history.map((p) => Number(p.cpu_temp_c.toFixed(1))) },
          { name: 'Beban RAM (%)', data: history.map((p) => Number(p.memory_usage_pct.toFixed(1))) },
        ],
        colors: ['#6571ff', '#ff3366', '#05a34a'],
        stroke: { curve: 'smooth', width: 2 },
        fill: { type: 'gradient', gradient: { opacityFrom: 0.25, opacityTo: 0.02 } },
        xaxis: {
          categories: history.map((p) =>
            new Date(p.timestamp).toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit' })
          ),
        },
        yaxis: { min: 0, max: 100 },
        grid: { borderColor: '#f1f3f5' },
      });
      state.charts.history.render();
    } else if (histEl) {
      histEl.innerHTML = '<p class="text-muted" style="text-align:center;padding:30px;">Belum ada data histori.</p>';
    }
  } catch (_) {}
}

function renderHardwareDiagnosticsGrid(t, deviceType) {
  const gpusHtml = t.gpu_diags
    .map((g, idx) => {
      const spec = t.specs.gpus[idx];
      return `
        <div class="sub-card" style="padding:10px 12px;margin-bottom:10px;">
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:6px;">
            <div>
              <strong>${esc(g.name)}</strong>
              <span class="badge ${g.is_external ? 'badge-primary' : 'badge-neutral'}" style="margin-left:6px;">
                ${g.is_external ? 'VGA Eksternal / Dedicated' : 'VGA Onboard / Internal'}
              </span>
            </div>
            ${statusPill(g.vga_test_result)}
          </div>
          <div class="spec-row"><span class="spec-key">Suhu / Beban GPU</span><span class="spec-val">${g.temperature_c.toFixed(1)}°C &bull; ${g.usage_percent.toFixed(0)}%</span></div>
          <div class="spec-row"><span class="spec-key">VRAM Terpakai / Total</span><span class="spec-val">${g.vram_used_mb} MB / ${g.vram_total_mb} MB</span></div>
          <div class="spec-row"><span class="spec-key">Driver</span><span class="spec-val mono">${esc(spec?.driver_version || '-')}</span></div>
          <div class="spec-row"><span class="spec-key">Hasil VGA Test</span><span class="spec-val">${esc(g.vga_test_detail)} (Skor ${g.health_score}%)</span></div>
        </div>
      `;
    })
    .join('');

  const allParts = t.active_partitions || [];

  const renderPartitionCard = (p) => `
    <div class="partition-box">
      <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:4px;">
        <div>
          <strong class="mono" style="font-size:13.5px;">${esc(p.mount_point)}</strong>
          <span style="font-size:12.5px;margin-left:4px;">${esc(p.volume_label)}</span>
        </div>
        <span class="badge badge-neutral mono">${esc(p.file_system)}</span>
      </div>
      <div style="display:flex;justify-content:space-between;font-size:12px;margin-bottom:5px;">
        <span class="text-muted">${p.used_gb.toFixed(1)} GB / ${p.total_gb.toFixed(1)} GB (Sisa ${p.free_gb.toFixed(1)} GB)</span>
        <strong style="color:${p.used_percent >= 85 ? 'var(--danger)' : p.used_percent >= 70 ? 'var(--warning-dark)' : 'var(--success)'};">${p.used_percent.toFixed(1)}%</strong>
      </div>
      <div class="progress">
        <div class="progress-bar ${usageColorClass(p.used_percent)}" style="width:${Math.min(100, p.used_percent)}%"></div>
      </div>
    </div>
  `;

  const storagesHtml = t.storage_diags
    .map((s, idx) => {
      const spec = (t.specs.storages || [])[idx];
      const cap = s.capacity_gb || spec?.capacity_gb || 0;
      const iface = s.interface || spec?.interface || '-';
      const serial = s.serial_number || spec?.serial_number || '-';
      const diskParts = (s.partitions && s.partitions.length)
        ? s.partitions
        : allParts.filter((p) => p.disk_name && s.name.toLowerCase().includes(p.disk_name.toLowerCase()));

      return `
        <div class="sub-card" style="padding:14px 16px;margin-bottom:14px;">
          <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;margin-bottom:10px;">
            <div>
              <strong style="font-size:14.5px;">Storage #${idx + 1}: ${esc(s.name)} — ${esc(s.model)}</strong>
              <span class="badge badge-primary" style="margin-left:6px;">${esc(s.media_type)}</span>
              ${cap ? `<span class="badge badge-neutral" style="margin-left:4px;">${cap} GB</span>` : ''}
            </div>
            <div style="display:flex;align-items:center;gap:6px;">
              <span class="badge badge-neutral">${diskParts.length} Partisi Aktif</span>
              ${statusPill(s.smart_status)}
            </div>
          </div>

          <div class="grid-2" style="margin-bottom:8px;gap:12px;">
            <div class="spec-list">
              <div class="spec-row"><span class="spec-key">Kesehatan S.M.A.R.T.</span><span class="spec-val"><strong>${s.health_percent}%</strong> (Wear Level ${s.wear_level_pct}%)</span></div>
              <div class="spec-row"><span class="spec-key">Suhu Drive / Total Terpakai</span><span class="spec-val">${s.temperature_c.toFixed(1)}°C &bull; <strong>${s.used_percent.toFixed(1)}%</strong></span></div>
              <div class="spec-row"><span class="spec-key">Reallocated / Bad Sectors</span><span class="spec-val">${s.reallocated_sectors}</span></div>
            </div>
            <div class="spec-list">
              <div class="spec-row"><span class="spec-key">Interface / Kapasitas</span><span class="spec-val">${esc(iface)} &bull; ${cap ? `${cap} GB` : '-'}</span></div>
              <div class="spec-row"><span class="spec-key">Serial Number</span><span class="spec-val mono">${esc(serial)}</span></div>
              <div class="spec-row"><span class="spec-key">Catatan S.M.A.R.T.</span><span class="spec-val">${esc(s.detail)}</span></div>
            </div>
          </div>

          ${
            diskParts.length
              ? `
                <div style="margin-top:8px;padding-top:8px;border-top:1px dashed #dde2eb;">
                  <div style="font-size:12px;font-weight:600;color:var(--text-muted);text-transform:uppercase;">
                    Partisi Aktif pada ${esc(s.name)} (${diskParts.length} partisi):
                  </div>
                  <div class="partition-grid">
                    ${diskParts.map(renderPartitionCard).join('')}
                  </div>
                </div>
              `
              : ''
          }
        </div>
      `;
    })
    .join('');

  const allPartitionsSummaryHtml = allParts.length
    ? `
      <div style="margin-top:12px;padding-top:12px;border-top:1px solid var(--border-color);">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;">
          <strong style="font-size:13px;">Ringkasan Seluruh Partisi Aktif (${allParts.length} Partisi)</strong>
          <span class="text-muted" style="font-size:12px;">Hijau &lt;70% &bull; Kuning 70–84% &bull; Merah &ge;85%</span>
        </div>
        <div class="table-responsive">
          <table class="noble-table">
            <thead>
              <tr>
                <th>Partisi</th>
                <th>Label Volume</th>
                <th>Storage Induk</th>
                <th>Filesystem</th>
                <th>Terpakai / Total</th>
                <th>Sisa Kosong</th>
                <th style="min-width:150px;">Penggunaan (%)</th>
              </tr>
            </thead>
            <tbody>
              ${allParts
                .map(
                  (p) => `
                  <tr>
                    <td class="mono"><strong>${esc(p.mount_point)}</strong></td>
                    <td>${esc(p.volume_label)}</td>
                    <td class="mono text-muted">${esc(p.disk_name)}</td>
                    <td><span class="badge badge-neutral mono">${esc(p.file_system)}</span></td>
                    <td>${p.used_gb.toFixed(1)} GB / ${p.total_gb.toFixed(1)} GB</td>
                    <td>${p.free_gb.toFixed(1)} GB</td>
                    <td>
                      <div style="display:flex;align-items:center;gap:8px;">
                        <div class="progress" style="flex:1;">
                          <div class="progress-bar ${usageColorClass(p.used_percent)}" style="width:${Math.min(100, p.used_percent)}%"></div>
                        </div>
                        <strong style="min-width:44px;text-align:right;">${p.used_percent.toFixed(1)}%</strong>
                      </div>
                    </td>
                  </tr>
                `
                )
                .join('')}
            </tbody>
          </table>
        </div>
      </div>
    `
    : '';

  const ramModulesHtml = (t.specs.memory.modules || [])
    .map(
      (m) => `
        <div class="spec-row">
          <span class="spec-key">${esc(m.slot)} (${esc(m.manufacturer)})</span>
          <span class="spec-val mono">${m.capacity_gb} GB ${esc(m.memory_type)} @ ${m.speed_mhz} MHz</span>
        </div>
      `
    )
    .join('');

  const batteryHtml =
    t.battery_diag && t.battery_diag.present
      ? `
        <div class="spec-list">
          <div class="spec-row"><span class="spec-key">Status Baterai</span><span class="spec-val">${statusPill(t.battery_diag.status)}</span></div>
          <div class="spec-row"><span class="spec-key">Kesehatan Baterai / Wear Level</span><span class="spec-val"><strong>${t.battery_diag.health_percent}%</strong> (Aus ${t.battery_diag.wear_level_pct}%)</span></div>
          <div class="spec-row"><span class="spec-key">Cycle Count</span><span class="spec-val"><strong>${t.battery_diag.cycle_count} siklus</strong></span></div>
          <div class="spec-row"><span class="spec-key">Design Capacity (Bawaan Awal)</span><span class="spec-val"><strong>${(t.battery_diag.design_capacity_mwh / 1000).toFixed(2)} Wh</strong> (${t.battery_diag.design_capacity_kwh.toFixed(4)} kWh)</span></div>
          <div class="spec-row"><span class="spec-key">Full Charge Capacity (Saat Ini)</span><span class="spec-val"><strong>${(t.battery_diag.full_charge_capacity_mwh / 1000).toFixed(2)} Wh</strong> (${t.battery_diag.full_charge_capacity_kwh.toFixed(4)} kWh)</span></div>
          <div class="spec-row"><span class="spec-key">Sisa Daya Saat Ini</span><span class="spec-val">${t.battery_diag.charge_percent}%</span></div>
          <div class="spec-row"><span class="spec-key">Analisis</span><span class="spec-val">${esc(t.battery_diag.detail)}</span></div>
        </div>
      `
      : `<p class="text-muted">${deviceType === 'laptop' ? 'Sensor baterai tidak terdeteksi.' : 'Perangkat bertipe PC Desktop (menggunakan daya AC langsung melalui PSU, tidak memiliki baterai internal).'}</p>`;

  return `
    <div class="grid-2">
      <!-- CPU -->
      <div class="card">
        <div class="card-body">
          <div class="card-header-flex">
            <span class="card-title"><i data-feather="cpu"></i> Prosesor (CPU) &amp; Suhu</span>
            ${statusPill(t.cpu_diag.status)}
          </div>
          <div class="spec-list">
            <div class="spec-row"><span class="spec-key">Model Prosesor</span><span class="spec-val">${esc(t.specs.cpu.model)}</span></div>
            <div class="spec-row"><span class="spec-key">Core / Thread / Arsitektur</span><span class="spec-val">${t.specs.cpu.cores}C / ${t.specs.cpu.threads}T (${esc(t.specs.cpu.architecture)})</span></div>
            <div class="spec-row"><span class="spec-key">Clock (Base / Max / Real-time)</span><span class="spec-val">${t.specs.cpu.base_clock_mhz} / ${t.specs.cpu.max_clock_mhz} / <strong>${t.cpu_diag.clock_mhz} MHz</strong></span></div>
            <div class="spec-row"><span class="spec-key">Suhu CPU Real-time</span><span class="spec-val" style="font-size:16px;color:${t.cpu_diag.temperature_c >= 80 ? 'var(--danger)' : 'var(--success)'};"><strong>${t.cpu_diag.temperature_c.toFixed(1)} °C</strong></span></div>
            <div class="spec-row"><span class="spec-key">CPU Usage / Skor Kesehatan</span><span class="spec-val">${t.cpu_diag.usage_percent.toFixed(1)}% &bull; <strong>Skor ${t.cpu_diag.health_score}%</strong></span></div>
          </div>
        </div>
      </div>

      <!-- Power Supply / Kelistrikan -->
      <div class="card">
        <div class="card-body">
          <div class="card-header-flex">
            <span class="card-title"><i data-feather="zap"></i> Kelistrikan &amp; Power Supply (PSU)</span>
            ${statusPill(t.power_diag.psu_status)}
          </div>
          <div class="spec-list">
            <div class="spec-row"><span class="spec-key">Rail +12V (ATX ±5%: 11.4–12.6V)</span><span class="spec-val mono"><strong>${t.power_diag.voltage_12v.toFixed(2)} V</strong></span></div>
            <div class="spec-row"><span class="spec-key">Rail +5V (ATX ±5%: 4.75–5.25V)</span><span class="spec-val mono"><strong>${t.power_diag.voltage_5v.toFixed(2)} V</strong></span></div>
            <div class="spec-row"><span class="spec-key">Rail +3.3V / VCore</span><span class="spec-val mono">${t.power_diag.voltage_3v3.toFixed(2)} V &bull; VCore ${t.power_diag.vcore_v.toFixed(2)} V</span></div>
            <div class="spec-row"><span class="spec-key">Fluktuasi Tegangan</span><span class="spec-val">${t.power_diag.voltage_fluctuation_pct.toFixed(1)}% &bull; <strong>Skor ${t.power_diag.health_score}%</strong></span></div>
            <div class="spec-row"><span class="spec-key">Diagnosis Kelistrikan</span><span class="spec-val">${esc(t.power_diag.detail)}</span></div>
          </div>
        </div>
      </div>

      <!-- GPU / VGA Test -->
      <div class="card">
        <div class="card-body">
          <div class="card-header-flex">
            <span class="card-title"><i data-feather="tv"></i> GPU / VGA Test (Onboard &amp; Eksternal)</span>
            <span class="badge badge-primary">${t.gpu_diags.length} GPU Terdeteksi</span>
          </div>
          ${gpusHtml || '<p class="text-muted">Tidak ada data GPU.</p>'}
        </div>
      </div>

      <!-- Memory & MemTest -->
      <div class="card">
        <div class="card-body">
          <div class="card-header-flex">
            <span class="card-title"><i data-feather="layers"></i> RAM &amp; MemTest Real-time</span>
            ${statusPill(t.memory_diag.memtest_status)}
          </div>
          <div class="spec-list">
            <div class="spec-row"><span class="spec-key">Total RAM / Tipe / Speed</span><span class="spec-val">${t.specs.memory.total_gb} GB ${esc(t.specs.memory.memory_type)} (${t.specs.memory.speed_mhz} MHz)</span></div>
            <div class="spec-row"><span class="spec-key">Terpakai / Tersedia</span><span class="spec-val">${t.memory_diag.used_gb.toFixed(2)} GB / ${t.memory_diag.available_gb.toFixed(2)} GB (${t.memory_diag.usage_percent.toFixed(1)}%)</span></div>
            <div class="spec-row"><span class="spec-key">MemTest Errors / Bandwidth</span><span class="spec-val"><strong>${t.memory_diag.memtest_errors} error</strong> &bull; ${Math.round(t.memory_diag.memtest_bandwidth_mbps)} MB/s</span></div>
            <div class="spec-row"><span class="spec-key">Hasil MemTest</span><span class="spec-val">${esc(t.memory_diag.memtest_detail)} (Skor ${t.memory_diag.health_score}%)</span></div>
            ${ramModulesHtml}
          </div>
        </div>
      </div>

      <!-- Battery (Laptop) & Motherboard -->
      <div class="card">
        <div class="card-body">
          <div class="card-header-flex">
            <span class="card-title"><i data-feather="battery-charging"></i> Baterai Laptop (kWh &amp; Cycle Count)</span>
          </div>
          ${batteryHtml}
          <hr style="border:none;border-top:1px solid var(--border-color);margin:16px 0;" />
          <div class="card-header-flex" style="margin-bottom:10px;">
            <span class="card-title"><i data-feather="sliders"></i> Cek Otomatis Motherboard</span>
            ${statusPill(t.mobo_diag.auto_check_status)}
          </div>
          <div class="spec-list">
            <div class="spec-row"><span class="spec-key">Motherboard</span><span class="spec-val">${esc(t.specs.motherboard.manufacturer)} ${esc(t.specs.motherboard.model)}</span></div>
            <div class="spec-row"><span class="spec-key">BIOS / Tanggal</span><span class="spec-val mono">${esc(t.specs.motherboard.bios_version)} (${esc(t.specs.motherboard.bios_date)})</span></div>
            <div class="spec-row"><span class="spec-key">Suhu Chipset / Kipas</span><span class="spec-val">${t.mobo_diag.chipset_temp_c.toFixed(1)}°C &bull; ${t.mobo_diag.fan_rpm} RPM</span></div>
            <div class="spec-row"><span class="spec-key">PnP / Bus Error</span><span class="spec-val">${t.mobo_diag.pnp_error_count} error &bull; <strong>Skor ${t.mobo_diag.health_score}%</strong></span></div>
            <div class="spec-row"><span class="spec-key">Status Otomatis</span><span class="spec-val">${esc(t.mobo_diag.detail)}</span></div>
          </div>
        </div>
      </div>
    </div>

    <!-- Full-Width Network Adapter & Speed Diagnostics Card -->
    ${(() => {
      const n = t.network_diag;
      if (!n) {
        return `
          <div class="card">
            <div class="card-body">
              <div class="card-title"><i data-feather="wifi"></i> Detail Jaringan &amp; Adapter Aktif</div>
              <p class="text-muted" style="margin-top:8px;">Data detail adapter jaringan belum dikirim oleh agent.</p>
            </div>
          </div>
        `;
      }
      const isWifi = n.connection_type === 'WiFi';
      return `
        <div class="card">
          <div class="card-body">
            <div class="card-header-flex">
              <span class="card-title">
                <i data-feather="${isWifi ? 'wifi' : 'globe'}"></i>
                Detail Jaringan &amp; Adapter Aktif (${isWifi ? 'WiFi / Wireless' : 'LAN / Ethernet'})
              </span>
              <div style="display:flex;gap:6px;flex-wrap:wrap;">
                <span class="badge ${isWifi ? 'badge-primary' : 'badge-neutral'}">${esc(n.connection_type)}</span>
                <span class="badge ${n.is_gigabit_link ? 'badge-high' : 'badge-medium'}">${esc(n.speed_label)}</span>
              </div>
            </div>

            <div class="grid-2" style="margin-bottom:0;">
              <div class="spec-list">
                <div class="spec-row"><span class="spec-key">Nama Adapter / NIC Aktif</span><span class="spec-val"><strong>${esc(n.adapter_name)}</strong></span></div>
                <div class="spec-row"><span class="spec-key">Interface / Alias</span><span class="spec-val mono">${esc(n.interface_alias)}</span></div>
                <div class="spec-row"><span class="spec-key">Driver Versi &amp; Vendor</span><span class="spec-val mono">${esc(n.driver_version)} (${esc(n.driver_provider)})</span></div>
                <div class="spec-row"><span class="spec-key">Kecepatan Link Real-time</span><span class="spec-val"><strong>${esc(n.speed_label)}</strong> (${n.link_speed_mbps} Mbps)</span></div>
              </div>
              <div class="spec-list">
                ${
                  isWifi
                    ? `
                      <div class="spec-row"><span class="spec-key">Standar WiFi Aktif (Driver)</span><span class="spec-val"><span class="badge badge-primary">${esc(n.wifi_standard)}</span></span></div>
                      <div class="spec-row"><span class="spec-key">SSID Terhubung</span><span class="spec-val mono">${esc(n.wifi_ssid || '-')}</span></div>
                      <div class="spec-row"><span class="spec-key">Pita Frekuensi / Sinyal</span><span class="spec-val">${esc(n.wifi_band || '-')} &bull; <strong>${n.wifi_signal_pct}%</strong></span></div>
                    `
                    : `
                      <div class="spec-row"><span class="spec-key">Dukungan Gigabit Driver/NIC</span><span class="spec-val">${n.driver_supports_gigabit ? '<span class="badge badge-high">Support Gigabit (1 Gbps+)</span>' : '<span class="badge badge-medium">Hanya Fast Ethernet (100 Mbps)</span>'}</span></div>
                      <div class="spec-row"><span class="spec-key">Status Link LAN Saat Ini</span><span class="spec-val">${n.is_gigabit_link ? '<span class="badge badge-high">Aktif 1 Gbps / Gigabit</span>' : '<span class="badge badge-medium">Aktif 100 Mbps</span>'}</span></div>
                    `
                }
                <div class="spec-row"><span class="spec-key">Analisis Jaringan</span><span class="spec-val">${esc(n.detail)}</span></div>
              </div>
            </div>
          </div>
        </div>
      `;
    })()}

    <!-- Full-Width Security & DiagNode Shield Card -->
    ${(() => {
      const sec = t.security_diag;
      const dev = state.devices.find((x) => x.mac_address === t.mac_address);
      const adPolicy = Boolean(dev?.shield_adblock);
      const defPolicy = Boolean(dev?.shield_defender_guard);
      return `
        <div class="card">
          <div class="card-body">
            <div class="card-header-flex">
              <span class="card-title"><i data-feather="shield"></i> Keamanan &amp; DiagNode Shield (Anti-Iklan &amp; Anti-Virus)</span>
              <div style="display:flex;gap:6px;flex-wrap:wrap;">
                <button class="btn ${adPolicy ? 'btn-success' : 'btn-light'} btn-sm" onclick="toggleDeviceShield('${esc(t.mac_address)}', 'adblock', ${!adPolicy})">
                  ${adPolicy ? '&#10003; Ad-Blocker ON' : 'Ad-Blocker OFF'}
                </button>
                <button class="btn ${defPolicy ? 'btn-primary' : 'btn-light'} btn-sm" onclick="toggleDeviceShield('${esc(t.mac_address)}', 'defender', ${!defPolicy})">
                  ${defPolicy ? '&#10003; Defender Guard ON' : 'Defender Guard OFF'}
                </button>
                <button class="btn btn-outline-primary btn-sm" onclick="triggerDeviceScan('${esc(t.mac_address)}')">
                  Scan Virus Sekarang
                </button>
              </div>
            </div>
            ${
              sec
                ? `<div class="grid-2" style="margin-bottom:0;">
                     <div class="spec-list">
                       <div class="spec-row"><span class="spec-key">Ad &amp; Malware Blocker (Hosts)</span><span class="spec-val">${sec.adblock_active ? `<span class="badge badge-high">Aktif (${sec.adblock_rules_count} domain diblokir)</span>` : '<span class="badge badge-neutral">Nonaktif</span>'}</span></div>
                       <div class="spec-row"><span class="spec-key">Windows Defender Real-Time</span><span class="spec-val">${sec.realtime_protection ? '<span class="badge badge-high">Aktif (ON)</span>' : '<span class="badge badge-emergency">Mati / Tidak Terdeteksi</span>'}</span></div>
                       <div class="spec-row"><span class="spec-key">Firewall OS</span><span class="spec-val">${sec.firewall_enabled ? '<span class="badge badge-high">Aktif (ON)</span>' : '<span class="badge badge-emergency">Nonaktif</span>'}</span></div>
                     </div>
                     <div class="spec-list">
                       <div class="spec-row"><span class="spec-key">Versi Definisi Antivirus</span><span class="spec-val mono">${esc(sec.signature_version || '-')}</span></div>
                       <div class="spec-row"><span class="spec-key">Ancaman (14 Hari Terakhir)</span><span class="spec-val">${sec.threats_detected > 0 ? `<span class="badge badge-emergency">${sec.threats_detected} Ancaman</span>` : '<span class="badge badge-high">0 (Bersih)</span>'}</span></div>
                       <div class="spec-row"><span class="spec-key">Ringkasan</span><span class="spec-val">${esc(sec.detail)}</span></div>
                     </div>
                   </div>
                   ${
                     (sec.threat_logs || []).length
                       ? `<div style="margin-top:12px;padding-top:12px;border-top:1px solid var(--border-color);">
                            <div style="font-weight:600;font-size:13px;color:var(--danger);margin-bottom:8px;">&#9888; Log Deteksi Virus / Malware (${sec.threat_logs.length})</div>
                            <div class="table-responsive">
                              <table class="noble-table">
                                <thead>
                                  <tr>
                                    <th>Waktu Deteksi</th>
                                    <th>Nama Virus / Malware</th>
                                    <th>Tingkat</th>
                                    <th>Lokasi File Terinfeksi</th>
                                    <th>Status Penanganan</th>
                                  </tr>
                                </thead>
                                <tbody>
                                  ${sec.threat_logs
                                    .map(
                                      (tl) => `
                                      <tr>
                                        <td class="mono" style="white-space:nowrap;font-size:12px;">${esc(tl.detected_at)}</td>
                                        <td><strong style="color:var(--danger);">${esc(tl.threat_name)}</strong></td>
                                        <td><span class="badge ${tl.severity === 'Severe' || tl.severity === 'High' ? 'badge-emergency' : 'badge-medium'}">${esc(tl.severity)}</span></td>
                                        <td class="mono" style="font-size:11.5px;word-break:break-all;">${esc(tl.file_path)}</td>
                                        <td><span class="badge ${tl.action_status.includes('Dikarantina') ? 'badge-high' : 'badge-emergency'}">${esc(tl.action_status)}</span></td>
                                      </tr>
                                    `
                                    )
                                    .join('')}
                                </tbody>
                              </table>
                            </div>
                          </div>`
                       : ''
                   }`
                : `<p class="text-muted" style="margin-top:6px;">Belum ada laporan keamanan dari Agent. Pastikan PC Client menggunakan versi <code>diagnode-agent</code> terbaru.</p>`
            }
          </div>
        </div>
      `;
    })()}

    <!-- Full-Width Multi-Storage & Active Partitions Card -->
    <div class="card">
      <div class="card-body">
        <div class="card-header-flex">
          <span class="card-title"><i data-feather="hard-drive"></i> Detail Storage Aktif &amp; Partisi (${t.storage_diags.length} Storage Fisik &bull; ${allParts.length} Partisi Aktif)</span>
          <div style="display:flex;gap:6px;">
            <span class="badge badge-primary">${t.storage_diags.length} Storage Aktif</span>
            <span class="badge badge-high">${allParts.length} Partisi Aktif</span>
          </div>
        </div>
        ${storagesHtml || '<p class="text-muted">Tidak ada data storage.</p>'}
        ${allPartitionsSummaryHtml}
      </div>
    </div>
  `;
}

function renderInfraDiagnosticsCard(t, deviceType) {
  const inf = t.infra_diag;
  const titleMap = {
    access_point: 'Diagnostik Access Point (UniFi / Wireless AP)',
    switch_manage: 'Diagnostik Switch Manage',
    router: 'Diagnostik Router (MikroTik / Core Router)',
  };
  const portsHtml =
    inf.open_ports && inf.open_ports.length
      ? inf.open_ports
          .map((p) => {
            const label =
              p === 8291
                ? '8291 (WinBox)'
                : p === 22
                ? '22 (SSH)'
                : p === 443
                ? '443 (HTTPS)'
                : p === 80
                ? '80 (HTTP)'
                : p === 8443
                ? '8443 (UniFi)'
                : String(p);
            return `<span class="badge badge-primary mono" style="margin:2px;">${label}</span>`;
          })
          .join(' ')
      : '<span class="text-muted">Tidak ada port manajemen terbuka</span>';

  return `
    <div class="card">
      <div class="card-body">
        <div class="card-header-flex">
          <span class="card-title"><i data-feather="${deviceType === 'access_point' ? 'wifi' : 'server'}"></i> ${titleMap[deviceType] || 'Diagnostik Perangkat Jaringan'}</span>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <span class="badge ${inf.reachable ? 'badge-high' : 'badge-emergency'}">${inf.reachable ? 'Reachable (UP)' : 'Unreachable (DOWN)'}</span>
            <span class="badge ${inf.uplink_speed_mbps >= 1000 ? 'badge-high' : 'badge-medium'}">${esc(inf.uplink_label)}</span>
          </div>
        </div>

        <div class="grid-2" style="margin-bottom:0;">
          <div class="spec-list">
            <div class="spec-row"><span class="spec-key">Vendor &amp; Model</span><span class="spec-val"><strong>${esc(inf.vendor)} ${esc(inf.model)}</strong></span></div>
            <div class="spec-row"><span class="spec-key">Firmware / OS</span><span class="spec-val mono">${esc(inf.firmware_version)}</span></div>
            <div class="spec-row"><span class="spec-key">ICMP Ping Latency</span><span class="spec-val mono"><strong>${inf.ping_latency_ms != null ? `${inf.ping_latency_ms.toFixed(1)} ms` : 'Timeout'}</strong></span></div>
            <div class="spec-row"><span class="spec-key">Uplink Speed</span><span class="spec-val"><strong>${esc(inf.uplink_label)}</strong></span></div>
            <div class="spec-row"><span class="spec-key">Port Layanan Terdeteksi</span><span class="spec-val">${portsHtml}</span></div>
          </div>
          <div class="spec-list">
            <div class="spec-row"><span class="spec-key">CPU / Memory Usage</span><span class="spec-val">${inf.cpu_usage_pct.toFixed(1)}% &bull; ${inf.memory_usage_pct.toFixed(1)}%</span></div>
            <div class="spec-row"><span class="spec-key">Suhu Board / Voltase</span><span class="spec-val">${inf.board_temp_c.toFixed(1)}°C &bull; ${inf.voltage_v.toFixed(1)} V</span></div>
            ${
              deviceType === 'access_point'
                ? `<div class="spec-row"><span class="spec-key">Client WiFi Aktif / PoE</span><span class="spec-val"><strong>${inf.active_clients} client</strong> &bull; ${inf.poe_watts > 0 ? `${inf.poe_watts.toFixed(1)} W PoE` : 'DC'}</span></div>
                   <div class="spec-row"><span class="spec-key">Channel WiFi</span><span class="spec-val mono">${esc(inf.wifi_channel || '-')}</span></div>`
                : `<div class="spec-row"><span class="spec-key">${deviceType === 'switch_manage' ? 'Port Aktif / Total Port' : 'Active Leases / Sessions'}</span><span class="spec-val"><strong>${deviceType === 'switch_manage' ? `${inf.active_clients} / ${inf.total_ports} Port` : `${inf.active_clients} aktif`}</strong></span></div>`
            }
            <div class="spec-row"><span class="spec-key">Analisis Probe</span><span class="spec-val">${esc(inf.detail)}</span></div>
          </div>
        </div>
      </div>
    </div>
  `;
}

// -------------------- View: Register Device (Separated by Category) --------------------
function renderRegister(root) {
  const defaultCidr = state.networks[0]?.cidr || '10.10.10.0/24';
  const tab = state.registerTab || 'pc_laptop';
  const isPc = tab === 'pc_laptop';
  const isAp = tab === 'access_point';
  const isNet = tab === 'switch_router';

  const typeSelectHtml = isPc
    ? `<select id="regType" class="form-control">
         <option value="pc">Komputer (PC Desktop)</option>
         <option value="laptop">Laptop / Notebook</option>
       </select>`
    : isAp
    ? `<select id="regType" class="form-control">
         <option value="access_point" selected>Access Point (UniFi / TP-Link / Ruijie / lainnya)</option>
       </select>`
    : `<select id="regType" class="form-control">
         <option value="switch_manage">Switch Manage (MikroTik / Linksys / Cisco / TP-Link)</option>
         <option value="router">Router (MikroTik / Cisco / lainnya)</option>
       </select>`;

  const namePlaceholder = isPc
    ? 'Contoh: Dr. Ahmad Fauzi'
    : isAp
    ? 'Contoh: UAP-AC-Pro Lt 1 Depan Kajur'
    : 'Contoh: Switch Linksys LGS310MPC / Router Core FT';

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Registrasi Perangkat Per Kategori</h3>
        <p class="page-subtitle">Pilih kategori perangkat yang ingin didaftarkan agar data tidak tercampur</p>
      </div>
    </div>

    <div class="tab-bar">
      <button type="button" class="tab-btn ${isPc ? 'active' : ''}" onclick="state.registerTab='pc_laptop'; renderCurrentView();">
        <i data-feather="monitor"></i> Registrasi PC &amp; Laptop
      </button>
      <button type="button" class="tab-btn ${isAp ? 'active' : ''}" onclick="state.registerTab='access_point'; renderCurrentView();">
        <i data-feather="wifi"></i> Registrasi Access Point
      </button>
      <button type="button" class="tab-btn ${isNet ? 'active' : ''}" onclick="state.registerTab='switch_router'; renderCurrentView();">
        <i data-feather="server"></i> Registrasi Switch Manage &amp; Router
      </button>
    </div>

    <div class="grid-12">
      <div class="card col-7">
        <div class="card-body">
          <div class="card-title" style="margin-bottom:16px;">
            <i data-feather="${isPc ? 'monitor' : isAp ? 'wifi' : 'server'}"></i>
            ${isPc ? 'Formulir Registrasi PC & Laptop' : isAp ? 'Formulir Registrasi Access Point (UniFi / lainnya)' : 'Formulir Registrasi Switch Manage & Router'}
          </div>
          <form onsubmit="submitRegisterDevice(event)">
            <div class="form-grid-2">
              <div class="form-group">
                <label>Tipe Perangkat *</label>
                ${typeSelectHtml}
              </div>
              <div class="form-group">
                <label>${isPc ? 'Nama Operator / Pemakai *' : 'Nama Perangkat *'}</label>
                <input type="text" id="regOperator" class="form-control" placeholder="${namePlaceholder}" required />
              </div>
            </div>

            ${
              !isPc
                ? `<div class="form-group">
                     <label>Model Perangkat (opsional — paksa/sesuaikan model)</label>
                     <input type="text" id="regModel" class="form-control" placeholder="${isAp ? 'Contoh: UAP-AC-Pro / UniFi U6-Pro / EAP650' : 'Contoh: Linksys LGS310MPC / MikroTik RB5009'}" />
                   </div>`
                : ''
            }

            <div class="form-grid-2">
              <div class="form-group">
                <label>MAC Address (Permanen) *</label>
                <input type="text" id="regMac" class="form-control mono" placeholder="AA:BB:CC:DD:EE:FF" required />
              </div>
              <div class="form-group">
                <label>Static IP LAN *</label>
                <input type="text" id="regIp" class="form-control mono" placeholder="10.10.10.50" required />
              </div>
            </div>

            <div class="form-grid-2">
              <div class="form-group">
                <label>Site / Group (Fakultas / Unit Kerja / Lembaga) *</label>
                <select id="regDept" class="form-control" required>
                  ${siteOptionsHtml()}
                </select>
              </div>
              <div class="form-group">
                <label>Lokasi / Ruangan *</label>
                <input type="text" id="regLoc" class="form-control" placeholder="Contoh: Gedung A — Lab 2" required />
              </div>
            </div>

            ${
              !isPc
                ? `<div class="form-grid-2">
                     <div class="form-group">
                       <label>Trigger Monitoring Real-time</label>
                       <select id="regProbeMode" class="form-control">
                         <option value="ping">ICMP Ping (Real-time tiap 15 dtk)</option>
                         <option value="snmp">SNMP v2c (UDP 161)</option>
                         <option value="ping_snmp">Ping + SNMP (Gabungan)</option>
                       </select>
                     </div>
                     <div class="form-group">
                       <label>SNMP Community</label>
                       <input type="text" id="regSnmpComm" class="form-control mono" value="public" placeholder="public" />
                     </div>
                   </div>`
                : ''
            }

            ${
              !isPc
                ? `<div class="form-grid-2">
                     <div class="form-group">
                       <label>Skema SSH Username (AP / Switch)</label>
                       <input type="text" id="regSshUser" class="form-control mono" placeholder="Contoh: ubnt / admin" autocomplete="off" />
                     </div>
                     <div class="form-group">
                       <label>Skema SSH Password</label>
                       <input type="password" id="regSshPass" class="form-control mono" placeholder="Password SSH untuk Reboot" autocomplete="new-password" />
                     </div>
                   </div>`
                : ''
            }

            <div class="form-group">
              <label>Catatan</label>
              <textarea id="regNotes" class="form-control" rows="2" placeholder="Opsional"></textarea>
            </div>

            <button type="submit" class="btn btn-primary">
              <i data-feather="save"></i> Daftarkan ke Server
            </button>
          </form>
        </div>
      </div>

      <div class="card col-5">
        <div class="card-body">
          <div class="card-title" style="margin-bottom:14px;"><i data-feather="info"></i> Panduan Kategori Ini</div>
          ${
            isPc
              ? `<ol style="padding-left:18px;display:flex;flex-direction:column;gap:10px;font-size:13.5px;">
                   <li><strong>PC &amp; Laptop</strong> dipantau melalui <code>diagnode-agent.exe</code> untuk membaca spesifikasi lengkap &amp; kesehatan hardware real-time.</li>
                   <li>Atau langsung jalankan installer 1-baris di menu <em>Panduan Agent</em> agar perangkat muncul otomatis untuk di-<strong>Adopt</strong>.</li>
                 </ol>`
              : `<ol style="padding-left:18px;display:flex;flex-direction:column;gap:10px;font-size:13.5px;">
                   <li><strong>Tanpa Install Agent:</strong> Server otomatis memantau <strong>UP / DOWN</strong> setiap <strong>15 detik</strong> menggunakan <strong>Ping</strong> atau <strong>SNMP v2c</strong>.</li>
                   <li>Jika ingin mendaftarkan banyak perangkat sekaligus dalam 1 blok IP (misal <code>10.10.10.1/24</code>), gunakan tombol <strong>Scan Blok IP &amp; Adopt Massal</strong> di atas!</li>
                   <li>Jika perangkat DOWN, notifikasi otomatis muncul dan hanya berhenti setelah Anda memberi catatan alasan.</li>
                 </ol>`
          }
        </div>
      </div>
    </div>
  `;
}

// -------------------- View: Network & MikroTik --------------------
async function renderNetwork(root) {
  let script = '# Memuat script MikroTik...';
  try {
    const res = await fetch('/api/mikrotik/leases', { headers: authHeaders() });
    if (res.ok) {
      script = await res.text();
      state.mikrotikScript = script;
    }
  } catch (_) {}

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Manajemen Blok IP &amp; Static Lease MikroTik</h3>
        <p class="page-subtitle">Atur subnet jaringan instansi dan ekspor konfigurasi Static IP LAN untuk MikroTik RouterOS</p>
      </div>
    </div>

    <div class="grid-12">
      <div class="card col-5">
        <div class="card-body">
          <div class="card-title" style="margin-bottom:14px;"><i data-feather="plus-square"></i> Tambah Blok IP / Subnet</div>
          <form onsubmit="submitAddNetwork(event)">
            <div class="form-group">
              <label>Subnet CIDR *</label>
              <input type="text" id="netCidr" class="form-control mono" placeholder="192.168.30.0/24" required />
            </div>
            <div class="form-group">
              <label>Deskripsi Unit / VLAN *</label>
              <input type="text" id="netDesc" class="form-control" placeholder="LAN Gedung Rektorat" required />
            </div>
            <div class="form-grid-2">
              <div class="form-group">
                <label>Nama DHCP Server MikroTik</label>
                <input type="text" id="netDhcp" class="form-control mono" value="dhcp1" />
              </div>
              <div class="form-group">
                <label>Gateway IP</label>
                <input type="text" id="netGw" class="form-control mono" placeholder="192.168.30.1" />
              </div>
            </div>
            <button type="submit" class="btn btn-primary btn-sm">Tambah Subnet</button>
          </form>

          <hr style="border:none;border-top:1px solid var(--border-color);margin:18px 0;" />
          <div class="card-title" style="margin-bottom:10px;">Blok IP Terdaftar</div>
          ${state.networks
            .map(
              (n) => `
              <div style="display:flex;justify-content:space-between;align-items:center;padding:8px 0;border-bottom:1px dashed #eef0f4;">
                <div>
                  <div class="mono" style="font-weight:600;">${esc(n.cidr)}</div>
                  <div class="text-muted" style="font-size:12px;">${esc(n.description)} (DHCP: ${esc(n.mikrotik_dhcp_server)})</div>
                </div>
                <button class="btn btn-danger-outline btn-sm" onclick="deleteNetwork(${n.id})">Hapus</button>
              </div>
            `
            )
            .join('')}
        </div>
      </div>

      <div class="card col-7">
        <div class="card-body">
          <div class="card-header-flex">
            <span class="card-title"><i data-feather="terminal"></i> Script MikroTik Static IP Lease (.rsc)</span>
            <div style="display:flex;gap:8px;">
              <button class="btn btn-light btn-sm" onclick="copyMikrotikScript()">Copy Script</button>
              <button class="btn btn-primary btn-sm" onclick="downloadMikrotikScript()">Download .rsc</button>
            </div>
          </div>
          <div class="code-block" id="mikrotikCode">${esc(script)}</div>
        </div>
      </div>
    </div>
  `;
  if (window.feather) feather.replace();
}

// -------------------- View: Global Log (All Categories + Filters) --------------------
async function renderLogs(root) {
  let logs = state.globalLogs || [];
  try {
    logs = await fetchJSON('/api/logs?limit=250');
    state.globalLogs = logs;
  } catch (_) {}

  const siteNames = [...new Set([...state.sites.map((s) => s.name), ...state.devices.map((d) => d.department)])].filter(Boolean).sort();

  const downInfra = state.devices.filter((d) => isNetworkInfraType(d.device_type) && !d.online);
  const lowPc = state.devices.filter(
    (d) =>
      (d.device_type === 'pc' || d.device_type === 'laptop') &&
      d.overall_health &&
      (d.overall_health.category === 'emergency' || d.overall_health.category === 'low_performance')
  );

  const filtered = logs.filter((l) => {
    if (state.logFilterCategory === 'access_point' && l.device_type !== 'access_point') return false;
    if (state.logFilterCategory === 'switch_router' && l.device_type !== 'switch_manage' && l.device_type !== 'router') return false;
    if (state.logFilterCategory === 'pc_laptop' && l.device_type !== 'pc' && l.device_type !== 'laptop') return false;
    if (state.logFilterCategory === 'transition' && l.category !== 'TRANSITION') return false;
    if (state.logFilterSite !== 'all' && l.department !== state.logFilterSite) return false;
    if (state.logFilterLevel !== 'all' && l.level !== state.logFilterLevel) return false;
    if (state.searchQuery) {
      const hay = `${l.device_name} ${l.device_ip} ${l.device_mac} ${l.department} ${l.message}`.toLowerCase();
      if (!hay.includes(state.searchQuery)) return false;
    }
    return true;
  });

  const rowsHtml = filtered
    .map((l) => {
      const lvlBadge =
        l.level === 'ERROR'
          ? '<span class="badge badge-emergency">ERROR</span>'
          : l.level === 'WARN'
          ? '<span class="badge badge-medium">WARN</span>'
          : '<span class="badge badge-high">INFO</span>';
      const tsStr = new Date(l.timestamp).toLocaleString('id-ID', {
        day: '2-digit',
        month: '2-digit',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
      });
      return `
        <tr>
          <td class="mono" style="white-space:nowrap;font-size:12px;">${tsStr}</td>
          <td>${lvlBadge}</td>
          <td>${deviceTypeBadge(l.device_type)}</td>
          <td>
            <div style="font-weight:500;">${esc(l.device_name)}</div>
            <div class="mono text-muted" style="font-size:11px;">${esc(l.device_ip)} &bull; ${esc(l.department)}</div>
          </td>
          <td><span class="badge badge-neutral mono">${esc(l.category)}</span></td>
          <td style="font-size:12.5px;">${esc(l.message)}</td>
          <td>
            <button class="btn btn-light btn-sm" onclick="openLogModal('${esc(l.device_mac)}')">Live</button>
          </td>
        </tr>
      `;
    })
    .join('');

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Pusat Log &amp; Peringatan Sistem</h3>
        <p class="page-subtitle">Log menyeluruh Access Point DOWN/UP, Switch &amp; Router DOWN/UP, serta kesehatan PC/Laptop yang menurun/darurat</p>
      </div>
      <button class="btn btn-light btn-sm" onclick="renderCurrentView()">
        <i data-feather="refresh-cw"></i> Refresh Log
      </button>
    </div>

    <div class="grid-2">
      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title"><i data-feather="wifi-off"></i> Access Point / Switch / Router Sedang DOWN (${downInfra.length})</span>
          </div>
          ${
            !downInfra.length
              ? '<span class="badge badge-high">Semua Access Point, Switch &amp; Router UP</span>'
              : downInfra
                  .map(
                    (d) => `
                    <div class="spec-row">
                      <span>${deviceTypeBadge(d.device_type)} <strong>${esc(d.operator_name)}</strong> <span class="mono text-muted">(${esc(d.static_ip)})</span></span>
                      <span>
                        ${d.down_mute_note ? `<span class="badge badge-neutral">&#128263; ${esc(d.down_mute_note)}</span>` : `<button class="btn btn-danger-outline btn-sm" onclick="openDownNoteModal('${esc(d.mac_address)}')">Beri Catatan</button>`}
                      </span>
                    </div>
                  `
                  )
                  .join('')
          }
        </div>
      </div>

      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title"><i data-feather="alert-triangle"></i> PC / Laptop Kesehatan Menurun &amp; Darurat (${lowPc.length})</span>
          </div>
          ${
            !lowPc.length
              ? '<span class="badge badge-high">Semua PC &amp; Laptop dalam kondisi aman</span>'
              : lowPc
                  .map(
                    (d) => `
                    <div class="spec-row">
                      <span><strong>${esc(d.operator_name)}</strong> <span class="text-muted">(${esc(d.department)})</span></span>
                      <span>${healthPercentBadge(d.overall_health)} <button class="btn btn-outline-primary btn-sm" style="margin-left:4px;" onclick="navigate('detail','${esc(d.mac_address)}')">Detail</button></span>
                    </div>
                  `
                  )
                  .join('')
          }
        </div>
      </div>
    </div>

    <div class="card">
      <div class="card-body">
        <div class="filter-bar">
          <select class="form-control" style="max-width:240px;" onchange="state.logFilterCategory=this.value; renderCurrentView();">
            <option value="all" ${state.logFilterCategory === 'all' ? 'selected' : ''}>Semua Kategori Perangkat</option>
            <option value="access_point" ${state.logFilterCategory === 'access_point' ? 'selected' : ''}>Access Point (UniFi / lainnya)</option>
            <option value="switch_router" ${state.logFilterCategory === 'switch_router' ? 'selected' : ''}>Switch Manage &amp; Router</option>
            <option value="pc_laptop" ${state.logFilterCategory === 'pc_laptop' ? 'selected' : ''}>PC &amp; Laptop</option>
            <option value="transition" ${state.logFilterCategory === 'transition' ? 'selected' : ''}>Hanya Event Putus / Kembali UP</option>
          </select>

          <select class="form-control" style="max-width:220px;" onchange="state.logFilterSite=this.value; renderCurrentView();">
            <option value="all">Semua Site / Group</option>
            ${siteNames.map((s) => `<option value="${esc(s)}" ${state.logFilterSite === s ? 'selected' : ''}>${esc(s)}</option>`).join('')}
          </select>

          <select class="form-control" style="max-width:150px;" onchange="state.logFilterLevel=this.value; renderCurrentView();">
            <option value="all" ${state.logFilterLevel === 'all' ? 'selected' : ''}>Semua Level</option>
            <option value="ERROR" ${state.logFilterLevel === 'ERROR' ? 'selected' : ''}>ERROR / DOWN</option>
            <option value="WARN" ${state.logFilterLevel === 'WARN' ? 'selected' : ''}>WARN</option>
            <option value="INFO" ${state.logFilterLevel === 'INFO' ? 'selected' : ''}>INFO</option>
          </select>
        </div>

        <div class="table-responsive">
          <table class="noble-table">
            <thead>
              <tr>
                <th>Waktu Live</th>
                <th>Level</th>
                <th>Tipe</th>
                <th>Perangkat / Site</th>
                <th>Kategori</th>
                <th>Detail Log</th>
                <th>Aksi</th>
              </tr>
            </thead>
            <tbody>${rowsHtml || '<tr><td colspan="7" class="text-muted" style="text-align:center;padding:24px;">Tidak ada log yang cocok dengan filter.</td></tr>'}</tbody>
          </table>
        </div>
      </div>
    </div>
  `;
  if (window.feather) feather.replace();
}

// -------------------- View: DiagNode Data Recovery (Pre-Recovery Scan + Safe Restore + Auto Virus Scan) --------------------
function formatBytesShort(bytes) {
  const b = Number(bytes || 0);
  if (b < 1024) return `${b} B`;
  if (b < 1024 * 1024) return `${(b / 1024).toFixed(1)} KB`;
  if (b < 1024 * 1024 * 1024) return `${(b / (1024 * 1024)).toFixed(2)} MB`;
  return `${(b / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function renderRecovery(root) {
  const pcs = state.devices.filter((d) => d.device_type === 'pc' || d.device_type === 'laptop');
  if (!state.recoveryMac || !pcs.find((p) => p.mac_address === state.recoveryMac)) {
    state.recoveryMac = pcs[0]?.mac_address || null;
  }
  const dev = pcs.find((p) => p.mac_address === state.recoveryMac) || null;
  const rec = dev?.latest_telemetry?.recovery_diag || null;
  const pendingAct = dev?.pending_recovery_action || '';

  const pcOpts = pcs
    .map(
      (p) =>
        `<option value="${esc(p.mac_address)}" ${p.mac_address === state.recoveryMac ? 'selected' : ''}>${esc(p.operator_name)} (${esc(p.static_ip)}) — ${p.online ? 'UP' : 'DOWN'}</option>`
    )
    .join('');

  const rbItems = rec?.recycle_bin_items || [];
  const vssItems = rec?.shadow_copies || [];
  const destDefault = rec?.recommended_dest || 'C:\\DiagNode_Recovery';

  const rbRows = rbItems
    .map(
      (it, idx) => `
      <tr>
        <td><input type="checkbox" class="rec-rb-chk" value="${esc(it.id)}" checked /></td>
        <td>
          <strong>${esc(it.file_name)}</strong>
          ${it.extension ? `<span class="badge badge-neutral mono" style="margin-left:4px;">.${esc(it.extension)}</span>` : ''}
        </td>
        <td class="mono text-muted" style="font-size:11.5px;word-break:break-all;">${esc(it.original_path)}</td>
        <td class="mono" style="white-space:nowrap;">${formatBytesShort(it.size_bytes)}</td>
        <td class="mono text-muted" style="font-size:11.5px;white-space:nowrap;">${esc(it.deleted_at || '-')}</td>
      </tr>
    `
    )
    .join('');

  const vssRows = vssItems
    .map(
      (v) => `
      <tr>
        <td class="mono" style="font-size:12px;">${esc(v.created_at)}</td>
        <td class="mono" style="font-size:11.5px;">${esc(v.device_object)}</td>
        <td>
          <button type="button" class="btn btn-outline-primary btn-sm" onclick="runRecoveryAction('restore_shadow', ['${esc(v.device_object)}'])" ${pendingAct ? 'disabled' : ''}>
            Pulihkan dari Snapshot Ini
          </button>
        </td>
      </tr>
    `
    )
    .join('');

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">DiagNode Data Recovery — Scan Sebelum Recovery</h3>
        <p class="page-subtitle">Pemindaian aman (Recycle Bin, Volume Shadow Copy &amp; S.M.A.R.T. Disk) + Pemulihan ke Folder Aman + Auto-Scan Virus Defender</p>
      </div>
    </div>

    <div class="card">
      <div class="card-body">
        <div class="grid-3" style="align-items:end;margin-bottom:0;">
          <div class="form-group" style="margin-bottom:0;">
            <label>Pilih PC / Laptop Target *</label>
            <select class="form-control" onchange="state.recoveryMac=this.value; renderCurrentView();">
              ${pcOpts || '<option value="">Belum ada PC/Laptop terdaftar</option>'}
            </select>
          </div>
          <div class="form-group" style="margin-bottom:0;">
            <label>Folder Tujuan Recovery Aman</label>
            <input type="text" id="recDestDir" class="form-control mono" value="${esc(destDefault)}" placeholder="D:\\DiagNode_Recovery" />
          </div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
            <button type="button" class="btn btn-primary" onclick="runRecoveryAction('scan')" ${!dev || pendingAct ? 'disabled' : ''}>
              <i data-feather="search"></i> ${pendingAct === 'scan' ? 'Sedang Scan (~15 dtk)...' : 'Scan Sebelum Recovery'}
            </button>
            <button type="button" class="btn btn-light" onclick="refreshAll(false, true)">
              <i data-feather="refresh-cw"></i> Refresh Hasil
            </button>
          </div>
        </div>
        <div style="margin-top:10px;display:flex;align-items:center;gap:14px;flex-wrap:wrap;">
          <label style="display:flex;align-items:center;gap:7px;margin:0;cursor:pointer;font-size:13px;">
            <input type="checkbox" id="recAutoVirusScan" checked style="width:16px;height:16px;" />
            Otomatis <strong>Scan Virus (Windows Defender)</strong> pada folder hasil recovery
          </label>
          ${pendingAct ? `<span class="badge badge-medium">Menunggu Agent menjalankan: ${esc(pendingAct)}...</span>` : ''}
        </div>
      </div>
    </div>

    ${
      dev
        ? `
          <!-- Pre-Recovery Safety Check & Status -->
          <div class="grid-4">
            <div class="card">
              <div class="card-body">
                <div class="card-title" style="margin-bottom:6px;">Kesehatan Disk (Safety)</div>
                <div style="font-size:18px;font-weight:700;color:${rec ? (rec.disk_health_ok ? 'var(--success)' : 'var(--danger)') : 'var(--text-muted)'};">
                  ${rec ? (rec.disk_health_ok ? 'AMAN (Healthy)' : 'WASPADA') : 'Belum Scan'}
                </div>
                <div class="text-muted" style="font-size:11.5px;margin-top:4px;">${esc(rec?.disk_safety_note || 'Klik "Scan Sebelum Recovery" untuk memeriksa disk & file terhapus.')}</div>
              </div>
            </div>

            <div class="card">
              <div class="card-body">
                <div class="card-title" style="margin-bottom:6px;">File di Recycle Bin</div>
                <div class="kpi-value">${rbItems.length}</div>
                <div class="kpi-meta">File siap dipulihkan cepat</div>
              </div>
            </div>

            <div class="card">
              <div class="card-body">
                <div class="card-title" style="margin-bottom:6px;">Shadow Copy (VSS)</div>
                <div class="kpi-value">${vssItems.length}</div>
                <div class="kpi-meta">Snapshot / Restore Point</div>
              </div>
            </div>

            <div class="card">
              <div class="card-body">
                <div class="card-title" style="margin-bottom:6px;">Scan Virus Recovery</div>
                <div style="font-size:16px;font-weight:700;color:${rec?.last_recovery_virus_clean === true ? 'var(--success)' : rec?.last_recovery_virus_clean === false ? 'var(--danger)' : 'var(--text-muted)'};">
                  ${rec?.last_recovery_virus_clean === true ? 'BERSIH (0 Virus)' : rec?.last_recovery_virus_clean === false ? 'ADA ANCAMAN!' : '-'}
                </div>
                <div class="text-muted" style="font-size:11.5px;margin-top:4px;">${esc(rec?.last_recovery_status || 'Belum ada riwayat recovery')}</div>
              </div>
            </div>
          </div>

          <!-- Recycle Bin Recovery Table -->
          <div class="card">
            <div class="card-body">
              <div class="card-header-flex">
                <span class="card-title"><i data-feather="trash-2"></i> Hasil Pre-Recovery Scan: File Terhapus di Recycle Bin (${rbItems.length})</span>
                ${
                  rbItems.length
                    ? `<div style="display:flex;gap:8px;flex-wrap:wrap;">
                         <button type="button" class="btn btn-success btn-sm" onclick="restoreSelectedRecycleItems()" ${pendingAct ? 'disabled' : ''}>
                           <i data-feather="rotate-ccw"></i> Pulihkan File Terpilih (+ Scan Virus)
                         </button>
                       </div>`
                    : ''
                }
              </div>
              <div class="table-responsive">
                <table class="noble-table">
                  <thead>
                    <tr>
                      <th><input type="checkbox" checked onchange="document.querySelectorAll('.rec-rb-chk').forEach(c => c.checked = this.checked)" /></th>
                      <th>Nama File</th>
                      <th>Lokasi Folder Asli</th>
                      <th>Ukuran</th>
                      <th>Waktu Dihapus</th>
                    </tr>
                  </thead>
                  <tbody>${rbRows || '<tr><td colspan="5" class="text-muted" style="text-align:center;padding:20px;">Belum ada hasil scan atau Recycle Bin kosong. Klik <strong>Scan Sebelum Recovery</strong> di atas.</td></tr>'}</tbody>
                </table>
              </div>
            </div>
          </div>

          <!-- Shadow Copy (VSS) & Deep Recovery (Shift+Delete) -->
          <div class="grid-2">
            <div class="card">
              <div class="card-body">
                <div class="card-header-flex">
                  <span class="card-title"><i data-feather="layers"></i> Volume Shadow Copy / Previous Versions (${vssItems.length})</span>
                </div>
                <div class="table-responsive">
                  <table class="noble-table">
                    <thead>
                      <tr>
                        <th>Tanggal Snapshot</th>
                        <th>Volume Snapshot</th>
                        <th>Aksi</th>
                      </tr>
                    </thead>
                    <tbody>${vssRows || '<tr><td colspan="3" class="text-muted" style="text-align:center;padding:18px;">Tidak ada Shadow Copy (VSS) terdeteksi pada PC ini.</td></tr>'}</tbody>
                  </table>
                </div>
              </div>
            </div>

            <div class="card">
              <div class="card-body">
                <div class="card-header-flex">
                  <span class="card-title"><i data-feather="hard-drive"></i> Deep Recovery (File Shift+Delete)</span>
                  <span class="badge ${rec?.deep_scan_available ? 'badge-high' : 'badge-neutral'}">${rec?.deep_scan_available ? 'winfr Siap' : 'Mode Standar'}</span>
                </div>
                <p class="text-muted" style="font-size:12.5px;margin-bottom:12px;">
                  Memindai file yang terhapus permanen (Shift+Delete) berdasarkan ekstensi ke folder aman tujuan, lalu otomatis di-scan Windows Defender.
                </p>
                <div class="form-grid-2">
                  <div class="form-group">
                    <label>Drive Sumber</label>
                    <select id="recSourceDrive" class="form-control mono">
                      <option value="C:">C:</option>
                      <option value="D:">D:</option>
                      <option value="E:">E:</option>
                    </select>
                  </div>
                  <div class="form-group">
                    <label>Filter Ekstensi (pisahkan koma)</label>
                    <input type="text" id="recExtensions" class="form-control mono" value="docx,xlsx,pdf,jpg,png,zip" />
                  </div>
                </div>
                <button type="button" class="btn btn-outline-primary btn-sm" onclick="runRecoveryAction('deep_recovery')" ${pendingAct ? 'disabled' : ''}>
                  <i data-feather="cpu"></i> Jalankan Deep Recovery (+ Auto Scan Virus)
                </button>
              </div>
            </div>
          </div>

          ${
            (rec?.last_recovery_files || []).length
              ? `<div class="card">
                   <div class="card-body">
                     <div class="card-title" style="margin-bottom:10px;"><i data-feather="check-circle"></i> File Berhasil Diselamatkan Terakhir (${rec.last_recovery_files.length})</div>
                     <div class="code-block" style="max-height:180px;overflow-y:auto;font-size:12px;">${esc(rec.last_recovery_files.join('\n'))}</div>
                   </div>
                 </div>`
              : ''
          }
        `
        : `<div class="card"><div class="card-body text-muted" style="text-align:center;padding:28px;">Belum ada PC atau Laptop yang terdaftar.</div></div>`
    }
  `;
  if (window.feather) feather.replace();
}

async function runRecoveryAction(action, targetItems = []) {
  if (!state.recoveryMac) return;
  const destination_dir = (document.getElementById('recDestDir')?.value || '').trim();
  const extensions = (document.getElementById('recExtensions')?.value || 'docx,xlsx,pdf,jpg,png,zip').trim();
  const source_drive = (document.getElementById('recSourceDrive')?.value || 'C:').trim();
  const auto_virus_scan = Boolean(document.getElementById('recAutoVirusScan')?.checked);
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(state.recoveryMac)}/recovery`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        action,
        target_items: targetItems,
        destination_dir,
        extensions,
        source_drive,
        auto_virus_scan,
      }),
    });
    const labelMap = {
      scan: 'Pre-Recovery Scan dijadwalkan ke Agent (~15 dtk). Klik Refresh Hasil sebentar lagi.',
      restore_recycle: 'Pemulihan file Recycle Bin (+ Auto Scan Virus) dikirim ke Agent!',
      restore_shadow: 'Pemulihan dari Shadow Copy (+ Auto Scan Virus) dikirim ke Agent!',
      deep_recovery: 'Deep Recovery Shift+Delete (+ Auto Scan Virus) dikirim ke Agent!',
    };
    showToast(labelMap[action] || 'Perintah Recovery dikirim ke Agent!', 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

function restoreSelectedRecycleItems() {
  const selected = [...document.querySelectorAll('.rec-rb-chk:checked')].map((el) => el.value);
  if (!selected.length) {
    showToast('Centang minimal 1 file yang ingin dipulihkan.', 'error');
    return;
  }
  runRecoveryAction('restore_recycle', selected);
}

// -------------------- View: DiagNode Shield (Anti-Iklan & Anti-Virus Guard) --------------------
async function renderShield(root) {
  try {
    state.shieldConfig = await fetchJSON('/api/shield/config');
  } catch (_) {}

  const cfg = state.shieldConfig || { custom_blacklist: [], custom_whitelist: [], builtin_count: 0 };
  const pcs = state.devices.filter((d) => d.device_type === 'pc' || d.device_type === 'laptop');
  const adActiveCnt = pcs.filter((d) => d.shield_adblock).length;
  const defActiveCnt = pcs.filter((d) => d.shield_defender_guard).length;
  const threatCnt = pcs.reduce((acc, d) => acc + (d.latest_telemetry?.security_diag?.threats_detected || 0), 0);
  const totalBlockedDomains = (cfg.builtin_count || 0) + (cfg.custom_blacklist?.length || 0);

  const allThreatLogs = [];
  for (const d of pcs) {
    const logs = d.latest_telemetry?.security_diag?.threat_logs || [];
    for (const tl of logs) {
      allThreatLogs.push({
        ...tl,
        operator_name: d.operator_name,
        department: d.department,
        ip: d.static_ip,
        mac: d.mac_address,
      });
    }
  }
  allThreatLogs.sort((a, b) => String(b.detected_at).localeCompare(String(a.detected_at)));

  const threatLogRows = allThreatLogs
    .map(
      (tl) => `
      <tr>
        <td class="mono" style="white-space:nowrap;font-size:12px;">${esc(tl.detected_at)}</td>
        <td>
          <div style="font-weight:500;">${esc(tl.operator_name)}</div>
          <div class="mono text-muted" style="font-size:11px;">${esc(tl.ip)} &bull; ${esc(tl.department)}</div>
        </td>
        <td><strong style="color:var(--danger);">${esc(tl.threat_name)}</strong></td>
        <td><span class="badge ${tl.severity === 'Severe' || tl.severity === 'High' ? 'badge-emergency' : 'badge-medium'}">${esc(tl.severity)}</span></td>
        <td class="mono" style="font-size:11.5px;word-break:break-all;">${esc(tl.file_path)}</td>
        <td><span class="badge ${tl.action_status.includes('Dikarantina') ? 'badge-high' : 'badge-emergency'}">${esc(tl.action_status)}</span></td>
      </tr>
    `
    )
    .join('');

  const rows = pcs
    .map((d) => {
      const sec = d.latest_telemetry?.security_diag;
      const adOn = Boolean(d.shield_adblock);
      const defOn = Boolean(d.shield_defender_guard);
      const rtpBadge = sec
        ? sec.realtime_protection
          ? '<span class="badge badge-high">Defender ON</span>'
          : '<span class="badge badge-emergency">Defender OFF</span>'
        : '<span class="badge badge-neutral">Menunggu Agent</span>';
      const fwBadge = sec
        ? sec.firewall_enabled
          ? '<span class="badge badge-high">FW ON</span>'
          : '<span class="badge badge-emergency">FW OFF</span>'
        : '';
      const threatsBadge = sec
        ? sec.threats_detected > 0
          ? `<span class="badge badge-emergency">${sec.threats_detected} Ancaman</span>`
          : '<span class="badge badge-high">0 (Bersih)</span>'
        : '-';
      const hostsStatus = sec?.adblock_active
        ? `<div class="text-muted" style="font-size:11px;margin-top:2px;">Terpasang: ${sec.adblock_rules_count} domain</div>`
        : '';

      return `
        <tr>
          <td>
            ${powerStatusBadge(d.online)}
            <div class="text-muted" style="font-size:11px;margin-top:3px;">${esc(d.static_ip)}</div>
          </td>
          <td>
            <div style="font-weight:500;">${esc(d.operator_name)}</div>
            <div class="text-muted" style="font-size:12px;">${esc(d.department)} &bull; ${esc(d.location)}</div>
          </td>
          <td>
            <button type="button" class="btn ${adOn ? 'btn-success' : 'btn-light'} btn-sm" onclick="toggleDeviceShield('${esc(d.mac_address)}', 'adblock', ${!adOn})">
              ${adOn ? '&#10003; Aktif' : 'Nonaktif'}
            </button>
            ${hostsStatus}
          </td>
          <td>
            <button type="button" class="btn ${defOn ? 'btn-primary' : 'btn-light'} btn-sm" onclick="toggleDeviceShield('${esc(d.mac_address)}', 'defender', ${!defOn})">
              ${defOn ? '&#10003; Guard ON' : 'Guard OFF'}
            </button>
          </td>
          <td>${rtpBadge} ${fwBadge}</td>
          <td>${threatsBadge}</td>
          <td>
            <button type="button" class="btn btn-outline-primary btn-sm" onclick="triggerDeviceScan('${esc(d.mac_address)}')" ${d.pending_scan ? 'disabled' : ''}>
              ${d.pending_scan ? 'Menunggu Agent...' : 'Scan Virus'}
            </button>
          </td>
        </tr>
      `;
    })
    .join('');

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">DiagNode Shield — Anti-Iklan &amp; Anti-Virus Guard</h3>
        <p class="page-subtitle">Bentengi seluruh PC &amp; Laptop dari iklan berbahaya, malware/phishing domain, serta kunci proteksi Windows Defender &amp; Firewall via Agent</p>
      </div>
      ${
        isAdmin()
          ? `<div class="header-actions">
               <button class="btn btn-success btn-sm" onclick="applyShieldAll(true, true)">
                 <i data-feather="shield"></i> Aktifkan Semua PC
               </button>
               <button class="btn btn-light btn-sm" onclick="applyShieldAll(false, false)">
                 Nonaktifkan Semua
               </button>
             </div>`
          : ''
      }
    </div>

    <div class="grid-4">
      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title">Ad-Blocker Aktif</span>
            <div class="kpi-icon-box success"><i data-feather="shield"></i></div>
          </div>
          <div class="kpi-value">${adActiveCnt} / ${pcs.length}</div>
          <div class="kpi-meta">PC/Laptop terproteksi blokir iklan</div>
        </div>
      </div>

      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title">Defender Guard Aktif</span>
            <div class="kpi-icon-box primary"><i data-feather="lock"></i></div>
          </div>
          <div class="kpi-value">${defActiveCnt} / ${pcs.length}</div>
          <div class="kpi-meta">Auto-enforce Defender &amp; Firewall</div>
        </div>
      </div>

      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title">Domain Diblokir</span>
            <div class="kpi-icon-box warning"><i data-feather="slash"></i></div>
          </div>
          <div class="kpi-value">${totalBlockedDomains}</div>
          <div class="kpi-meta">${cfg.builtin_count || 0} bawaan + ${cfg.custom_blacklist?.length || 0} custom</div>
        </div>
      </div>

      <div class="card">
        <div class="card-body">
          <div class="card-header-flex" style="margin-bottom:8px;">
            <span class="card-title">Ancaman Terdeteksi</span>
            <div class="kpi-icon-box danger"><i data-feather="alert-triangle"></i></div>
          </div>
          <div class="kpi-value" style="color:${threatCnt > 0 ? 'var(--danger)' : 'var(--success)'};">${threatCnt}</div>
          <div class="kpi-meta">Temuan Defender 7 hari terakhir</div>
        </div>
      </div>
    </div>

    <div class="card">
      <div class="card-body">
        <div class="card-header-flex">
          <span class="card-title"><i data-feather="monitor"></i> Kontrol Proteksi per PC &amp; Laptop (${pcs.length} Unit)</span>
          <span class="text-muted" style="font-size:12px;">Perubahan diterapkan otomatis oleh Agent dalam ~15 detik</span>
        </div>
        <div class="table-responsive">
          <table class="noble-table">
            <thead>
              <tr>
                <th>Status</th>
                <th>Operator / Site</th>
                <th>Ad &amp; Malware Blocker</th>
                <th>Defender Guard</th>
                <th>Status OS Security</th>
                <th>Ancaman</th>
                <th>Remote Scan</th>
              </tr>
            </thead>
            <tbody>${rows || '<tr><td colspan="7" class="text-muted" style="text-align:center;padding:24px;">Belum ada PC/Laptop terdaftar.</td></tr>'}</tbody>
          </table>
        </div>
      </div>
    </div>

    <div class="card">
      <div class="card-body">
        <div class="card-header-flex">
          <span class="card-title"><i data-feather="alert-octagon"></i> Riwayat Log Deteksi Virus &amp; Malware (${allThreatLogs.length})</span>
          <span class="badge ${allThreatLogs.length > 0 ? 'badge-emergency' : 'badge-high'}">${allThreatLogs.length > 0 ? `${allThreatLogs.length} Temuan (14 Hari Terakhir)` : 'Seluruh PC Bersih'}</span>
        </div>
        <div class="table-responsive">
          <table class="noble-table">
            <thead>
              <tr>
                <th>Waktu Deteksi</th>
                <th>PC / Operator</th>
                <th>Nama Virus / Malware</th>
                <th>Tingkat</th>
                <th>Lokasi File Terinfeksi</th>
                <th>Status Penanganan</th>
              </tr>
            </thead>
            <tbody>${threatLogRows || '<tr><td colspan="6" class="text-muted" style="text-align:center;padding:22px;">Tidak ada virus atau malware yang terdeteksi dalam 14 hari terakhir.</td></tr>'}</tbody>
          </table>
        </div>
      </div>
    </div>

    ${
      isAdmin()
        ? `<div class="card">
             <div class="card-body">
               <div class="card-title" style="margin-bottom:12px;"><i data-feather="list"></i> Daftar Domain Custom Blacklist &amp; Whitelist Global</div>
               <form onsubmit="submitShieldConfig(event)">
                 <div class="grid-2">
                   <div class="form-group">
                     <label>Custom Blacklist (1 domain per baris — blokir iklan/situs berbahaya tambahan)</label>
                     <textarea id="shieldBlacklistInput" class="form-control mono" rows="5" placeholder="contoh-iklan.com&#10;situs-judol.net">${esc((cfg.custom_blacklist || []).join('\n'))}</textarea>
                   </div>
                   <div class="form-group">
                     <label>Whitelist (1 domain per baris — dijamin tidak akan pernah diblokir)</label>
                     <textarea id="shieldWhitelistInput" class="form-control mono" rows="5" placeholder="kampus.ac.id&#10;siakad.instansi.go.id">${esc((cfg.custom_whitelist || []).join('\n'))}</textarea>
                   </div>
                 </div>
                 <button type="submit" class="btn btn-primary btn-sm">
                   <i data-feather="save"></i> Simpan Daftar Blacklist &amp; Whitelist
                 </button>
               </form>
             </div>
           </div>`
        : ''
    }
  `;
  if (window.feather) feather.replace();
}

async function toggleDeviceShield(mac, kind, newVal) {
  const payload =
    kind === 'adblock'
      ? { shield_adblock: newVal }
      : { shield_defender_guard: newVal };
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}/shield`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    showToast(
      `${kind === 'adblock' ? 'Ad-Blocker' : 'Defender Guard'} ${newVal ? 'diaktifkan' : 'dinonaktifkan'} (diterapkan Agent ~15 dtk).`,
      'success'
    );
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function applyShieldAll(adblock, defenderGuard) {
  if (
    !confirm(
      adblock
        ? 'Aktifkan Ad-Blocker & Defender Guard di SEMUA PC & Laptop?'
        : 'Nonaktifkan Ad-Blocker & Defender Guard di SEMUA PC & Laptop?'
    )
  ) {
    return;
  }
  try {
    const res = await fetchJSON('/api/shield/apply-all', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        shield_adblock: adblock,
        shield_defender_guard: defenderGuard,
      }),
    });
    showToast(`Kebijakan Shield diperbarui untuk ${res.updated} PC/Laptop!`, 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function triggerDeviceScan(mac) {
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}/scan`, { method: 'POST' });
    showToast('Perintah Remote Quick Scan (Windows Defender) dijadwalkan ke Agent!', 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function submitShieldConfig(e) {
  e.preventDefault();
  const bl = (document.getElementById('shieldBlacklistInput')?.value || '')
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean);
  const wl = (document.getElementById('shieldWhitelistInput')?.value || '')
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean);
  try {
    state.shieldConfig = await fetchJSON('/api/shield/config', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ custom_blacklist: bl, custom_whitelist: wl }),
    });
    showToast('Konfigurasi Blacklist & Whitelist DiagNode Shield tersimpan!', 'success');
    renderCurrentView();
  } catch (err) {
    showToast(err.message, 'error');
  }
}

// -------------------- View: Agent Guide (Windows, Linux & Docker) --------------------
function getAgentParams() {
  const serverUrl = (document.getElementById('agentServerUrl')?.value || window.location.origin).trim().replace(/\/+$/, '');
  const subnet = (document.getElementById('agentSubnetSelect')?.value || state.networks[0]?.cidr || '10.10.10.0/24').trim();
  const interval = parseInt(document.getElementById('agentIntervalInput')?.value || '15', 10) || 15;
  return { serverUrl, subnet, interval };
}

function getAgentInstallOneLiner(platform = state.agentPlatformTab || 'windows') {
  const { serverUrl, subnet, interval } = getAgentParams();
  if (platform === 'linux') {
    return `curl -fsSL "${serverUrl}/install.sh?subnet=${subnet}&interval=${interval}" | sudo bash`;
  }
  if (platform === 'docker') {
    return `docker run -d --name diagnode-agent --restart unless-stopped --network host debian:bookworm-slim bash -c 'apt-get update -qq && apt-get install -y -qq curl ca-certificates >/dev/null && curl -fsSL "${serverUrl}/download/diagnode-agent-linux" -o /usr/local/bin/diagnode-agent && chmod +x /usr/local/bin/diagnode-agent && exec /usr/local/bin/diagnode-agent --server "${serverUrl}" --subnet "${subnet}" --interval ${interval} --allow-any-subnet'`;
  }
  return `irm "${serverUrl}/install.ps1?subnet=${subnet}&interval=${interval}" | iex`;
}

function getAgentUninstallOneLiner(platform = state.agentPlatformTab || 'windows') {
  const { serverUrl } = getAgentParams();
  if (platform === 'linux') {
    return `curl -fsSL "${serverUrl}/install.sh" | sudo bash -s -- --uninstall`;
  }
  if (platform === 'docker') {
    return `docker rm -f diagnode-agent`;
  }
  return `irm "${serverUrl}/install.ps1" | iex  # lalu pilih menu [5] Uninstall Agent (Bersih Tak Tersisa)`;
}

function getDockerComposeSnippet() {
  const { serverUrl, subnet, interval } = getAgentParams();
  return `services:
  diagnode-agent:
    image: debian:bookworm-slim
    container_name: diagnode-agent
    restart: unless-stopped
    network_mode: host
    command: >
      bash -c 'apt-get update -qq && apt-get install -y -qq curl ca-certificates >/dev/null
      && curl -fsSL "${serverUrl}/download/diagnode-agent-linux" -o /usr/local/bin/diagnode-agent
      && chmod +x /usr/local/bin/diagnode-agent
      && exec /usr/local/bin/diagnode-agent --server "${serverUrl}" --subnet "${subnet}" --interval ${interval} --allow-any-subnet'`;
}

function updateAgentCommandPreview() {
  const platform = state.agentPlatformTab || 'windows';
  const el = document.getElementById('agentOneLinerCode');
  if (el) el.textContent = getAgentInstallOneLiner(platform);
  const unEl = document.getElementById('agentUninstallCode');
  if (unEl) unEl.textContent = getAgentUninstallOneLiner(platform);
  const dcEl = document.getElementById('agentDockerComposeCode');
  if (dcEl) dcEl.textContent = getDockerComposeSnippet();
  const dlScript = document.getElementById('btnDownloadInstallScript');
  if (dlScript) {
    const { serverUrl, subnet, interval } = getAgentParams();
    if (platform === 'linux') {
      dlScript.href = `${serverUrl}/install.sh?subnet=${encodeURIComponent(subnet)}&interval=${interval}`;
    } else {
      dlScript.href = `${serverUrl}/install.ps1?subnet=${encodeURIComponent(subnet)}&interval=${interval}`;
    }
  }
}

function copyTextToClipboard(text) {
  if (navigator.clipboard && window.isSecureContext) {
    return navigator.clipboard.writeText(text);
  }
  return new Promise((resolve, reject) => {
    try {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.focus();
      ta.select();
      document.execCommand('copy');
      ta.remove();
      resolve();
    } catch (e) {
      reject(e);
    }
  });
}

function copyAgentCode(text, btnEl, toastMsg = 'Perintah disalin ke clipboard!') {
  copyTextToClipboard(text)
    .then(() => {
      showToast(toastMsg, 'success');
      if (btnEl) {
        const orig = btnEl.innerHTML;
        btnEl.classList.add('copied');
        btnEl.innerHTML = '<i data-feather="check"></i> Copied';
        if (window.feather) feather.replace();
        setTimeout(() => {
          btnEl.classList.remove('copied');
          btnEl.innerHTML = orig;
          if (window.feather) feather.replace();
        }, 1800);
      }
    })
    .catch(() => showToast('Gagal menyalin otomatis, silakan blok & Ctrl+C manual.', 'error'));
}

function copyAgentOneLiner(btnEl) {
  const platform = state.agentPlatformTab || 'windows';
  const label = platform === 'linux' ? 'Linux' : platform === 'docker' ? 'Docker' : 'PowerShell';
  copyAgentCode(
    getAgentInstallOneLiner(platform),
    btnEl,
    `Perintah ${label} disalin! Tinggal paste di terminal target.`
  );
}

function renderAgentGuide(root) {
  const serverUrl = window.location.origin;
  const defaultCidr = state.networks[0]?.cidr || '10.10.10.0/24';
  const subnetOpts = state.networks.length
    ? state.networks.map((n) => `<option value="${esc(n.cidr)}">${esc(n.cidr)} — ${esc(n.description)}</option>`).join('')
    : `<option value="10.10.10.0/24">10.10.10.0/24</option>`;
  const tab = state.agentPlatformTab || 'windows';
  const isWin = tab === 'windows';
  const isLinux = tab === 'linux';
  const isDocker = tab === 'docker';

  const initialCmd = isWin
    ? `irm "${serverUrl}/install.ps1?subnet=${defaultCidr}&interval=15" | iex`
    : isLinux
    ? `curl -fsSL "${serverUrl}/install.sh?subnet=${defaultCidr}&interval=15" | sudo bash`
    : `docker run -d --name diagnode-agent --restart unless-stopped --network host debian:bookworm-slim bash -c 'apt-get update -qq && apt-get install -y -qq curl ca-certificates >/dev/null && curl -fsSL "${serverUrl}/download/diagnode-agent-linux" -o /usr/local/bin/diagnode-agent && chmod +x /usr/local/bin/diagnode-agent && exec /usr/local/bin/diagnode-agent --server "${serverUrl}" --subnet "${defaultCidr}" --interval 15 --allow-any-subnet'`;

  const uninstallCmd = isWin
    ? `irm "${serverUrl}/install.ps1" | iex  # lalu pilih menu [5] Uninstall Agent (Bersih Tak Tersisa)`
    : isLinux
    ? `curl -fsSL "${serverUrl}/install.sh" | sudo bash -s -- --uninstall`
    : `docker rm -f diagnode-agent`;

  const composeSnippet = `services:
  diagnode-agent:
    image: debian:bookworm-slim
    container_name: diagnode-agent
    restart: unless-stopped
    network_mode: host
    command: >
      bash -c 'apt-get update -qq && apt-get install -y -qq curl ca-certificates >/dev/null
      && curl -fsSL "${serverUrl}/download/diagnode-agent-linux" -o /usr/local/bin/diagnode-agent
      && chmod +x /usr/local/bin/diagnode-agent
      && exec /usr/local/bin/diagnode-agent --server "${serverUrl}" --subnet "${defaultCidr}" --interval 15 --allow-any-subnet'`;

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Panduan &amp; Installer Otomatis DiagNode Agent</h3>
        <p class="page-subtitle">Mendukung PC / Laptop <strong>Windows</strong>, <strong>Linux Server</strong> (systemd), dan <strong>Docker Server</strong> — cukup copy-paste 1 baris</p>
      </div>
    </div>

    <div class="tab-bar">
      <button type="button" class="tab-btn ${isWin ? 'active' : ''}" onclick="state.agentPlatformTab='windows'; renderCurrentView();">
        <i data-feather="monitor"></i> Windows (PowerShell)
      </button>
      <button type="button" class="tab-btn ${isLinux ? 'active' : ''}" onclick="state.agentPlatformTab='linux'; renderCurrentView();">
        <i data-feather="terminal"></i> Linux Server (Ubuntu / Debian / RHEL)
      </button>
      <button type="button" class="tab-btn ${isDocker ? 'active' : ''}" onclick="state.agentPlatformTab='docker'; renderCurrentView();">
        <i data-feather="box"></i> Docker Server / Container
      </button>
    </div>

    <div class="card">
      <div class="card-body">
        <div class="card-header-flex">
          <span class="card-title"><i data-feather="terminal"></i>
            ${isWin ? 'Installer 1-Baris PowerShell Windows (Auto-Download & Menu Interaktif)' : isLinux ? 'Installer 1-Baris Linux Server (Auto-Download & systemd Service)' : 'Deployment 1-Baris Docker Server (Host Hardware & Network Monitoring)'}
          </span>
          <button class="btn btn-primary btn-sm" onclick="copyAgentOneLiner()">
            <i data-feather="copy"></i> Copy Perintah Install
          </button>
        </div>

        <div class="grid-3" style="margin-bottom:14px;">
          <div class="form-group" style="margin-bottom:0;">
            <label>URL Server DiagNode (IP LAN Server)</label>
            <input type="text" id="agentServerUrl" class="form-control mono" value="${esc(serverUrl)}" oninput="updateAgentCommandPreview()" />
          </div>
          <div class="form-group" style="margin-bottom:0;">
            <label>Blok Subnet Jaringan Client / Server</label>
            <select id="agentSubnetSelect" class="form-control mono" onchange="updateAgentCommandPreview()">
              ${subnetOpts}
            </select>
          </div>
          <div class="form-group" style="margin-bottom:0;">
            <label>Interval Laporan (detik)</label>
            <input type="number" id="agentIntervalInput" class="form-control mono" value="15" min="5" max="3600" oninput="updateAgentCommandPreview()" />
          </div>
        </div>

        <p style="margin-bottom:8px;font-size:13px;color:var(--text-body);">
          ${
            isWin
              ? '<strong>Langkah di PC Client Windows:</strong> Buka <strong>Windows PowerShell (Run as Administrator)</strong>, lalu paste &amp; tekan Enter:'
              : isLinux
              ? '<strong>Langkah di Linux Server:</strong> Buka terminal SSH sebagai <code>root</code> / <code>sudo</code>, lalu paste &amp; tekan Enter:'
              : '<strong>Langkah di Docker Server / Portainer:</strong> Jalankan perintah <code>docker run</code> di bawah pada host Docker (menggunakan <code>--network host</code> agar IP/MAC host terbaca akurat):'
          }
        </p>
        <div class="code-box-wrap">
          <div class="code-block" id="agentOneLinerCode" style="font-size:13px;color:#7dd3fc;">${esc(initialCmd)}</div>
          <button type="button" class="code-copy-btn" onclick="copyAgentOneLiner(this)" title="Copy seluruh script">
            <i data-feather="copy"></i> Copy
          </button>
        </div>

        <div style="margin-top:14px;display:flex;gap:10px;flex-wrap:wrap;align-items:center;">
          ${
            isWin
              ? `<a href="/download/diagnode-agent.exe" class="btn btn-outline-primary btn-sm" download="diagnode-agent.exe">
                   <i data-feather="download"></i> Download diagnode-agent.exe (Windows)
                 </a>
                 <a href="/install.ps1?subnet=${encodeURIComponent(defaultCidr)}&interval=15" id="btnDownloadInstallScript" class="btn btn-light btn-sm" download="install-diagnode-agent.ps1">
                   <i data-feather="file-text"></i> Download Script install.ps1
                 </a>`
              : `<a href="/download/diagnode-agent-linux" class="btn btn-outline-primary btn-sm" download="diagnode-agent-linux">
                   <i data-feather="download"></i> Download diagnode-agent-linux (Binary ELF x86_64)
                 </a>
                 <a href="/install.sh?subnet=${encodeURIComponent(defaultCidr)}&interval=15" id="btnDownloadInstallScript" class="btn btn-light btn-sm" download="install-diagnode-agent.sh">
                   <i data-feather="file-text"></i> Download Script install.sh
                 </a>`
          }
        </div>
      </div>
    </div>

    ${
      isDocker
        ? `<div class="card">
             <div class="card-body">
               <div class="card-header-flex">
                 <span class="card-title"><i data-feather="layers"></i> Alternatif docker-compose.yml (Portainer Stack)</span>
                 <button class="btn btn-light btn-sm" onclick="copyAgentCode(getDockerComposeSnippet(), this, 'docker-compose.yml disalin!')">
                   <i data-feather="copy"></i> Copy YAML
                 </button>
               </div>
               <div class="code-block" id="agentDockerComposeCode" style="font-size:12.5px;">${esc(composeSnippet)}</div>
             </div>
           </div>`
        : ''
    }

    <div class="grid-2">
      <div class="card">
        <div class="card-body">
          <div class="card-title" style="margin-bottom:12px;"><i data-feather="list"></i> ${isWin ? 'Tampilan Menu Interaktif di Windows' : isLinux ? 'Menu Interaktif & Perintah Linux' : 'Manajemen Container Docker Agent'}</div>
          <div class="code-block" style="font-size:11.5px;line-height:1.45;">${
            isWin
              ? `+======================================================================+
|   ____  ___    _    ____ _   _  ___  ____  _____    ____ _     ___   |
|  |  _ \\|_ _|  / \\  / ___| \\ | |/ _ \\|  _ \\| ____|  / ___| |   |_ _|  |
|  | | | || |  / _ \\| |  _|  \\| | | | | | | |  _|   | |   | |    | |   |
|  | |_| || | / ___ \\ |_| | |\\  | |_| | |_| | |___  | |___| |___ | |   |
|  |____/|___/_/   \\_\\____|_| \\_|\\___/|____/|_____|  \\____|_____|___|  |
|                                                                      |
|  [SYS::AGENT_MANAGER v2.0]   //   Copyright (c) @rezkybangga         |
+======================================================================+
|  > [1] ./install --daemon     :: Install &amp; Jalankan Background       |
|  > [2] ./agent   --once       :: Tes Koneksi &amp; Kirim Telemetry       |
|  > [3] ./status  --inspect    :: Cek Status Task, PID &amp; Shield       |
|  > [4] ./service --restart    :: Restart Background Agent            |
|  > [5] ./service --stop       :: Hentikan Agent Sementara            |
|  > [6] ./purge   --clean-all  :: Uninstall Bersih Tak Tersisa        |
|  > [0] exit 0                 :: Keluar dari Console                 |
+----------------------------------------------------------------------+
|  Copyright (c) 2026 @rezkybangga — DiagNode Telemetry &amp; Shield       |
+======================================================================+
root@diagnode:~/agent$ pilih [1-6,0]:`
              : isLinux
              ? `+======================================================================+
|   ____  ___    _    ____ _   _  ___  ____  _____    ____ _     ___   |
|  |  _ \\|_ _|  / \\  / ___| \\ | |/ _ \\|  _ \\| ____|  / ___| |   |_ _|  |
|  | | | || |  / _ \\| |  _|  \\| | | | | | | |  _|   | |   | |    | |   |
|  | |_| || | / ___ \\ |_| | |\\  | |_| | |_| | |___  | |___| |___ | |   |
|  |____/|___/_/   \\_\\____|_| \\_|\\___/|____/|_____|  \\____|_____|___|  |
|                                                                      |
|  [SYS::AGENT_MANAGER v2.0]   //   Copyright (c) @rezkybangga         |
+======================================================================+
|  > [1] ./install --systemd    :: Install &amp; Jalankan Service Otomatis |
|  > [2] ./agent   --once       :: Tes Koneksi &amp; Kirim Telemetry       |
|  > [3] ./status  --inspect    :: Cek Status Service, PID &amp; Shield    |
|  > [4] ./service --restart    :: Restart Background Service          |
|  > [5] ./service --stop       :: Hentikan Service Sementara          |
|  > [6] ./purge   --clean-all  :: Uninstall Bersih Tak Tersisa        |
|  > [0] exit 0                 :: Keluar dari Console                 |
+----------------------------------------------------------------------+
|  (c) 2026 rezkybangga — DiagNode Telemetry &amp; Security Shield         |
+======================================================================+
root@diagnode:~/agent$ pilih [1-6,0] >`
              : `# Cek log real-time container agent
docker logs -f diagnode-agent

# Restart agent
docker restart diagnode-agent

# Uninstall bersih container agent
docker rm -f diagnode-agent`
          }</div>
        </div>
      </div>

      <div class="card">
        <div class="card-body">
          <div class="card-title" style="margin-bottom:12px;"><i data-feather="check-circle"></i> Alur Setelah Install Agent</div>
          <ol style="padding-left:18px;line-height:1.9;color:var(--text-body);font-size:13.5px;">
            <li>Jalankan perintah install sesuai OS/Server target (Windows, Linux, atau Docker).</li>
            <li>Dalam ~15 detik, perangkat otomatis muncul di menu <strong>PC &amp; Laptop</strong> dengan status <strong>UP</strong> dan <strong>Agent Ready</strong> (perangkat tanpa agent tidak akan muncul untuk di-Adopt).</li>
            <li>Klik <strong>Aksi &rarr; Adopt Perangkat</strong>, isi Nama Operator / Server &amp; pilih <strong>Site / Group</strong>, lalu simpan.</li>
            <li>Jika suatu saat ingin menghapus agent, jalankan menu/perintah <strong>Uninstall</strong> — seluruh task/service, proses aktif, binary, dan folder instalasi akan dibersihkan total tak tersisa.</li>
          </ol>
        </div>
      </div>
    </div>
  `;
}

// -------------------- Form & Action Handlers --------------------
async function submitRegisterDevice(e) {
  e.preventDefault();
  const payload = {
    operator_name: document.getElementById('regOperator').value,
    device_type: document.getElementById('regType').value,
    mac_address: document.getElementById('regMac').value,
    static_ip: document.getElementById('regIp').value,
    department: document.getElementById('regDept').value,
    location: document.getElementById('regLoc').value,
    network_block: document.getElementById('regSubnet')?.value || state.networks[0]?.cidr || '',
    notes: document.getElementById('regNotes').value,
    probe_mode: document.getElementById('regProbeMode')?.value || 'ping',
    snmp_community: document.getElementById('regSnmpComm')?.value || 'public',
    device_model: document.getElementById('regModel')?.value?.trim() || '',
    ssh_username: document.getElementById('regSshUser')?.value?.trim() || '',
    ssh_password: document.getElementById('regSshPass')?.value || '',
  };
  try {
    const dev = await fetchJSON('/api/devices', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    showToast(`Perangkat ${dev.mac_address} berhasil didaftarkan!`, 'success');
    if (isNetworkInfraType(dev.device_type)) {
      try {
        await fetchJSON(`/api/devices/${encodeURIComponent(dev.mac_address)}/probe`, { method: 'POST' });
      } catch (_) {}
    }
    state.defaultRegisterType = 'pc';
    await refreshAll(true, true);
    if (dev.device_type === 'access_point') navigate('access_points');
    else if (dev.device_type === 'switch_manage' || dev.device_type === 'router') navigate('network_devices');
    else navigate('detail', dev.mac_address);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

function openEditModal(mac) {
  const d = state.devices.find((x) => x.mac_address === mac);
  if (!d) return;
  document.getElementById('editMac').value = d.mac_address;
  document.getElementById('editOperator').value = d.operator_name;
  document.getElementById('editIp').value = d.static_ip;
  const deptSel = document.getElementById('editDept');
  deptSel.innerHTML = siteOptionsHtml(d.department);
  deptSel.value = d.department;
  document.getElementById('editLoc').value = d.location;
  document.getElementById('editType').value = d.device_type;
  document.getElementById('editSubnet').value = d.network_block;
  document.getElementById('editProbeMode').value = d.probe_mode || 'ping';
  document.getElementById('editSnmpComm').value = d.snmp_community || 'public';
  document.getElementById('editDeviceModel').value = d.device_model || '';
  document.getElementById('editSshUser').value = d.ssh_username || '';
  document.getElementById('editSshPass').value = d.ssh_password || '';
  const editAutoEn = document.getElementById('editAutoRebootEnabled');
  const editAutoDays = document.getElementById('editAutoRebootDays');
  const editAutoTime = document.getElementById('editAutoRebootTime');
  if (editAutoEn) editAutoEn.checked = Boolean(d.auto_reboot_enabled);
  if (editAutoDays) editAutoDays.value = d.auto_reboot_interval_days || 7;
  if (editAutoTime) editAutoTime.value = d.auto_reboot_time || '03:00';
  document.getElementById('editNotes').value = d.notes || '';
  document.getElementById('editModal').classList.remove('hidden');
}

// -------------------- Reboot Access Point via SSH & Auto-Restart Schedule --------------------
function toggleAutoRebootDaysInput() {
  const enabled = Boolean(document.getElementById('rebootAutoEnabled')?.checked);
  const daysEl = document.getElementById('rebootAutoDays');
  const timeEl = document.getElementById('rebootAutoTime');
  const badgeEl = document.getElementById('rebootSchedBadge');
  // Biarkan kolom hari & jam selalu bisa diedit kapan saja meski sudah disimpan permanen
  if (daysEl) daysEl.disabled = false;
  if (timeEl) timeEl.disabled = false;
  if (badgeEl) {
    badgeEl.className = enabled ? 'badge badge-high' : 'badge badge-neutral';
    badgeEl.textContent = enabled
      ? `Aktif (Tiap ${daysEl?.value || 7} hari @ ${timeEl?.value || '03:00'} WIB)`
      : 'Nonaktif';
  }
}

function openRebootApModal(mac) {
  const d = state.devices.find((x) => x.mac_address === mac);
  if (!d) return;
  document.getElementById('rebootApMac').value = d.mac_address;
  document.getElementById('rebootApTargetInfo').innerHTML =
    `Target AP: <strong>${esc(d.operator_name)}</strong> (<span class="mono">${esc(d.static_ip)}</span> &bull; ${esc(d.department)})`;
  document.getElementById('rebootSshUser').value = d.ssh_username || 'ubnt';
  document.getElementById('rebootSshPass').value = d.ssh_password || '';
  const enEl = document.getElementById('rebootAutoEnabled');
  const daysEl = document.getElementById('rebootAutoDays');
  const timeEl = document.getElementById('rebootAutoTime');
  const nextEl = document.getElementById('rebootNextInfo');
  if (enEl) enEl.checked = Boolean(d.auto_reboot_enabled);
  if (daysEl) {
    daysEl.value = d.auto_reboot_interval_days || 7;
    daysEl.oninput = toggleAutoRebootDaysInput;
  }
  if (timeEl) {
    timeEl.value = d.auto_reboot_time || '03:00';
    timeEl.oninput = toggleAutoRebootDaysInput;
  }
  toggleAutoRebootDaysInput();
  if (nextEl) {
    const tStr = d.auto_reboot_time || '03:00';
    if (d.auto_reboot_enabled) {
      nextEl.textContent = `Aktif — auto-restart setiap ${d.auto_reboot_interval_days || 7} hari sekali pada jam ${tStr} WIB.${d.last_auto_reboot_at ? ` Terakhir: ${new Date(d.last_auto_reboot_at).toLocaleString('id-ID')}` : ''}`;
    } else {
      nextEl.textContent = 'Aktifkan schedule, pilih interval hari & jam (WIB), lalu klik Simpan Permanen.';
    }
  }
  document.getElementById('rebootApModal').classList.remove('hidden');
  if (window.feather) feather.replace();
}

function closeRebootApModal() {
  document.getElementById('rebootApModal').classList.add('hidden');
}

async function saveRebootApPermanent() {
  const mac = document.getElementById('rebootApMac').value;
  const ssh_username = document.getElementById('rebootSshUser').value.trim();
  const ssh_password = document.getElementById('rebootSshPass').value;
  const auto_reboot_enabled = Boolean(document.getElementById('rebootAutoEnabled')?.checked);
  const auto_reboot_interval_days = Math.max(1, Math.min(365, parseInt(document.getElementById('rebootAutoDays')?.value || '7', 10) || 7));
  const auto_reboot_time = document.getElementById('rebootAutoTime')?.value || '03:00';

  if (!ssh_username || !ssh_password) {
    showToast('Username & Password SSH wajib diisi sebelum disimpan permanen.', 'error');
    return;
  }

  const btn = document.getElementById('btnSaveSshPermanent');
  if (btn) btn.disabled = true;
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        ssh_username,
        ssh_password,
        auto_reboot_enabled,
        auto_reboot_interval_days,
        auto_reboot_time,
      }),
    });
    showToast(
      auto_reboot_enabled
        ? `SSH & Auto-Restart tiap ${auto_reboot_interval_days} hari jam ${auto_reboot_time} WIB disimpan permanen!`
        : 'Username & Password SSH disimpan permanen!',
      'success'
    );
    await refreshAll(true, true);
    closeRebootApModal();
  } catch (err) {
    showToast(err.message, 'error');
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function submitRebootAp(e) {
  e.preventDefault();
  const mac = document.getElementById('rebootApMac').value;
  const ssh_username = document.getElementById('rebootSshUser').value.trim();
  const ssh_password = document.getElementById('rebootSshPass').value;
  const auto_reboot_enabled = Boolean(document.getElementById('rebootAutoEnabled')?.checked);
  const auto_reboot_interval_days = Math.max(1, Math.min(365, parseInt(document.getElementById('rebootAutoDays')?.value || '7', 10) || 7));
  const auto_reboot_time = document.getElementById('rebootAutoTime')?.value || '03:00';
  const btn = document.getElementById('btnConfirmRebootAp');
  btn.disabled = true;
  try {
    showToast('Mengirim perintah SSH reboot ke Access Point...', 'info');
    const res = await fetchJSON(`/api/devices/${encodeURIComponent(mac)}/reboot`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        ssh_username,
        ssh_password,
        save_credentials: true,
        auto_reboot_enabled,
        auto_reboot_interval_days,
        auto_reboot_time,
      }),
    });
    closeRebootApModal();
    showToast(res.message || 'Perintah reboot berhasil dikirim!', 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  } finally {
    btn.disabled = false;
  }
}

// -------------------- Adopt Device Flow --------------------
function openAdoptModal(mac) {
  const d = state.devices.find((x) => x.mac_address === mac);
  if (!d) return;
  document.getElementById('adoptMac').value = d.mac_address;
  document.getElementById('adoptHostname').value = d.latest_telemetry?.specs?.hostname || '-';
  document.getElementById('adoptOperator').value = d.operator_name.startsWith('Agent Baru') ? '' : d.operator_name;
  document.getElementById('adoptIp').value = d.last_reported_ip || d.static_ip;
  const deptSel = document.getElementById('adoptDept');
  deptSel.innerHTML = siteOptionsHtml('');
  document.getElementById('adoptLoc').value = d.location === '-' ? '' : d.location;
  document.getElementById('adoptType').value = d.device_type;
  document.getElementById('adoptSubnet').value = d.network_block || state.networks[0]?.cidr || '192.168.10.0/24';
  document.getElementById('adoptNotes').value = '';
  document.getElementById('adoptModal').classList.remove('hidden');
  if (window.feather) feather.replace();
}

function closeAdoptModal() {
  document.getElementById('adoptModal').classList.add('hidden');
}

// -------------------- Real-time Ping / SNMP Graph & Activity Log Modal --------------------
function renderOutageTimeline(serverLogs = []) {
  const el = document.getElementById('outageTimeline');
  if (!el) return;
  const serverTrans = serverLogs
    .filter((l) => l.category === 'TRANSITION')
    .slice(0, 12)
    .map((l) => {
      const ts = new Date(l.timestamp).toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit', second: '2-digit' });
      const isDown = l.level === 'ERROR' || l.message.includes('PUTUS');
      return `<div style="padding:5px 8px;border-left:3px solid ${isDown ? 'var(--danger)' : 'var(--success)'};margin-bottom:5px;border-radius:3px;background:${isDown ? 'rgba(255,51,102,0.1)' : 'rgba(5,163,74,0.1)'};">
        <span class="mono" style="font-weight:700;">${ts}</span> — ${esc(l.message)}
      </div>`;
    });

  const liveItems = state.liveOutageEvents.map(
    (ev) => `<div style="padding:5px 8px;border-left:3px solid ${ev.type === 'DOWN' ? 'var(--danger)' : 'var(--success)'};margin-bottom:5px;border-radius:3px;background:${ev.type === 'DOWN' ? 'rgba(255,51,102,0.12)' : 'rgba(5,163,74,0.12)'};">
      <span class="mono" style="font-weight:700;">${ev.time}</span> — <strong>${ev.type === 'DOWN' ? 'PUTUS (DOWN)' : 'KEMBALI UP'}</strong> ${esc(ev.detail)}
    </div>`
  );

  const combined = [...liveItems, ...serverTrans];
  el.innerHTML = combined.length
    ? combined.join('')
    : '<p class="text-muted" style="padding:10px 0;">Belum ada kejadian putus (DOWN) terdeteksi. Koneksi stabil.</p>';
}

function updateLivePingChart() {
  const el = document.getElementById('livePingChart');
  if (!el || !window.ApexCharts) return;
  const isDark = document.body.classList.contains('dark-theme');
  const pts = state.livePingPoints;

  if (!state.livePingChart) {
    state.livePingChart = new ApexCharts(el, {
      chart: {
        type: 'area',
        height: 170,
        animations: { enabled: true, dynamicAnimation: { speed: 350 } },
        toolbar: { show: false },
        background: 'transparent',
        fontFamily: 'Roboto, sans-serif',
      },
      theme: { mode: isDark ? 'dark' : 'light' },
      series: [{ name: 'Latency (ms)', data: pts.map((p) => p.y) }],
      xaxis: { categories: pts.map((p) => p.x), labels: { style: { fontSize: '10px' } } },
      yaxis: { min: 0, labels: { formatter: (v) => `${v} ms` } },
      colors: ['#6571ff'],
      stroke: { curve: 'smooth', width: 2 },
      fill: { type: 'gradient', gradient: { opacityFrom: 0.35, opacityTo: 0.04 } },
      markers: {
        size: 4,
        discrete: pts
          .map((p, idx) => (!p.ok ? { seriesIndex: 0, dataPointIndex: idx, fillColor: '#ff3366', strokeColor: '#ff3366', size: 6 } : null))
          .filter(Boolean),
      },
      grid: { borderColor: isDark ? '#172340' : '#edf0f5' },
    });
    state.livePingChart.render();
  } else {
    state.livePingChart.updateOptions({
      xaxis: { categories: pts.map((p) => p.x) },
      markers: {
        size: 4,
        discrete: pts
          .map((p, idx) => (!p.ok ? { seriesIndex: 0, dataPointIndex: idx, fillColor: '#ff3366', strokeColor: '#ff3366', size: 6 } : null))
          .filter(Boolean),
      },
    });
    state.livePingChart.updateSeries([{ name: 'Latency (ms)', data: pts.map((p) => p.y) }]);
  }
}

function openLogModal(mac) {
  const d = state.devices.find((x) => x.mac_address === mac);
  if (!d) return;
  state.logMac = mac;
  state.pingLines = [];
  state.livePingPoints = [];
  state.liveOutageEvents = [];
  state.lastLiveState = d.online;
  state.downStartedAt = d.online ? null : Date.now();
  if (state.livePingChart) {
    try { state.livePingChart.destroy(); } catch (_) {}
    state.livePingChart = null;
  }

  const targetIp = d.last_reported_ip || d.static_ip;
  const modeTxt = isNetworkInfraType(d.device_type)
    ? `Trigger: ${(d.probe_mode || 'ping').toUpperCase().replace('_', '+')}`
    : d.online && d.latest_telemetry
    ? 'Agent Ready (Aktif)'
    : 'Agent Offline';

  document.getElementById('logModalTitle').textContent = `Live Ping/SNMP Graphic & Log — ${d.operator_name}`;
  document.getElementById('logModalSubtitle').textContent =
    `MAC: ${d.mac_address} | IP: ${targetIp} | ${modeTxt}`;
  document.getElementById('pingConsole').textContent =
    `Siap memantau ${modeTxt} ke ${targetIp}. Klik "Cek Sekali" atau "Mulai Live Ping/SNMP (3 dtk)".`;
  document.getElementById('pingLiveStatus').innerHTML = '';
  document.getElementById('logModal').classList.remove('hidden');

  updateLivePingChart();
  loadDeviceLogs();
  if (state.logRefreshTimer) clearInterval(state.logRefreshTimer);
  state.logRefreshTimer = setInterval(() => {
    if (state.logMac) loadDeviceLogs();
  }, 5000);
  if (window.feather) feather.replace();
}

function closeLogModal() {
  if (state.autoPingTimer) {
    clearInterval(state.autoPingTimer);
    state.autoPingTimer = null;
  }
  if (state.logRefreshTimer) {
    clearInterval(state.logRefreshTimer);
    state.logRefreshTimer = null;
  }
  if (state.livePingChart) {
    try { state.livePingChart.destroy(); } catch (_) {}
    state.livePingChart = null;
  }
  state.logMac = null;
  const btn = document.getElementById('btnToggleAutoPing');
  if (btn) {
    btn.className = 'btn btn-primary btn-sm';
    btn.innerHTML = '<i data-feather="activity"></i> Mulai Live Ping/SNMP (3 dtk)';
  }
  document.getElementById('logModal').classList.add('hidden');
}

function toggleAutoPing() {
  const btn = document.getElementById('btnToggleAutoPing');
  if (state.autoPingTimer) {
    clearInterval(state.autoPingTimer);
    state.autoPingTimer = null;
    btn.className = 'btn btn-primary btn-sm';
    btn.innerHTML = '<i data-feather="activity"></i> Mulai Live Ping/SNMP (3 dtk)';
    if (window.feather) feather.replace();
    return;
  }
  btn.className = 'btn btn-danger-outline btn-sm';
  btn.innerHTML = '<i data-feather="square"></i> Stop Live Ping/SNMP';
  if (window.feather) feather.replace();
  runSinglePing();
  state.autoPingTimer = setInterval(runSinglePing, 3000);
}

async function runSinglePing() {
  if (!state.logMac) return;
  const d = state.devices.find((x) => x.mac_address === state.logMac);
  const isInfra = d && isNetworkInfraType(d.device_type);
  try {
    let reachable = false;
    let latency = null;
    let line = '';
    const now = new Date();
    const ts = now.toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit', second: '2-digit' });

    if (isInfra) {
      const updated = await fetchJSON(`/api/devices/${encodeURIComponent(state.logMac)}/probe`, { method: 'POST' });
      const inf = updated.latest_telemetry?.infra_diag;
      reachable = Boolean(inf?.reachable);
      latency = inf?.ping_latency_ms ?? null;
      const modeLbl = (updated.probe_mode || 'ping').toUpperCase().replace('_', '+');
      line = reachable
        ? `[${ts}] [UP]   [${modeLbl}] ${updated.static_ip} | latency=${latency != null ? latency.toFixed(1) + ' ms' : '<1 ms'} | ${inf?.detail || 'OK'}`
        : `[${ts}] [DOWN] [${modeLbl}] ${updated.static_ip} | PUTUS / Request Timed Out (${inf?.detail || 'Unreachable'})`;
    } else {
      const res = await fetchJSON(`/api/devices/${encodeURIComponent(state.logMac)}/ping`, { method: 'POST' });
      reachable = res.reachable;
      latency = res.latency_ms;
      line = reachable
        ? `[${ts}] [UP]   [PING] ${res.ip} | latency=${latency !== null ? latency.toFixed(1) + ' ms' : '<1 ms'} | TTL=${res.ttl ?? '-'}`
        : `[${ts}] [DOWN] [PING] ${res.ip} | PUTUS / Request Timed Out`;
    }

    // Track live outage transitions with exact clock time & duration
    if (state.lastLiveState === true && !reachable) {
      state.downStartedAt = Date.now();
      state.liveOutageEvents.unshift({ time: ts, type: 'DOWN', detail: '— Koneksi terputus (timeout).' });
    } else if (state.lastLiveState === false && reachable) {
      let durTxt = '';
      if (state.downStartedAt) {
        const sec = Math.max(1, Math.round((Date.now() - state.downStartedAt) / 1000));
        durTxt = sec >= 60 ? ` (durasi putus ${Math.floor(sec / 60)} mnt ${sec % 60} dtk)` : ` (durasi putus ${sec} dtk)`;
      }
      state.downStartedAt = null;
      state.liveOutageEvents.unshift({
        time: ts,
        type: 'UP',
        detail: `— Respon ${latency != null ? latency.toFixed(1) + ' ms' : '<1 ms'}${durTxt}`,
      });
    }
    state.lastLiveState = reachable;

    // Push point into Live Latency Chart
    state.livePingPoints.push({ x: ts, y: reachable ? Number((latency ?? 1).toFixed(1)) : 0, ok: reachable });
    if (state.livePingPoints.length > 24) state.livePingPoints.shift();
    updateLivePingChart();

    state.pingLines.unshift(line);
    if (state.pingLines.length > 40) state.pingLines.pop();
    document.getElementById('pingConsole').textContent = state.pingLines.join('\n');
    document.getElementById('pingLiveStatus').innerHTML = reachable
      ? `<span class="badge badge-high">UP (${latency != null ? latency.toFixed(1) + ' ms' : '<1 ms'})</span>`
      : `<span class="badge badge-emergency">PUTUS / DOWN</span>`;
    loadDeviceLogs();
  } catch (err) {
    showToast(`Gagal cek live: ${err.message}`, 'error');
  }
}

async function loadDeviceLogs() {
  if (!state.logMac) return;
  try {
    const logs = await fetchJSON(`/api/devices/${encodeURIComponent(state.logMac)}/logs?limit=60`);
    renderOutageTimeline(logs);
    const el = document.getElementById('agentLogConsole');
    if (!logs.length) {
      el.textContent = 'Belum ada catatan aktivitas untuk perangkat ini.';
      return;
    }
    el.textContent = logs
      .map((l) => {
        const ts = new Date(l.timestamp).toLocaleTimeString('id-ID', { hour: '2-digit', minute: '2-digit', second: '2-digit' });
        return `[${ts}] [${l.level.padEnd(5, ' ')}] [${l.category.padEnd(10, ' ')}] ${l.message}`;
      })
      .join('\n');
  } catch (_) {}
}

// -------------------- Scan Blok IP & Bulk Adopt (AP / Switch / Router) --------------------
function openScanModal(defaultType = 'access_point') {
  state.scannedHosts = [];
  document.getElementById('scanDeviceType').value = defaultType;
  const siteSel = document.getElementById('scanSiteSelect');
  siteSel.innerHTML = siteOptionsHtml(state.sites[0]?.name || '');
  document.getElementById('scanCidr').value = state.networks[0]?.cidr || '10.10.10.1/24';
  document.getElementById('scanForceModel').value = '';
  if (document.getElementById('scanSshUser')) document.getElementById('scanSshUser').value = '';
  if (document.getElementById('scanSshPass')) document.getElementById('scanSshPass').value = '';
  document.getElementById('scanStatusText').textContent = '';
  document.getElementById('btnBulkAdopt').classList.add('hidden');
  document.getElementById('scanResultsContainer').innerHTML =
    '<p class="text-muted" style="text-align:center;padding:24px;">Masukkan blok IP (misal <code>10.10.10.1/24</code>), pilih Site/Group &amp; Trigger Ping/SNMP, lalu klik <strong>Scan Blok IP Sekarang</strong>.</p>';
  document.getElementById('scanModal').classList.remove('hidden');
  if (window.feather) feather.replace();
}

function closeScanModal() {
  document.getElementById('scanModal').classList.add('hidden');
}

async function runNetworkScan() {
  const cidr = document.getElementById('scanCidr').value.trim();
  const probeMode = document.getElementById('scanProbeMode').value;
  const snmpComm = document.getElementById('scanSnmpComm').value.trim() || 'public';
  const btn = document.getElementById('btnStartScan');
  const statusEl = document.getElementById('scanStatusText');
  if (!cidr) return;

  btn.disabled = true;
  statusEl.textContent = `Memindai blok ${cidr} (Ping + Port + SNMP + ARP)... tunggu ~5 detik...`;
  document.getElementById('scanResultsContainer').innerHTML =
    '<p class="text-muted" style="text-align:center;padding:28px;">Sedang memindai seluruh host aktif pada blok IP...</p>';

  try {
    const res = await fetchJSON('/api/network/scan', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ cidr, probe_mode: probeMode, snmp_community: snmpComm }),
    });
    state.scannedHosts = res.hosts || [];
    statusEl.textContent = `Selesai! Ditemukan ${res.found_count} perangkat aktif di ${res.cidr}.`;
    renderScanResultsTable();
  } catch (err) {
    statusEl.textContent = '';
    document.getElementById('scanResultsContainer').innerHTML =
      `<p style="color:var(--danger);text-align:center;padding:20px;">Gagal scan: ${esc(err.message)}</p>`;
  } finally {
    btn.disabled = false;
  }
}

function renderScanResultsTable() {
  const hosts = state.scannedHosts || [];
  const btnAdopt = document.getElementById('btnBulkAdopt');
  if (!hosts.length) {
    btnAdopt.classList.add('hidden');
    document.getElementById('scanResultsContainer').innerHTML =
      '<p class="text-muted" style="text-align:center;padding:24px;">Tidak ada host aktif yang merespons pada blok IP tersebut.</p>';
    return;
  }

  btnAdopt.classList.remove('hidden');
  const rows = hosts
    .map((h, i) => {
      const checked = !h.already_registered ? 'checked' : '';
      const defName = `${h.detected_vendor !== 'Network Device' ? h.detected_vendor : 'Device'}-${h.ip.split('.').pop()}`;
      return `
        <tr>
          <td><input type="checkbox" class="scan-chk" data-idx="${i}" ${checked} /></td>
          <td class="mono"><strong>${esc(h.ip)}</strong>${h.already_registered ? ' <span class="badge badge-neutral">Terdaftar</span>' : ''}</td>
          <td class="mono">${esc(h.mac_address)}</td>
          <td class="mono">${h.latency_ms != null ? `${h.latency_ms.toFixed(1)} ms` : '-'}</td>
          <td>${(h.open_ports || []).map((p) => `<span class="badge badge-neutral mono">${p}</span>`).join(' ') || '-'}</td>
          <td><input type="text" class="form-control scan-name" data-idx="${i}" value="${esc(defName)}" style="padding:4px 8px;font-size:12.5px;" /></td>
          <td><input type="text" class="form-control scan-model" data-idx="${i}" value="${esc(h.detected_model)}" style="padding:4px 8px;font-size:12.5px;" /></td>
        </tr>
      `;
    })
    .join('');

  document.getElementById('scanResultsContainer').innerHTML = `
    <div class="table-responsive">
      <table class="noble-table">
        <thead>
          <tr>
            <th><input type="checkbox" checked onchange="toggleAllScanCheckboxes(this.checked)" /></th>
            <th>IP Address</th>
            <th>MAC Address</th>
            <th>Ping</th>
            <th>Port Aktif</th>
            <th>Nama Perangkat (Bisa Rename)</th>
            <th>Model Terdeteksi (Bisa Edit)</th>
          </tr>
        </thead>
        <tbody>${rows}</tbody>
      </table>
    </div>
  `;
}

function toggleAllScanCheckboxes(checked) {
  document.querySelectorAll('.scan-chk').forEach((c) => { c.checked = checked; });
}

async function submitBulkAdopt() {
  const site = document.getElementById('scanSiteSelect').value;
  if (!site) {
    showToast('Pilih Target Site / Group terlebih dahulu!', 'error');
    return;
  }
  const items = [];
  document.querySelectorAll('.scan-chk:checked').forEach((chk) => {
    const idx = parseInt(chk.dataset.idx, 10);
    const host = state.scannedHosts[idx];
    if (!host) return;
    const nameEl = document.querySelector(`.scan-name[data-idx="${idx}"]`);
    const modelEl = document.querySelector(`.scan-model[data-idx="${idx}"]`);
    items.push({
      ip: host.ip,
      mac_address: host.mac_address,
      name: nameEl?.value?.trim() || host.ip,
      model: modelEl?.value?.trim() || host.detected_model,
      location: document.getElementById('scanDefaultLoc').value.trim() || '-',
    });
  });

  if (!items.length) {
    showToast('Centang minimal 1 perangkat untuk di-Adopt.', 'error');
    return;
  }

  const payload = {
    device_type: document.getElementById('scanDeviceType').value,
    department: site,
    network_block: document.getElementById('scanCidr').value.trim(),
    probe_mode: document.getElementById('scanProbeMode').value,
    snmp_community: document.getElementById('scanSnmpComm').value.trim() || 'public',
    force_model: document.getElementById('scanForceModel').value.trim(),
    default_location: document.getElementById('scanDefaultLoc').value.trim() || '-',
    ssh_username: document.getElementById('scanSshUser')?.value?.trim() || '',
    ssh_password: document.getElementById('scanSshPass')?.value || '',
    items,
  };

  try {
    const res = await fetchJSON('/api/devices/bulk-adopt', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    closeScanModal();
    showToast(`${res.adopted_count} perangkat berhasil di-Adopt massal ke Site "${site}"!`, 'success');
    await refreshAll(true, true);
    if (payload.device_type === 'access_point') navigate('access_points');
    else navigate('network_devices');
  } catch (err) {
    showToast(`Gagal Adopt Massal: ${err.message}`, 'error');
  }
}

async function submitAdoptDevice(e) {
  e.preventDefault();
  const mac = document.getElementById('adoptMac').value;
  const payload = {
    operator_name: document.getElementById('adoptOperator').value.trim(),
    static_ip: document.getElementById('adoptIp').value.trim(),
    department: document.getElementById('adoptDept').value,
    location: document.getElementById('adoptLoc').value.trim(),
    device_type: document.getElementById('adoptType').value,
    network_block: document.getElementById('adoptSubnet').value.trim(),
    notes: document.getElementById('adoptNotes').value.trim(),
  };
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}/adopt`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    closeAdoptModal();
    showToast(`Perangkat ${mac} berhasil di-Adopt! Tombol Detail kini aktif.`, 'success');
    await refreshAll(true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

// -------------------- View: Site / Group Management --------------------
function filterBySite(siteName) {
  state.filterDept = siteName;
  navigate('devices');
}

function renderSites(root) {
  const cardsHtml = state.sites
    .map((s) => {
      const devs = state.devices.filter((d) => d.department === s.name);
      const upCount = devs.filter((d) => d.online).length;
      const downCount = devs.length - upCount;
      const critCount = devs.filter((d) => d.overall_health?.category === 'emergency').length;
      const catBadge =
        s.category === 'Fakultas'
          ? 'badge-primary'
          : s.category === 'Lembaga'
          ? 'badge-medium'
          : 'badge-high';

      return `
        <div class="card">
          <div class="card-body">
            <div class="card-header-flex" style="margin-bottom:8px;">
              <span class="badge ${catBadge}">${esc(s.category)} ${s.code ? `&bull; ${esc(s.code)}` : ''}</span>
              ${
                isAdmin()
                  ? `<button class="btn btn-danger-outline btn-sm" onclick="deleteSite(${s.id}, '${esc(s.name)}')">Hapus</button>`
                  : ''
              }
            </div>
            <h4 style="font-size:16px;font-weight:600;margin-bottom:4px;">${esc(s.name)}</h4>
            <p class="text-muted" style="font-size:12.5px;margin-bottom:12px;">${esc(s.description || 'Tidak ada deskripsi')}</p>
            <div class="spec-row"><span class="spec-key">Total Perangkat</span><span class="spec-val"><strong>${devs.length}</strong> unit</span></div>
            <div style="display:flex;gap:6px;flex-wrap:wrap;margin:10px 0 14px;">
              <span class="power-badge on"><span class="power-dot"></span> ${upCount} UP</span>
              <span class="power-badge off"><span class="power-dot"></span> ${downCount} DOWN</span>
              ${critCount > 0 ? `<span class="badge badge-emergency">${critCount} Darurat</span>` : ''}
            </div>
            <button class="btn btn-outline-primary btn-sm" style="width:100%;" onclick="filterBySite('${esc(s.name)}')">
              Lihat Perangkat di Site Ini
            </button>
          </div>
        </div>
      `;
    })
    .join('');

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Manajemen Site / Group (Fakultas, Unit Kerja &amp; Lembaga)</h3>
        <p class="page-subtitle">Petakan perangkat PC, Laptop, Access Point, Switch &amp; Router berdasarkan Site / Group</p>
      </div>
      ${
        isAdmin()
          ? `<div class="header-actions">
               <button class="btn btn-primary" onclick="openAddSiteModal()">
                 <i data-feather="plus"></i> Tambah Site / Group Baru
               </button>
             </div>`
          : ''
      }
    </div>

    <div class="grid-3">
      ${cardsHtml || '<p class="text-muted">Belum ada Site / Group terdaftar.</p>'}
    </div>
  `;
}

function openAddSiteModal() {
  document.getElementById('siteName').value = '';
  document.getElementById('siteCategory').value = 'Fakultas';
  document.getElementById('siteCode').value = '';
  document.getElementById('siteDesc').value = '';
  document.getElementById('addSiteModal').classList.remove('hidden');
  if (window.feather) feather.replace();
}

function closeAddSiteModal() {
  document.getElementById('addSiteModal').classList.add('hidden');
}

async function submitAddSite(e) {
  e.preventDefault();
  const payload = {
    name: document.getElementById('siteName').value.trim(),
    category: document.getElementById('siteCategory').value,
    code: document.getElementById('siteCode').value.trim(),
    default_subnet: '',
    description: document.getElementById('siteDesc').value.trim(),
  };
  try {
    const s = await fetchJSON('/api/sites', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    closeAddSiteModal();
    showToast(`Site / Group "${s.name}" berhasil ditambahkan!`, 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function deleteSite(id, name) {
  if (!confirm(`Hapus Site / Group "${name}"?`)) return;
  try {
    await fetchJSON(`/api/sites/${id}`, { method: 'DELETE' });
    showToast(`Site / Group "${name}" dihapus`, 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

function closeEditModal() {
  document.getElementById('editModal').classList.add('hidden');
}

async function submitEditDevice(e) {
  e.preventDefault();
  const mac = document.getElementById('editMac').value;
  const payload = {
    operator_name: document.getElementById('editOperator').value,
    static_ip: document.getElementById('editIp').value,
    department: document.getElementById('editDept').value,
    location: document.getElementById('editLoc').value,
    device_type: document.getElementById('editType').value,
    network_block: document.getElementById('editSubnet').value,
    probe_mode: document.getElementById('editProbeMode')?.value || 'ping',
    snmp_community: document.getElementById('editSnmpComm')?.value || 'public',
    device_model: document.getElementById('editDeviceModel')?.value?.trim() || '',
    ssh_username: document.getElementById('editSshUser')?.value?.trim() || '',
    ssh_password: document.getElementById('editSshPass')?.value || null,
    auto_reboot_enabled: Boolean(document.getElementById('editAutoRebootEnabled')?.checked),
    auto_reboot_interval_days: Math.max(1, Math.min(365, parseInt(document.getElementById('editAutoRebootDays')?.value || '7', 10) || 7)),
    auto_reboot_time: document.getElementById('editAutoRebootTime')?.value || '03:00',
    notes: document.getElementById('editNotes').value,
  };
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    closeEditModal();
    showToast('Data perangkat berhasil diperbarui', 'success');
    await refreshAll(true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function triggerSimulate(mac) {
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}/simulate`, { method: 'POST' });
    showToast('Diagnostik real-time berhasil dikirim ke server', 'success');
    await refreshAll(true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function forgetDevice(mac, operatorName) {
  if (
    !confirm(
      `Forget (unbind / lepas) perangkat "${operatorName}" (${mac})?\n\nPerangkat akan dihapus dari daftar monitoring dan tidak lagi dimonitor oleh server.`
    )
  ) {
    return;
  }
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}/forget`, { method: 'POST' });
    showToast(`Perangkat ${mac} berhasil di-Forget (unbind) dari monitoring.`, 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function deleteDevice(mac) {
  if (!confirm(`Hapus perangkat dengan MAC ${mac} dari server?`)) return;
  try {
    await fetchJSON(`/api/devices/${encodeURIComponent(mac)}`, { method: 'DELETE' });
    showToast('Perangkat dihapus', 'success');
    await refreshAll(true);
    navigate('devices');
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function submitAddNetwork(e) {
  e.preventDefault();
  const payload = {
    cidr: document.getElementById('netCidr').value,
    description: document.getElementById('netDesc').value,
    mikrotik_dhcp_server: document.getElementById('netDhcp').value || 'dhcp1',
    gateway_ip: document.getElementById('netGw').value || '',
  };
  try {
    await fetchJSON('/api/networks', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    showToast('Blok IP berhasil ditambahkan', 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function deleteNetwork(id) {
  try {
    await fetchJSON(`/api/networks/${id}`, { method: 'DELETE' });
    showToast('Blok IP dihapus', 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

function copyMikrotikScript() {
  navigator.clipboard.writeText(state.mikrotikScript || '');
  showToast('Script MikroTik disalin ke clipboard!', 'success');
}

function downloadMikrotikScript() {
  const blob = new Blob([state.mikrotikScript || ''], { type: 'text/plain;charset=utf-8' });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = 'diagnode-mikrotik-static-leases.rsc';
  a.click();
  URL.revokeObjectURL(a.href);
}

// -------------------- View: User Management (Admin & Teknisi Self-Edit) --------------------
function handleAvatarFileChange(e, mode) {
  const file = e.target.files?.[0];
  if (!file) return;
  if (!file.type.startsWith('image/')) {
    showToast('File harus berupa gambar (JPG/PNG/WebP).', 'error');
    return;
  }
  const reader = new FileReader();
  reader.onload = (ev) => {
    const img = new Image();
    img.onload = () => {
      const maxDim = 200;
      let w = img.width;
      let h = img.height;
      if (w > h && w > maxDim) {
        h = Math.round((h * maxDim) / w);
        w = maxDim;
      } else if (h >= w && h > maxDim) {
        w = Math.round((w * maxDim) / h);
        h = maxDim;
      }
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext('2d');
      ctx.drawImage(img, 0, 0, w, h);
      const dataUrl = canvas.toDataURL('image/jpeg', 0.82);
      const hiddenEl = document.getElementById(mode === 'new' ? 'newUserAvatarData' : 'editUserAvatarData');
      const prevEl = document.getElementById(mode === 'new' ? 'newUserAvatarPreview' : 'editUserAvatarPreview');
      if (hiddenEl) hiddenEl.value = dataUrl;
      if (prevEl) prevEl.innerHTML = `<img src="${dataUrl}" alt="Preview" class="avatar-img" />`;
    };
    img.src = ev.target.result;
  };
  reader.readAsDataURL(file);
}

function clearAvatarPreview(mode) {
  const hiddenEl = document.getElementById(mode === 'new' ? 'newUserAvatarData' : 'editUserAvatarData');
  const fileEl = document.getElementById(mode === 'new' ? 'newUserAvatarFile' : 'editUserAvatarFile');
  const prevEl = document.getElementById(mode === 'new' ? 'newUserAvatarPreview' : 'editUserAvatarPreview');
  if (hiddenEl) hiddenEl.value = '';
  if (fileEl) fileEl.value = '';
  if (prevEl) prevEl.textContent = 'U';
}

function renderUsers(root) {
  const admin = isAdmin();
  const isTeknisi = state.user?.role === 'teknisi';

  const rows = state.users
    .map((u) => {
      const roleBadge =
        u.role === 'admin'
          ? '<span class="badge badge-primary">Admin</span>'
          : '<span class="badge badge-high">Teknisi</span>';
      const statusBadge = u.active
        ? '<span class="badge badge-high">Aktif</span>'
        : '<span class="badge badge-emergency">Nonaktif</span>';
      const isSelf = u.id === state.user?.id;
      const canEdit = admin || (isTeknisi && isSelf);
      const editBtnLabel = admin ? 'Edit / Reset PW' : 'Ubah Password / Foto';

      return `
        <tr>
          <td>
            <div style="display:flex;align-items:center;gap:10px;">
              <div class="avatar avatar-sm">${renderAvatarInner(u.full_name, u.avatar_url)}</div>
              <div>
                <div style="font-weight:500;">${esc(u.full_name)} ${isSelf ? '<span class="badge badge-neutral" style="margin-left:4px;">Anda</span>' : ''}</div>
                <div class="mono text-muted" style="font-size:12px;">@${esc(u.username)}</div>
              </div>
            </div>
          </td>
          <td>${roleBadge}</td>
          <td>${statusBadge}</td>
          <td class="text-muted">${formatTimeAgo(u.last_login)}</td>
          <td>
            <div style="display:flex;gap:6px;align-items:center;">
              ${
                canEdit
                  ? `<button class="btn btn-light btn-sm" onclick="openEditUserModal('${esc(u.id)}')">${editBtnLabel}</button>`
                  : `<span class="text-muted" style="font-size:12px;">Hanya Admin</span>`
              }
              ${
                admin && !isSelf
                  ? `<button class="btn btn-danger-outline btn-sm" onclick="deleteUser('${esc(u.id)}', '${esc(u.username)}')">Hapus</button>`
                  : ''
              }
            </div>
          </td>
        </tr>
      `;
    })
    .join('');

  root.innerHTML = `
    <div class="page-header">
      <div>
        <h3 class="page-title">Manajemen User &amp; Hak Akses</h3>
        <p class="page-subtitle">
          ${
            admin
              ? 'Kelola akun login aplikasi, foto profil header, dan hak akses Admin / Teknisi'
              : 'Anda masuk sebagai <strong>Teknisi</strong> — Anda hanya dapat mengubah password &amp; foto profil akun Anda sendiri'
          }
        </p>
      </div>
      ${
        admin
          ? `<div class="header-actions">
               <button class="btn btn-primary" onclick="openAddUserModal()">
                 <i data-feather="user-plus"></i> Tambah User Baru
               </button>
             </div>`
          : ''
      }
    </div>

    <div class="card">
      <div class="card-body">
        <div class="card-header-flex">
          <span class="card-title"><i data-feather="users"></i> Daftar User Terdaftar (${state.users.length})</span>
        </div>
        <div class="table-responsive">
          <table class="noble-table">
            <thead>
              <tr>
                <th>Foto, Nama &amp; Username</th>
                <th>Role</th>
                <th>Status</th>
                <th>Login Terakhir</th>
                <th>Aksi</th>
              </tr>
            </thead>
            <tbody>${rows}</tbody>
          </table>
        </div>
      </div>
    </div>
  `;
}

function openAddUserModal() {
  if (!isAdmin()) return;
  document.getElementById('newUserFullName').value = '';
  document.getElementById('newUserUsername').value = '';
  document.getElementById('newUserPassword').value = '';
  document.getElementById('newUserRole').value = 'teknisi';
  clearAvatarPreview('new');
  document.getElementById('addUserModal').classList.remove('hidden');
  if (window.feather) feather.replace();
}

function closeAddUserModal() {
  document.getElementById('addUserModal').classList.add('hidden');
}

async function submitCreateUser(e) {
  e.preventDefault();
  const payload = {
    full_name: document.getElementById('newUserFullName').value.trim(),
    username: document.getElementById('newUserUsername').value.trim(),
    password: document.getElementById('newUserPassword').value,
    role: document.getElementById('newUserRole').value,
    avatar_url: document.getElementById('newUserAvatarData')?.value || '',
  };
  try {
    const u = await fetchJSON('/api/users', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    closeAddUserModal();
    showToast(`User @${u.username} (${u.role}) berhasil ditambahkan!`, 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

function openEditUserModal(id) {
  const u = state.users.find((x) => x.id === id);
  if (!u) return;
  const admin = isAdmin();
  const isSelf = u.id === state.user?.id;
  if (!admin && !(state.user?.role === 'teknisi' && isSelf)) {
    showToast('Akses ditolak: Anda hanya dapat mengubah akun Anda sendiri.', 'error');
    return;
  }

  document.getElementById('editUserModalTitle').textContent = admin
    ? 'Edit User, Foto & Reset Password'
    : 'Ubah Password & Foto Profil Saya';
  document.getElementById('editUserId').value = u.id;
  document.getElementById('editUserUsername').value = u.username;
  document.getElementById('editUserFullName').value = u.full_name;
  document.getElementById('editUserRole').value = u.role;
  document.getElementById('editUserActive').value = String(u.active);
  document.getElementById('editUserPassword').value = '';

  const roleRow = document.getElementById('editUserRoleRow');
  if (roleRow) roleRow.classList.toggle('hidden', !admin);

  const avData = document.getElementById('editUserAvatarData');
  const avFile = document.getElementById('editUserAvatarFile');
  const avPrev = document.getElementById('editUserAvatarPreview');
  if (avData) avData.value = u.avatar_url || '';
  if (avFile) avFile.value = '';
  if (avPrev) avPrev.innerHTML = renderAvatarInner(u.full_name, u.avatar_url);

  document.getElementById('editUserModal').classList.remove('hidden');
  if (window.feather) feather.replace();
}

function closeEditUserModal() {
  document.getElementById('editUserModal').classList.add('hidden');
}

async function submitEditUser(e) {
  e.preventDefault();
  const id = document.getElementById('editUserId').value;
  const pw = document.getElementById('editUserPassword').value.trim();
  const admin = isAdmin();
  const payload = {
    full_name: document.getElementById('editUserFullName').value.trim(),
    password: pw.length ? pw : null,
    avatar_url: document.getElementById('editUserAvatarData')?.value ?? '',
  };
  if (admin) {
    payload.role = document.getElementById('editUserRole').value;
    payload.active = document.getElementById('editUserActive').value === 'true';
  }
  try {
    const updated = await fetchJSON(`/api/users/${encodeURIComponent(id)}`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    if (updated && state.user && updated.id === state.user.id) {
      state.user = updated;
      updateNavbarUser();
    }
    closeEditUserModal();
    showToast('Data user berhasil diperbarui', 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

async function deleteUser(id, username) {
  if (!confirm(`Hapus user @${username}?`)) return;
  try {
    await fetchJSON(`/api/users/${encodeURIComponent(id)}`, { method: 'DELETE' });
    showToast(`User @${username} dihapus`, 'success');
    await refreshAll(true, true);
  } catch (err) {
    showToast(err.message, 'error');
  }
}

// -------------------- Bootstrap --------------------
document.addEventListener('DOMContentLoaded', async () => {
  applySavedTheme();
  const sidebar = document.getElementById('sidebar');
  document.getElementById('mobileMenuBtn')?.addEventListener('click', () => sidebar.classList.toggle('open'));
  document.getElementById('sidebarToggle')?.addEventListener('click', () => sidebar.classList.toggle('open'));

  if (state.token) {
    try {
      const me = await fetchJSON('/api/auth/me');
      state.user = me;
      showMainApp();
      await startAuthenticatedSession();
      return;
    } catch (_) {
      localStorage.removeItem('diagnode_token');
      state.token = null;
    }
  }
  showLoginScreen('');
});
