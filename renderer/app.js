'use strict';
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
function toast(msg) { const t = $('#toast'); t.textContent = msg; t.classList.add('show'); setTimeout(() => t.classList.remove('show'), 3600); }
function go(page) {
  document.querySelectorAll('.page').forEach(p => p.classList.toggle('active', p.id === 'page-' + page));
  document.querySelectorAll('#nav button').forEach(b => b.classList.toggle('active', b.dataset.page === page));
  if (page === 'net' && !netDone) runNet();
}
window.__go = go;
document.querySelectorAll('#nav button').forEach(b => b.onclick = () => go(b.dataset.page));
document.querySelectorAll('[data-go]').forEach(c => c.onclick = () => go(c.dataset.go));

const invoke = window.__TAURI__ ? window.__TAURI__.core.invoke : null;
const api = invoke ? {
  scanPC: () => invoke('pc_scan'),
  cleanTemp: () => invoke('pc_clean_temp'),
  killProcess: (pid) => invoke('pc_kill', { pid }),
  livePC: () => invoke('pc_live'),
  startupToggle: (name, location, enable) => invoke('pc_startup_toggle', { name, location, enable }),
  pickFolder: () => invoke('file_pick_folder'),
  lockCheck: (path) => invoke('file_lock_check', { path }),
  deleteFile: (path) => invoke('file_delete', { path }),
  diagnoseNet: () => invoke('net_diagnose'),
  speedTest: () => invoke('net_speed'),
  onSpeedProgress: (cb) => window.__TAURI__.event.listen('net-speed-progress', (e) => cb(e.payload)),
  pickFile: () => invoke('file_pick'),
  inspectFile: (path) => invoke('file_inspect', { path }),
  convertFile: (path, action) => invoke('file_convert', { path, action }),
  showInFolder: (path) => invoke('shell_show', { path }),
  openPath: (path) => invoke('shell_open', { path }),
} : null;
let lastScan = null, netDone = false;

