// Front door test: finds which of the saved addresses answers and goes there. Nothing is sent anywhere except the check itself (GET /api/health).
const $ = (id) => document.getElementById(id), KEY = 'front-door.addresses', HOME = 'http://turbomusic.local:47813';
const isLocal = (a) => { const h = new URL(a).hostname; return /\.local$|^10\.|^192\.168\.|^172\.(1[6-9]|2\d|3[01])\./.test(h); };
const isTail = (a) => { const h = new URL(a).hostname; return /^100\.(6[4-9]|[7-9]\d|1[01]\d|12[0-7])\.|\.ts\.net$/.test(h); };
const kind = (a) => (isLocal(a) ? 'home' : isTail(a) ? 'tailscale' : 'away');
const label = (a) => ({ home: 'At home', tailscale: 'Tailscale', away: 'Anywhere' })[kind(a)];
const clean = (raw) => { try { const s = raw.trim(), u = new URL(/^https?:\/\//i.test(s) ? s : (/^(\d+\.){3}\d+|^[^/:]+\.local\b/i.test(s) ? 'http://' : 'https://') + s); return /^https?:$/.test(u.protocol) && !u.username && !u.password ? u.origin : null; } catch { return null; } };
const load = () => { try { const l = JSON.parse(localStorage.getItem(KEY)); if (Array.isArray(l)) return l.map((x) => clean(String(x))).filter(Boolean); } catch {} return [HOME]; };
const save = (l) => { try { localStorage.setItem(KEY, JSON.stringify([...new Set(l)])); } catch {} draw(); };
let last = [];

async function permission() {
  try { return (await navigator.permissions.query({ name: 'local-network' })).state; } catch { return 'unknown'; }
}
async function check(address, wait) {
  const t = performance.now(), stop = new AbortController(), timer = setTimeout(() => stop.abort(), wait);
  const o = { signal: stop.signal, cache: 'no-store', credentials: 'omit' };
  if (isLocal(address)) o.targetAddressSpace = 'local';
  let ok = false, note;
  try {
    const r = await fetch(address + '/api/health', o), j = await r.json();
    ok = j.ok === true && 'apiVersion' in j; note = ok ? 'answered' : 'something else is there';
  } catch (e) { note = stop.signal.aborted ? 'no answer in time' : 'could not check'; }
  clearTimeout(timer);
  return { address, ok, note, ms: Math.round(performance.now() - t) };
}
/** Local addresses win. Another address is only used once every local one has failed. */
async function find() {
  const before = await permission(), all = load();
  const wait = (a) => (!isLocal(a) ? 8000 : before === 'granted' || before === 'denied' ? 4000 : 60000); // a person may be reading the question
  const runs = all.map((a) => check(a, wait(a)));
  const local = runs.filter((_, i) => isLocal(all[i])), other = runs.filter((_, i) => !isLocal(all[i]));
  const best = async (group) => { const w = group.map((p) => p.then((r) => (r.ok ? r : Promise.reject(r)))); return Promise.any(w).catch(() => null); };
  const hit = (await best(local)) ?? (await best(other));
  return { hit, before, finish: async () => ({ results: await Promise.all(runs), after: await permission() }) };
}
function item(text, small, button, act) {
  const li = document.createElement('li'), d = document.createElement('div'), s = document.createElement('small'), b = document.createElement('button');
  d.textContent = text; s.textContent = small; d.append(s); b.textContent = button; b.onclick = act; li.append(d, b); return li;
}
function draw() {
  $('list').replaceChildren(...load().map((a) => { const r = last.find((x) => x.address === a);
    return item(a, label(a) + (r ? ` · ${r.note}, ${r.ms} ms` : ''), 'Remove', () => save(load().filter((x) => x !== a))); }));
}
function busy(on) { $('open').disabled = $('check').disabled = on; if (on) { $('say').textContent = 'Looking for your music…'; $('pick').hidden = true; } }

$('open').onclick = async () => {
  busy(true); const f = await find();
  if (f.hit) { $('say').textContent = 'Found it. Opening…'; location.href = f.hit.address; setTimeout(() => busy(false), 3000); return; }
  const { results } = await f.finish(); last = results; draw(); busy(false);
  $('say').textContent = 'Nothing answered by itself. Pick one to try:';
  $('pick').replaceChildren(...load().map((a) => item(a, label(a), 'Open', () => { location.href = a; }))); $('pick').hidden = false;
};
$('check').onclick = async () => {
  busy(true); const t = performance.now(), f = await find(), took = Math.round(performance.now() - t), { results, after } = await f.finish();
  last = results; draw(); busy(false);
  $('say').textContent = f.hit ? `Would open the ${kind(f.hit.address)} address, after ${took} ms.` : 'Nothing answered by itself.';
  // no addresses in the copied text, so it is safe to paste into a chat
  $('copy').onclick = () => navigator.clipboard.writeText([`permission ${f.before} > ${after}`, f.hit ? `opens ${kind(f.hit.address)} after ${took} ms` : 'opens nothing',
    ...results.map((r) => `${kind(r.address)} (${new URL(r.address).protocol.slice(0, -1)}): ${r.note}, ${r.ms} ms`), navigator.userAgent].join('\n')).then(() => { $('copy').textContent = 'Copied'; });
  $('copy').textContent = 'Copy result'; $('copy').hidden = false;
};
$('add').onsubmit = (e) => { e.preventDefault(); const a = clean($('addr').value); if (!a) { $('say').textContent = 'That does not look like an address.'; return; } save([...load(), a]); $('addr').value = ''; };

// Pairing link: #a=<address>,<address>. The part after # never reaches the website. It asks first, because a link could come from anyone.
const m = /^#a=(.+)$/.exec(location.hash);
if (m) {
  history.replaceState(null, '', location.pathname);
  let l = []; try { l = decodeURIComponent(m[1]).split(',').map(clean).filter(Boolean).slice(0, 8); } catch {}
  if (l.length && confirm('Use these addresses for your music?\n\n' + l.join('\n') + '\n\nOnly say yes if this link came from your own TurboMusic.')) save(l);
}
draw();
