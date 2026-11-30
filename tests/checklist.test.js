'use strict';

// Checklist do administrador: reserva feita no site aparece como pendente e
// sai da lista quando marcada como "Certinho".
//
// Execute com: node --test tests/

const test = require('node:test');
const assert = require('node:assert/strict');
const net = require('node:net');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');

const ROOT = path.join(__dirname, '..');

function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const port = server.address().port;
      server.close(() => resolve(port));
    });
  });
}

async function waitForServer(base, timeoutMs = 15000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const response = await fetch(`${base}/api/health`);
      if (response.ok) return;
    } catch {
      // servidor ainda subindo
    }
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
  throw new Error('O servidor do Fab Lab não iniciou a tempo.');
}

async function request(base, pathname, options = {}) {
  const headers = { Accept: 'application/json', ...(options.headers || {}) };
  if (options.cookie) headers.Cookie = options.cookie;

  let body;
  if (options.body !== undefined) {
    headers['Content-Type'] = 'application/json';
    body = JSON.stringify(options.body);
  }

  const response = await fetch(`${base}${pathname}`, {
    method: options.method || 'GET',
    headers,
    body
  });

  const text = await response.text();
  let data = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {
    data = null;
  }

  return {
    status: response.status,
    data,
    text,
    cookie: (response.headers.get('set-cookie') || '').split(';')[0]
  };
}

function pickDays(config) {
  const days = [];
  for (const week of config.weeks) {
    for (const day of week.days) {
      if (day.past || day.date <= config.today) continue;
      const slots = (config.availability[day.key] || {}).slots || [];
      if (slots.length) days.push({ ...day, slots });
    }
  }
  return days;
}

test('checklist de agendamentos', async (t) => {
  const appPort = await freePort();
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'fablab-checklist-'));
  const base = `http://127.0.0.1:${appPort}`;

  const child = spawn(process.execPath, ['server.js'], {
    cwd: ROOT,
    env: {
      ...process.env,
      PORT: String(appPort),
      SESSION_SECRET: 'teste-checklist',
      DEVICE_TOKEN: 'token-teste',
      FABLAB_DATA_DIR: dataDir,
      SUPABASE_URL: '',
      SUPABASE_SERVICE_ROLE_KEY: ''
    },
    stdio: ['ignore', 'pipe', 'pipe']
  });

  let output = '';
  child.stdout.on('data', (chunk) => {
    output += chunk.toString();
  });
  child.stderr.on('data', (chunk) => {
    output += chunk.toString();
  });

  t.after(() => {
    child.kill();
    fs.rmSync(dataDir, { recursive: true, force: true });
  });

  try {
    await waitForServer(base);
  } catch (error) {
    throw new Error(`${error.message}\nSaída do servidor:\n${output}`);
  }

  const adminLogin = await request(base, '/api/login', {
    method: 'POST',
    body: { username: 'admin', password: 'admin123' }
  });
  assert.equal(adminLogin.status, 200);
  const adminCookie = adminLogin.cookie;

  const professorLogin = await request(base, '/api/login', {
    method: 'POST',
    body: { username: 'professor', password: 'fablab123' }
  });
  assert.equal(professorLogin.status, 200);
  const professorCookie = professorLogin.cookie;

  const config = await request(base, '/api/config', { cookie: professorCookie });
  assert.equal(config.status, 200);
  const day = pickDays(config.data)[0];
  assert.ok(day, 'a agenda precisa ter pelo menos um dia futuro');

  const created = await request(base, '/api/bookings', {
    method: 'POST',
    cookie: professorCookie,
    body: {
      date: day.date,
      room: '6A',
      slots: [{ start: day.slots[0].start }],
      purpose: 'Aula de robótica',
      students: 10
    }
  });
  assert.equal(created.status, 201, JSON.stringify(created.data));
  assert.equal(created.data.booking.doneAt, null, 'reserva nova nasce pendente');

  const listing = await request(base, '/api/admin/bookings', { cookie: adminCookie });
  assert.equal(listing.status, 200);
  const pending = listing.data.bookings.find((booking) => booking.id === created.data.booking.id);
  assert.ok(pending, 'a reserva deve aparecer para o administrador');
  assert.equal(pending.doneAt, null);

  // Só o administrador confere.
  const forbidden = await request(
    base,
    `/api/admin/bookings/${encodeURIComponent(created.data.booking.id)}/done`,
    { method: 'POST', cookie: professorCookie }
  );
  assert.equal(forbidden.status, 403);

  const missing = await request(base, '/api/admin/bookings/nao-existe/done', {
    method: 'POST',
    cookie: adminCookie
  });
  assert.equal(missing.status, 404);

  const done = await request(
    base,
    `/api/admin/bookings/${encodeURIComponent(created.data.booking.id)}/done`,
    { method: 'POST', cookie: adminCookie }
  );
  assert.equal(done.status, 200, JSON.stringify(done.data));
  assert.ok(done.data.booking.doneAt, 'o checklist deve gravar a data de conferência');

  const afterDone = await request(base, '/api/admin/bookings', { cookie: adminCookie });
  const checked = afterDone.data.bookings.find(
    (booking) => booking.id === created.data.booking.id
  );
  assert.ok(checked.doneAt, 'a reserva conferida não é mais pendente');

  // Conferir não cancela: o horário continua ocupado para os professores.
  const agenda = await request(
    base,
    `/api/bookings?week=${encodeURIComponent(day.weekStart)}`,
    { cookie: professorCookie }
  );
  assert.equal(agenda.status, 200);
  assert.ok(
    agenda.data.bookings.some((booking) => booking.id === created.data.booking.id),
    'marcar Certinho não libera o horário'
  );
});