async function runScan() {
  if (!api) { $('#scoreTitle').textContent = 'Preview mode'; $('#scoreText').textContent = 'Open the BagdeTask app to scan this PC.'; return; }
  $('#scanBtn').disabled = true; $('#scanBtn').textContent = 'Scanning…';
  try {
    const r = await api.scanPC(); lastScan = r;
    $('#scoreNum').textContent = r.score;
    $('#ringFg').style.strokeDashoffset = 327 * (1 - r.score / 100);
    $('#ringFg').style.stroke = r.score >= 85 ? '#2E9E4F' : r.score >= 60 ? '#F97316' : '#D93025';
    $('#scoreTitle').textContent = r.issues.length === 0 ? 'Your PC is healthy' : r.score >= 70 ? 'Your PC needs a little care' : 'Your PC needs attention';
    $('#scoreText').textContent = r.issues.length === 0 ? 'No problems found. Nice and clean.' :
      `${r.issues.length} thing${r.issues.length > 1 ? 's are' : ' is'} slowing it down. Fixing them takes about a minute.`;
    $('#lastScan').textContent = 'Last scan: ' + new Date(r.scannedAt).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
    $('#pcFacts').innerHTML =
      `<li>✓ &nbsp;Memory: <b>${r.ramFreeGB} GB free</b> of ${r.ramTotalGB} GB</li>
       <li>✓ &nbsp;Processor load: <b>${r.cpu}%</b></li>
       ${r.disk ? `<li>✓ &nbsp;Main drive: <b>${r.disk.freeGB} GB free</b> of ${r.disk.totalGB} GB</li>` : ''}
       <li>✓ &nbsp;Startup apps: <b>${r.startupCount}</b></li>
       <li>🛡 &nbsp;0 files uploaded — all local</li>`;
    const pill = $('#pcPill');
    pill.textContent = r.issues.length ? `${r.issues.length} issue${r.issues.length > 1 ? 's' : ''} found` : 'Healthy';
    pill.className = 'pill ' + (r.issues.length ? 'warn' : 'ok');
    $('#pcCardText').textContent = r.issues.length ? 'Open PC Doctor to see what is slowing it down — and fix it in one click.' : 'No problems found. Your PC is running clean.';
    renderIssues(r);
  } catch (e) { toast('Scan failed: ' + e.message); }
  $('#scanBtn').disabled = false; $('#scanBtn').textContent = 'Scan now';
}
function renderIssues(r) {
  $('#pcIssues').innerHTML = r.issues.length ? r.issues.map(i => `
    <div class="card issue"><div class="dot ${i.severity}"></div><div class="grow">
      <h3>${esc(i.title)}</h3><p class="muted">${esc(i.detail)}</p></div>
      ${i.fix ? `<button class="fixbtn" data-fix="${esc(i.fix.action)}" data-pid="${i.fix.pid || ''}">${esc(i.fix.label)}</button>` : ''}
    </div>`).join('') : '<div class="card"><h3>✓ No problems found</h3><p class="muted">Your PC is running clean.</p></div>';
  $('#procList').innerHTML = r.processes.map(p =>
    `<div class="proc"><span>${esc(p.name)}${p.count > 1 ? ` <span class="tiny">× ${p.count}</span>` : ''}</span><b>${p.mb >= 1024 ? (p.mb / 1024).toFixed(1) + ' GB' : p.mb + ' MB'}</b></div>`).join('') || 'No data';
  renderStartup(r.startup);
  document.querySelectorAll('[data-fix]').forEach(b => b.onclick = async () => {
    b.disabled = true;
    if (b.dataset.fix === 'clean-temp') { const r2 = await api.cleanTemp(); toast(`Cleaned ${r2.freedMB} MB of junk (${r2.removed} items)`); runScan(); }
    else if (b.dataset.fix === 'kill') { b.disabled = false; confirmEnd(+b.dataset.pid, b.textContent.replace(/^Close /, ''), () => setTimeout(runScan, 900)); }
    else if (b.dataset.fix === 'show-startup') { pcTab('startup'); b.disabled = false; }
  });
}
$('#scanBtn').onclick = runScan; $('#rescanBtn').onclick = runScan;

