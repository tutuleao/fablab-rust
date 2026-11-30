'use strict';

// Imprime os cookies de sessão (para os casos do app record) dos usuários
// fixos de rust/app-cases/fixtures/db.json.
// Uso: SESSION_SECRET=dev-port-secret node rust/app-cases/make-cookies.js
const crypto = require('crypto');
const fs = require('fs');
const path = require('path');

const secret = process.env.SESSION_SECRET;
if (!secret) throw new Error('defina SESSION_SECRET');

const db = JSON.parse(fs.readFileSync(path.join(__dirname, 'fixtures', 'db.json'), 'utf8'));
const farFuture = 4102444800000; // 2100-01-01T00:00:00Z, para o caso não expirar

for (const user of db.users) {
  const pv = crypto
    .createHmac('sha256', secret)
    .update(String(user.passwordHash || ''))
    .digest('base64url')
    .slice(0, 16);
  const payload = { uid: user.id, role: user.role, pv, exp: farFuture };
  const body = Buffer.from(JSON.stringify(payload), 'utf8').toString('base64url');
  const signature = crypto.createHmac('sha256', secret).update(body).digest('base64url');
  console.log(`${user.username}\t${encodeURIComponent(`${body}.${signature}`)}`);
}
