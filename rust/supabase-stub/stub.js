'use strict';

// Stub mínimo do PostgREST para exercitar o SupabaseStore do servidor Rust
// em localhost, sem credenciais reais. Só cobre o subconjunto de query que o
// app usa: select (com embeddings de posts), eq/in/gte, order, limit e os
// verbos GET/POST/PATCH/DELETE.
const http = require('node:http');
const { randomUUID } = require('node:crypto');

const nowIso = () => new Date().toISOString();

const tables = {
  users: [],
  machines: [],
  bookings: [],
  student_visits: [],
  visit_requests: [],
  posts: [],
  post_likes: [],
  post_comments: [],
  post_shares: []
};

// Caminhos de objeto apagados do bucket, na ordem em que chegaram.
const deletedObjects = [];

const defaults = {
  users: () => ({ status: 'active', rm: '', bio: '', github: '', created_at: nowIso() }),
  machines: () => ({ created_at: nowIso() }),
  bookings: () => ({ done_at: null, created_at: nowIso() }),
  student_visits: () => ({ created_at: nowIso() }),
  visit_requests: () => ({ status: 'pending', seen: false, decided_at: null, created_at: nowIso() }),
  posts: () => ({ coauthor_id: null, created_at: nowIso(), updated_at: nowIso() }),
  post_likes: () => ({ created_at: nowIso() }),
  post_comments: () => ({ created_at: nowIso() }),
  post_shares: () => ({ created_at: nowIso() })
};

function matches(row, column, value) {
  if (value.startsWith('eq.')) return String(row[column]) === value.slice(3);
  if (value.startsWith('gte.')) return String(row[column]) >= value.slice(4);
  if (value.startsWith('lte.')) return String(row[column]) <= value.slice(4);
  if (value.startsWith('in.(') && value.endsWith(')')) {
    const list = value.slice(4, -1).split(',');
    return list.includes(String(row[column]));
  }
  return true;
}

function filterRows(rows, params) {
  return rows.filter((row) => {
    for (const [column, value] of params) {
      if (['select', 'order', 'limit', 'offset'].includes(column)) continue;
      if (!matches(row, column, value)) return false;
    }
    return true;
  });
}

function sortRows(rows, order) {
  if (!order) return rows;
  const keys = order.split(',').map((part) => {
    const [column, direction] = part.split('.');
    return { column, desc: direction === 'desc' };
  });
  return rows.slice().sort((a, b) => {
    for (const { column, desc } of keys) {
      const left = String(a[column] ?? '');
      const right = String(b[column] ?? '');
      if (left !== right) return desc ? right.localeCompare(left) : left.localeCompare(right);
    }
    return 0;
  });
}

function shapePosts(rows, select) {
  if (!select.includes('post_likes(')) return rows;
  return rows.map((row) => ({
    ...row,
    post_likes: tables.post_likes
      .filter((like) => like.post_id === row.id)
      .map((like) => ({ user_id: like.user_id })),
    post_comments: tables.post_comments
      .filter((comment) => comment.post_id === row.id)
      .map((comment) => ({
        id: comment.id,
        post_id: comment.post_id,
        user_id: comment.user_id,
        body: comment.body,
        created_at: comment.created_at
      })),
    post_shares: tables.post_shares
      .filter((share) => share.post_id === row.id)
      .map((share) => ({ user_id: share.user_id }))
  }));
}

function readBody(req) {
  return new Promise((resolve, reject) => {
    let raw = '';
    req.on('data', (chunk) => (raw += chunk));
    req.on('end', () => {
      try {
        resolve(raw ? JSON.parse(raw) : null);
      } catch (error) {
        reject(error);
      }
    });
    req.on('error', reject);
  });
}

function makeRow(table, input) {
  const row = { ...(defaults[table] ? defaults[table]() : {}), ...input };
  if (!row.id) row.id = randomUUID();
  return row;
}

async function handle(req, res) {
  const url = new URL(req.url, 'http://localhost');
  const table = url.pathname.replace(/^\/rest\/v1\//, '');
  // Storage: o app só usa DELETE de objeto (imagens de post recusado).
  if (url.pathname.startsWith('/storage/v1/object/')) {
    if (req.method === 'DELETE') {
      deletedObjects.push(url.pathname.replace('/storage/v1/object/', ''));
    }
    return send(res, 200, { message: 'ok' });
  }
  if (!tables[table]) {
    res.writeHead(404, { 'content-type': 'application/json' });
    return res.end(JSON.stringify({ message: `tabela ${table} nao existe`, code: '42P01' }));
  }
  const params = [...url.searchParams.entries()];
  const select = url.searchParams.get('select') || '*';
  const order = url.searchParams.get('order');
  const limit = Number(url.searchParams.get('limit')) || 0;
  const body = await readBody(req);
  let rows = [];

  if (req.method === 'GET') {
    rows = sortRows(filterRows(tables[table], params), order);
    if (limit) rows = rows.slice(0, limit);
    rows = shapePosts(rows, select);
    return send(res, 200, rows);
  }
  if (req.method === 'POST') {
    const input = Array.isArray(body) ? body : [body];
    rows = input.map((item) => makeRow(table, item));
    tables[table].push(...rows);
    return send(res, 201, shapePosts(rows, select));
  }
  if (req.method === 'PATCH') {
    rows = filterRows(tables[table], params);
    for (const row of rows) {
      Object.assign(row, body);
      if (table === 'posts') row.updated_at = nowIso();
    }
    return send(res, 200, shapePosts(rows, select));
  }
  if (req.method === 'DELETE') {
    const remove = new Set(filterRows(tables[table], params).map((row) => row.id));
    tables[table] = tables[table].filter((row) => !remove.has(row.id));
    return send(res, 200, []);
  }
  send(res, 405, { message: 'metodo nao suportado' });
}

function send(res, status, payload) {
  const text = JSON.stringify(payload);
  res.writeHead(status, { 'content-type': 'application/json' });
  res.end(text);
}

function start() {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      handle(req, res).catch((error) => {
        res.writeHead(500, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ message: error.message, code: '' }));
      });
    });
    server.listen(0, '127.0.0.1', () => resolve({ server, port: server.address().port }));
  });
}

module.exports = { start, tables, deletedObjects };

if (require.main === module) {
  start().then(({ port }) => console.log(`stub postgrest em http://127.0.0.1:${port}/rest/v1`));
}