// File Doctor
const drop = $('#drop');
[drop, $('#dropConvert')].forEach(d => {
  ['dragover', 'dragenter'].forEach(ev => d.addEventListener(ev, e => { e.preventDefault(); d.classList.add('over'); }));
  ['dragleave', 'drop'].forEach(ev => d.addEventListener(ev, e => { e.preventDefault(); d.classList.remove('over'); }));
});
if (window.__TAURI__) {
  window.__TAURI__.event.listen('tauri://drag-drop', (e) => {
    const paths = e.payload && e.payload.paths;
    if (paths && paths[0]) { go('file'); if (fileTabName === 'convert') handleFile(paths[0]); else checkLock(paths[0]); }
  });
  window.__TAURI__.event.listen('tauri://drag-over', () => drop.classList.add('over'));
  window.__TAURI__.event.listen('tauri://drag-leave', () => drop.classList.remove('over'));
}
$('#pickBtn').onclick = async () => { if (!api) return toast('Open the BagdeTask app to convert files.'); const p = await api.pickFile(); if (p) handleFile(p); };
async function handleFile(p) {
  if (!p) return toast('Could not read that file path.');
  $('#fileResult').innerHTML = '<div class="card loading"><span class="spinner"></span>Looking at your file…</div>';
  try {
    const info = await api.inspectFile(p);
    let extra = '';
    if (info.note) extra += `<p class="muted">${esc(info.note)}</p>`;
    if (info.pages) extra += `<p class="muted">This PDF has <b>${info.pages} page${info.pages > 1 ? 's' : ''}</b> and looks healthy.</p>`;
    if (info.entries) extra += `<p class="muted">Contains ${info.entryCount} file(s):</p><pre class="preview">${esc(info.entries.map(e => `${e.name}  (${e.sizeKB} KB)`).join('\n'))}</pre>`;
    if (info.preview) extra += `<pre class="preview">${esc(info.preview)}</pre>`;
    $('#fileResult').innerHTML = `<div class="card"><h3>${esc(info.name)}</h3>
      <p class="muted">${info.sizeMB} MB · ${esc(info.kind)}${info.realType ? ' · really a ' + esc(info.realType.toUpperCase()) + ' inside' : ''}</p>${extra}
      <div class="row">${info.actions.map(a => `<button class="primary" data-act="${a.id}">${esc(a.label)}</button>`).join('')}</div>
      <div id="convOut"></div></div>`;
    document.querySelectorAll('[data-act]').forEach(b => b.onclick = async () => {
      b.disabled = true; b.textContent = 'Working…';
      const r = await api.convertFile(p, b.dataset.act);
      b.disabled = false; b.textContent = info.actions.find(a => a.id === b.dataset.act).label;
      $('#convOut').innerHTML = r.ok
        ? `<p style="color:#137333"><b>✓ Done:</b> ${esc(r.output)}</p><div class="row"><button class="secondary" id="openOut">Open it</button><button class="secondary" id="showOut">Show in folder</button></div>`
        : `<p style="color:#B3261E"><b>Could not convert:</b> ${esc(r.error)}</p>`;
      if (r.ok) { $('#openOut').onclick = () => api.openPath(r.output); $('#showOut').onclick = () => api.showInFolder(r.output); }
    });
  } catch (e) { $('#fileResult').innerHTML = `<div class="card"><p style="color:#B3261E">Could not open this file: ${esc(e.message)}</p></div>`; }
}

// Net Doctor
async function runNet() {
  if (!api) { $('#netVerdict').textContent = 'Open the BagdeTask app to check your connection.'; return; }
  netDone = true; $('#netVerdict').textContent = 'Checking your connection…';
  try {
    const r = await api.diagnoseNet();
    const icon = { ok: '✓', weak: '⚠', bad: '✕', unknown: '?' };
    const color = { ok: '#137333', weak: '#F97316', bad: '#D93025', unknown: '#999' };
    $('#chain').innerHTML = r.chain.map((n, i) =>
      `${i ? '<div class="arrow">→</div>' : ''}<div class="node"><div class="st" style="color:${color[n.status]}">${icon[n.status]}</div><b>${esc(n.label)}</b><span>${esc(n.detail)}</span></div>`).join('');
    $('#netVerdict').textContent = r.verdict;
    const pill = $('#netPill');
    pill.textContent = r.culprit === 'none' ? 'Healthy' : r.culprit === 'wifi' ? 'Wi-Fi is weak' : 'Problem found';
    pill.className = 'pill ' + (r.culprit === 'none' ? 'ok' : 'warn');
    $('#netCardText').textContent = [r.wifi.connected ? `Wi-Fi signal ${r.wifi.signalPct}%` : null, r.internetMs != null ? `Internet reply ${r.internetMs} ms` : 'Connection checked'].filter(Boolean).join(' · ');
  } catch (e) { $('#netVerdict').textContent = 'Check failed: ' + e.message; }
}
$('#netBtn').onclick = runNet;
if (api && api.onSpeedProgress) api.onSpeedProgress(p => { $('#speedOut').innerHTML = `Testing… ${p}%`; });
$('#speedBtn').onclick = async () => {
  if (!api) return; $('#speedBtn').disabled = true; $('#speedOut').textContent = 'Testing… 0%';
  const r = await api.speedTest();
  $('#speedOut').innerHTML = r.ok ? `<b>${r.downloadMbps} Mbps</b> download speed` : 'Speed test failed — check your connection.';
  $('#speedBtn').disabled = false;
};
runScan(); runNet();

// ---------- Confirm modal ----------
let modalCb = null;
function confirmBox(title, text, okLabel, cb) {
  $('#modalTitle').textContent = title;
  $('#modalText').textContent = text;
  $('#modalOk').textContent = okLabel;
  $('#modal').hidden = false;
  modalCb = cb;
}
$('#modalCancel').onclick = () => { $('#modal').hidden = true; modalCb = null; };
$('#modalOk').onclick = () => { $('#modal').hidden = true; const cb = modalCb; modalCb = null; if (cb) cb(); };
function confirmEnd(pid, name, after) {
  confirmBox(`End task: ${name}?`,
    `This will force-close ${name} (PID ${pid}). Any unsaved work in it will be lost. Only do this if the program is stuck or you are sure you don't need it.`,
    'End task', async () => {
      const r = await api.killProcess(pid);
      toast(r.ok ? `${name} closed.` : r.error);
      if (after) after();
    });
}

// ---------- PC Doctor tabs + live Task Manager ----------
let pcTabName = 'issues', liveTimer = null, lastLive = null;
let sortKey = 'cpu', sortDir = -1;
const hist = { cpu: [], ram: [], disk: [], net: [] };
function pcTab(name) {
  pcTabName = name;
  document.querySelectorAll('#pcTabs button').forEach(b => b.classList.toggle('active', b.dataset.tab === name));
  document.querySelectorAll('#page-pc .tabpane').forEach(p => p.classList.toggle('active', p.id === 'pane-' + name));
  if ((name === 'processes' || name === 'performance') && api) { pollLive(); startLive(); }
  else stopLive();
}
document.querySelectorAll('#pcTabs button').forEach(b => b.onclick = () => pcTab(b.dataset.tab));
function startLive() { stopLive(); liveTimer = setInterval(pollLive, 2000); }
function stopLive() { if (liveTimer) clearInterval(liveTimer); liveTimer = null; }
async function pollLive() {
  if (!api) return;
  try {
    const r = await api.livePC(); lastLive = r;
    renderProcesses(); renderPerf(r.perf);
  } catch (e) { /* keep last view */ }
}
function renderProcesses() {
  if (!lastLive) return;
  const q = ($('#procSearch').value || '').toLowerCase();
  let rows = lastLive.processes.filter(p => !q || p.name.toLowerCase().includes(q));
  rows = [...rows].sort((a, b) => {
    const v = sortKey === 'name' ? a.name.localeCompare(b.name) : a[sortKey] - b[sortKey];
    return v * sortDir;
  });
  $('#procCount').textContent = `${rows.length} programs running`;
  document.querySelectorAll('.ptable th[data-sort]').forEach(th => th.classList.toggle('sorted', th.dataset.sort === sortKey));
  document.querySelectorAll('.ptable th[data-sort]').forEach(th => th.dataset.dir = th.dataset.sort === sortKey ? (sortDir === 1 ? '▲' : '▼') : '');
  $('#procTable').innerHTML = rows.map(p => `<tr>
    <td><b>${esc(p.name.replace(/\.exe$/i, ''))}</b></td>
    <td class="${p.cpu >= 25 ? 'hot' : ''}">${p.cpu.toFixed(1)}%</td>
    <td class="${p.mb >= 2048 ? 'hot' : ''}">${p.mb >= 1024 ? (p.mb / 1024).toFixed(1) + ' GB' : p.mb + ' MB'}</td>
    <td class="tiny">${p.pid}</td>
    <td style="text-align:right"><button class="endbtn" data-end="${p.pid}" data-name="${esc(p.name)}">End task</button></td></tr>`).join('')
    || '<tr><td colspan="5" class="muted">No program matches your search.</td></tr>';
  document.querySelectorAll('[data-end]').forEach(b => b.onclick = () =>
    confirmEnd(+b.dataset.end, b.dataset.name.replace(/\.exe$/i, ''), () => setTimeout(pollLive, 700)));
}
$('#procSearch').addEventListener('input', renderProcesses);
document.querySelectorAll('.ptable th[data-sort]').forEach(th => th.onclick = () => {
  const k = th.dataset.sort;
  if (sortKey === k) sortDir = -sortDir; else { sortKey = k; sortDir = k === 'name' ? 1 : -1; }
  renderProcesses();
});
function drawSpark(id, data, max, color) {
  const c = $(id); if (!c) return;
  const ctx = c.getContext('2d'), W = c.width, H = c.height;
  ctx.clearRect(0, 0, W, H);
  ctx.strokeStyle = '#E3E9F2'; ctx.lineWidth = 1;
  [0.25, 0.5, 0.75].forEach(f => { ctx.beginPath(); ctx.moveTo(0, H * f); ctx.lineTo(W, H * f); ctx.stroke(); });
  if (!data.length) return;
  const m = Math.max(max, ...data) * 1.15;
  const x0 = W - (data.length - 1) / 59 * W;
  const pt = (v, i) => [x0 + i / 59 * W, H - 6 - (v / m) * (H - 16)];
  ctx.beginPath();
  data.forEach((v, i) => { const [x, y] = pt(v, i); i ? ctx.lineTo(x, y) : ctx.moveTo(x, y); });
  ctx.strokeStyle = color; ctx.lineWidth = 2.5; ctx.lineJoin = 'round'; ctx.stroke();
  const [lx, ly] = pt(data[data.length - 1], data.length - 1);
  ctx.lineTo(lx, H); ctx.lineTo(x0, H); ctx.closePath();
  ctx.fillStyle = color + '22'; ctx.fill();
  ctx.beginPath(); ctx.arc(lx - 3, ly, 4, 0, 7); ctx.fillStyle = color; ctx.fill();
}
function renderPerf(p) {
  $('#perfCpu').textContent = p.cpu + '%';
  $('#perfRam').textContent = p.ramPct + '%';
  $('#perfRamSub').textContent = `${p.ramUsedGB} GB used of ${p.ramTotalGB} GB. Full memory makes the PC swap to disk and crawl.`;
  $('#perfDisk').textContent = p.diskMBs.toFixed(1) + ' MB/s';
  $('#perfDiskSub').textContent = `Main drive: ${p.diskFreeGB} GB free of ${p.diskTotalGB} GB.`;
  $('#perfNet').textContent = (p.netDownMBs + p.netUpMBs).toFixed(2) + ' MB/s';
  const push = (arr, v) => { arr.push(v); if (arr.length > 60) arr.shift(); };
  push(hist.cpu, p.cpu); push(hist.ram, p.ramPct); push(hist.disk, p.diskMBs); push(hist.net, p.netDownMBs + p.netUpMBs);
  drawSpark('#sparkCpu', hist.cpu, 100, '#0B2A5B');
  drawSpark('#sparkRam', hist.ram, 100, '#F97316');
  drawSpark('#sparkDisk', hist.disk, 10, '#0F766E');
  drawSpark('#sparkNet', hist.net, 1, '#7C3AED');
}
function renderStartup(list) {
  $('#startupList').innerHTML = (list || []).map((s, i) => `
    <div class="lockproc"><div class="grow"><b>${esc(s.name)}</b>
    <div class="exe">${esc(s.command || s.location || '')}</div></div>
    <span class="pill ${s.enabled ? 'warn' : 'ok'}">${s.enabled ? 'Starts with PC' : 'Off'}</span>
    <button class="togglebtn ${s.enabled ? '' : 'off'}" data-startup="${i}">${s.enabled ? 'Turn off' : 'Turn on'}</button></div>`).join('')
    || '<p class="muted">No startup apps found. Your PC starts clean.</p>';
  document.querySelectorAll('[data-startup]').forEach(b => b.onclick = async () => {
    const s = list[+b.dataset.startup];
    b.disabled = true;
    const r = await api.startupToggle(s.name, s.location || '', !s.enabled);
    if (r.ok) { toast(s.enabled ? `${s.name} will no longer start with your PC.` : `${s.name} will start with your PC again.`); runScan(); }
    else { toast(r.error || 'Could not change it.'); b.disabled = false; }
  });
}

// ---------- File Doctor tabs + lock hunter ----------
let fileTabName = 'lock', lockPath = null;
function fileTab(name) {
  fileTabName = name;
  document.querySelectorAll('#fileTabs button').forEach(b => b.classList.toggle('active', b.dataset.ftab === name));
  document.querySelectorAll('#page-file .tabpane').forEach(p => p.classList.toggle('active', p.id === 'fpane-' + name));
}
document.querySelectorAll('#fileTabs button').forEach(b => b.onclick = () => fileTab(b.dataset.ftab));
$('#lockPickBtn').onclick = async () => { if (!api) return toast('Open the BagdeTask app.'); const p = await api.pickFile(); if (p) checkLock(p); };
$('#lockPickFolderBtn').onclick = async () => { if (!api) return toast('Open the BagdeTask app.'); const p = await api.pickFolder(); if (p) checkLock(p); };
async function checkLock(p) {
  lockPath = p;
  $('#lockResult').innerHTML = '<div class="card loading"><span class="spinner"></span>Checking who is using it…</div>';
  try {
    const r = await api.lockCheck(p);
    if (!r.locked) {
      $('#lockResult').innerHTML = `<div class="card">
        <h3 style="color:#137333">✓ Nobody is using “${esc(r.name)}”</h3>
        <p class="muted">${esc(r.note)}</p>
        <div class="row">${r.isFolder ? '' : '<button class="danger" id="lockDelete">Delete this file</button>'}
        <button class="secondary" id="lockRecheck">Check again</button>
        <button class="secondary" id="lockShow">Show in folder</button></div></div>`;
      const del = $('#lockDelete');
      if (del) del.onclick = () => confirmBox(`Delete “${r.name}”?`,
        'This deletes the file permanently (it does not go to the Recycle Bin). Make sure you really don\'t need it.',
        'Delete file', async () => {
          try { await api.deleteFile(p); toast('File deleted.'); $('#lockResult').innerHTML = ''; }
          catch (e) { toast(String(e)); checkLock(p); }
        });
    } else {
      $('#lockResult').innerHTML = `<div class="card">
        <h3 style="color:#B3261E">🔒 “${esc(r.name)}” is being used by ${r.processes.length} program${r.processes.length > 1 ? 's' : ''}</h3>
        <p class="muted">That's why Windows won't let you delete or move it. Stop the program below, then delete the file. <b>Save your work in that program first</b> — stopping it force-closes it.</p>
        ${r.processes.map(pr => `<div class="lockproc"><div class="grow">
          <b>${esc((pr.appName || pr.name).replace(/\.exe$/i, ''))}</b> <span class="tiny">PID ${pr.pid}</span>
          <div class="exe">${esc(pr.exe || pr.name)}</div></div>
          <button class="endbtn" data-stop="${pr.pid}" data-name="${esc(pr.appName || pr.name)}">Stop this program</button></div>`).join('')}
        <div class="row"><button class="secondary" id="lockRecheck">Check again</button></div></div>`;
      document.querySelectorAll('[data-stop]').forEach(b => b.onclick = () =>
        confirmEnd(+b.dataset.stop, b.dataset.name.replace(/\.exe$/i, ''), () => setTimeout(() => checkLock(p), 900)));
    }
    const rc = $('#lockRecheck'); if (rc) rc.onclick = () => checkLock(p);
    const sh = $('#lockShow'); if (sh) sh.onclick = () => api.showInFolder(p);
  } catch (e) {
    $('#lockResult').innerHTML = `<div class="card"><p style="color:#B3261E">${esc(String(e))}</p></div>`;
  }
}
