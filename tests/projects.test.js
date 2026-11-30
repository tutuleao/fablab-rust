'use strict';

// Aba Projetos: cadastro de aluno com aprovação, posts com moderação,
// curtidas, comentários, compartilhamento, autoria compartilhada e upload.
//
// Execute com: node --test tests/

const test = require('node:test');
const assert = require('node:assert/strict');
const http = require('node:http');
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

function startApp(env = {}) {
  return freePort().then(async (port) => {
    const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'fablab-projects-'));
    const base = `http://127.0.0.1:${port}`;
    const child = spawn(process.execPath, ['server.js'], {
      cwd: ROOT,
      env: {
        ...process.env,
        PORT: String(port),
        SESSION_SECRET: 'teste-projetos',
        DEVICE_TOKEN: 'token-teste',
        FABLAB_DATA_DIR: dataDir,
        SUPABASE_URL: '',
        SUPABASE_SERVICE_ROLE_KEY: '',
        SUPABASE_STORAGE_URL: '',
        SUPABASE_STORAGE_KEY: '',
        SUPABASE_STORAGE_BUCKET: '',
        ...env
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

    await waitForServer(base);
    return {
      base,
      child,
      output: () => output,
      stop() {
        child.kill();
        fs.rmSync(dataDir, { recursive: true, force: true });
      }
    };
  });
}

async function login(base, username, password) {
  const response = await request(base, '/api/login', {
    method: 'POST',
    body: { username, password }
  });
  assert.equal(response.status, 200, `login de ${username}: ${response.text}`);
  return response;
}

test('aba Projetos: alunos, moderação e ações sociais', async (t) => {
  const app = await startApp();
  t.after(() => app.stop());
  const { base } = app;

  /* --------------------------- Cadastro de aluno --------------------------- */

  const register = await request(base, '/api/students/register', {
    method: 'POST',
    body: {
      name: 'Ana Silva',
      username: 'ana.silva',
      rm: '12345',
      password: 'senha123',
      bio: 'Gosto de robótica.',
      github: 'anasilva'
    }
  });
  assert.equal(register.status, 201, register.text);
  assert.equal(register.data.pending, true);

  const pendingLogin = await request(base, '/api/login', {
    method: 'POST',
    body: { username: 'ana.silva', password: 'senha123' }
  });
  assert.equal(pendingLogin.status, 403);
  assert.match(pendingLogin.data.error, /aprova/i);

  const dupe = await request(base, '/api/students/register', {
    method: 'POST',
    body: { name: 'Ana Silva', username: 'ana.silva', rm: '12345', password: 'senha123' }
  });
  assert.equal(dupe.status, 409, dupe.text);

  const weak = await request(base, '/api/students/register', {
    method: 'POST',
    body: { name: 'Bia', username: 'bia', rm: '123', password: '123' }
  });
  assert.equal(weak.status, 400);

  const admin = await login(base, 'admin', 'admin123');

  const pending = await request(base, '/api/admin/students?status=pending', {
    cookie: admin.cookie
  });
  assert.equal(pending.status, 200);
  const ana = pending.data.students.find((student) => student.username === 'ana.silva');
  assert.ok(ana, 'aluno pendente deve aparecer para o admin');
  assert.equal(ana.role, 'student');
  assert.equal(ana.rm, '12345');

  const approve = await request(base, `/api/admin/students/${ana.id}/approve`, {
    method: 'POST',
    cookie: admin.cookie
  });
  assert.equal(approve.status, 200);
  assert.equal(approve.data.student.status, 'active');

  const student = await login(base, 'ana.silva', 'senha123');
  assert.equal(student.data.redirect, '/projetos');
  assert.equal(student.data.user.role, 'student');

  /* -------------------------- Aluno não agenda ---------------------------- */

  const config = await request(base, '/api/config', { cookie: student.cookie });
  const week = config.data.weeks[0].start;
  const booking = await request(base, `/api/bookings?week=${week}`, {
    cookie: student.cookie
  });
  assert.equal(booking.status, 403, booking.text);

  /* ----------------------------- Moderação -------------------------------- */

  const teacher = await login(base, 'professor', 'fablab123');

  const studentPost = await request(base, '/api/posts', {
    method: 'POST',
    cookie: student.cookie,
    body: { title: 'Robô de sucata', body: 'Feito com material reciclado.' }
  });
  assert.equal(studentPost.status, 201, studentPost.text);
  assert.equal(studentPost.data.post.status, 'pending');
  assert.equal(studentPost.data.post.mine, true);
  const studentPostId = studentPost.data.post.id;

  const teacherFeedBefore = await request(base, '/api/posts', { cookie: teacher.cookie });
  assert.equal(
    teacherFeedBefore.data.posts.some((post) => post.id === studentPostId),
    false,
    'post pendente não aparece para o professor'
  );

  const studentFeed = await request(base, '/api/posts', { cookie: student.cookie });
  const ownPending = studentFeed.data.posts.find((post) => post.id === studentPostId);
  assert.ok(ownPending, 'aluno vê o próprio post pendente');
  assert.equal(ownPending.status, 'pending');

  const adminPending = await request(base, '/api/admin/posts?status=pending', {
    cookie: admin.cookie
  });
  assert.equal(
    adminPending.data.posts.some((post) => post.id === studentPostId),
    true
  );

  const publish = await request(base, `/api/admin/posts/${studentPostId}/approve`, {
    method: 'POST',
    cookie: admin.cookie
  });
  assert.equal(publish.status, 200);
  assert.equal(publish.data.post.status, 'published');

  const teacherFeedAfter = await request(base, '/api/posts', { cookie: teacher.cookie });
  assert.equal(
    teacherFeedAfter.data.posts.some((post) => post.id === studentPostId),
    true,
    'post aprovado aparece no feed'
  );

  const secondPost = await request(base, '/api/posts', {
    method: 'POST',
    cookie: student.cookie,
    body: { title: 'Projeto recusado', body: 'Teste de recusa.' }
  });
  const reject = await request(base, `/api/admin/posts/${secondPost.data.post.id}/reject`, {
    method: 'POST',
    cookie: admin.cookie
  });
  assert.equal(reject.status, 200);
  assert.equal(reject.data.post.status, 'rejected');

  const studentFeedRejected = await request(base, '/api/posts', { cookie: student.cookie });
  assert.equal(
    studentFeedRejected.data.posts.find((post) => post.id === secondPost.data.post.id).status,
    'rejected'
  );

  /* -------------------- Professor publica sem aprovação -------------------- */

  const teacherPost = await request(base, '/api/posts', {
    method: 'POST',
    cookie: teacher.cookie,
    body: { title: 'Braço robótico', body: 'Projeto da turma do 9º ano.' }
  });
  assert.equal(teacherPost.status, 201, teacherPost.text);
  assert.equal(teacherPost.data.post.status, 'published');
  assert.equal(teacherPost.data.post.author.teacher, true);
  const teacherPostId = teacherPost.data.post.id;

  /* ----------------------------- Curtir ----------------------------------- */

  const like1 = await request(base, `/api/posts/${teacherPostId}/like`, {
    method: 'POST',
    cookie: student.cookie
  });
  assert.deepEqual(like1.data, { liked: true, count: 1 });

  const like2 = await request(base, `/api/posts/${teacherPostId}/like`, {
    method: 'POST',
    cookie: student.cookie
  });
  assert.deepEqual(like2.data, { liked: false, count: 0 });

  await request(base, `/api/posts/${teacherPostId}/like`, {
    method: 'POST',
    cookie: student.cookie
  });
  const teacherFeedLiked = await request(base, '/api/posts', { cookie: teacher.cookie });
  const likedPost = teacherFeedLiked.data.posts.find((post) => post.id === teacherPostId);
  assert.equal(likedPost.likeCount, 1);
  assert.equal(likedPost.likedByMe, false);

  /* ---------------------------- Comentar ---------------------------------- */

  const comment = await request(base, `/api/posts/${teacherPostId}/comments`, {
    method: 'POST',
    cookie: student.cookie,
    body: { body: 'Ficou incrível!' }
  });
  assert.equal(comment.status, 201, comment.text);
  assert.equal(comment.data.comment.body, 'Ficou incrível!');
  assert.equal(comment.data.comment.author.username, 'ana.silva');

  const emptyComment = await request(base, `/api/posts/${teacherPostId}/comments`, {
    method: 'POST',
    cookie: student.cookie,
    body: { body: '   ' }
  });
  assert.equal(emptyComment.status, 400);

  const teacherFeedComment = await request(base, '/api/posts', { cookie: teacher.cookie });
  const commented = teacherFeedComment.data.posts.find((post) => post.id === teacherPostId);
  assert.equal(commented.commentCount, 1);
  assert.equal(commented.comments[0].author.name, 'Ana Silva');

  /* ------------------------- Compartilhar (link) -------------------------- */

  const share = await request(base, `/api/posts/${teacherPostId}/share`, {
    method: 'POST',
    cookie: student.cookie
  });
  assert.equal(share.status, 200);
  assert.equal(share.data.count, 1);
  assert.match(share.data.url, new RegExp(`/projetos#post-${teacherPostId}$`));

  /* ----------------------- Autoria compartilhada -------------------------- */

  const studentTries = await request(base, `/api/posts/${teacherPostId}/coauthor`, {
    method: 'POST',
    cookie: student.cookie,
    body: { username: 'ana.silva' }
  });
  assert.equal(studentTries.status, 403);

  const setCoauthor = await request(base, `/api/posts/${teacherPostId}/coauthor`, {
    method: 'POST',
    cookie: teacher.cookie,
    body: { username: '@ana.silva' }
  });
  assert.equal(setCoauthor.status, 200, setCoauthor.text);
  assert.equal(setCoauthor.data.post.coauthor.username, 'ana.silva');
  assert.equal(setCoauthor.data.post.coauthor.student, true);

  const studentFeedCoauthor = await request(base, '/api/posts', { cookie: student.cookie });
  assert.equal(
    studentFeedCoauthor.data.posts.find((post) => post.id === teacherPostId).mine,
    true,
    'aluno coautor aparece como dono do projeto'
  );

  const unknownCoauthor = await request(base, `/api/posts/${teacherPostId}/coauthor`, {
    method: 'POST',
    cookie: teacher.cookie,
    body: { username: 'nao.existe' }
  });
  assert.equal(unknownCoauthor.status, 404);

  const clearCoauthor = await request(base, `/api/posts/${teacherPostId}/coauthor`, {
    method: 'DELETE',
    cookie: teacher.cookie
  });
  assert.equal(clearCoauthor.status, 200);
  assert.equal(clearCoauthor.data.post.coauthor, null);

  /* ------------------------------ Excluir --------------------------------- */

  const studentDelete = await request(base, `/api/posts/${teacherPostId}`, {
    method: 'DELETE',
    cookie: student.cookie
  });
  assert.equal(studentDelete.status, 403);

  const teacherDelete = await request(base, `/api/posts/${teacherPostId}`, {
    method: 'DELETE',
    cookie: teacher.cookie
  });
  assert.equal(teacherDelete.status, 200);

  const afterDelete = await request(base, '/api/posts', { cookie: teacher.cookie });
  assert.equal(
    afterDelete.data.posts.some((post) => post.id === teacherPostId),
    false
  );

  /* --------------------------- Rejeitar aluno ----------------------------- */

  const rejected = await request(base, '/api/students/register', {
    method: 'POST',
    body: { name: 'Bia Souza', username: 'bia.souza', rm: '67890', password: 'senha123' }
  });
  assert.equal(rejected.status, 201);
  const bia = (await request(base, '/api/admin/students?status=pending', {
    cookie: admin.cookie
  })).data.students.find((student) => student.username === 'bia.souza');
  await request(base, `/api/admin/students/${bia.id}/reject`, {
    method: 'POST',
    cookie: admin.cookie
  });

  const biaLogin = await request(base, '/api/login', {
    method: 'POST',
    body: { username: 'bia.souza', password: 'senha123' }
  });
  assert.equal(biaLogin.status, 403);
  assert.match(biaLogin.data.error, /não foi aprovado|aprovado/i);
});

test('upload de imagens: validação, configuração e Supabase Storage', async (t) => {
  // Supabase Storage falso, para testar o envio sem projeto real.
  const uploaded = [];
  const storage = http.createServer((req, res) => {
    uploaded.push({ url: req.url, method: req.method, type: req.headers['content-type'] });
    req.resume();
    req.on('end', () => {
      res.setHeader('Content-Type', 'application/json');
      res.end(JSON.stringify({ Key: 'ok' }));
    });
  });
  await new Promise((resolve) => storage.listen(0, '127.0.0.1', resolve));
  const storageBase = `http://127.0.0.1:${storage.address().port}/storage/v1`;
  t.after(() => storage.close());

  const pngPixel =
    'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

  /* ---------------------- Sem storage configurado ------------------------ */

  const withoutKey = await startApp();
  t.after(() => withoutKey.stop());

  const teacher = await login(withoutKey.base, 'professor', 'fablab123');

  const invalid = await request(withoutKey.base, '/api/upload/image', {
    method: 'POST',
    cookie: teacher.cookie,
    body: { image: 'nao-e-uma-imagem' }
  });
  assert.equal(invalid.status, 400);

  const tooBig = await request(withoutKey.base, '/api/upload/image', {
    method: 'POST',
    cookie: teacher.cookie,
    body: { image: `data:image/jpeg;base64,${Buffer.alloc(3 * 1024 * 1024 + 1).toString('base64')}` }
  });
  assert.equal(tooBig.status, 413);

  const noKey = await request(withoutKey.base, '/api/upload/image', {
    method: 'POST',
    cookie: teacher.cookie,
    body: { image: pngPixel }
  });
  assert.equal(noKey.status, 503);
  assert.match(noKey.data.error, /SUPABASE_URL/);

  const anonymous = await request(withoutKey.base, '/api/upload/image', {
    method: 'POST',
    body: { image: pngPixel }
  });
  assert.equal(anonymous.status, 401);

  /* ------------------------ Com storage falso ---------------------------- */

  const withKey = await startApp({
    SUPABASE_STORAGE_URL: storageBase,
    SUPABASE_STORAGE_KEY: 'chave-teste'
  });
  t.after(() => withKey.stop());

  const teacher2 = await login(withKey.base, 'professor', 'fablab123');
  const result = await request(withKey.base, '/api/upload/image', {
    method: 'POST',
    cookie: teacher2.cookie,
    body: { image: pngPixel }
  });
  assert.equal(result.status, 200, result.text);
  assert.match(result.data.url, /\/storage\/v1\/object\/public\/projects\/[^/]+\/[^/]+\.png$/);
  assert.equal(result.data.displayUrl, result.data.url);
  assert.equal(uploaded.length, 1);
  assert.equal(uploaded[0].method, 'POST');
  assert.equal(uploaded[0].type, 'image/png');
});


test('post de aluno exige imagem https válida', async (t) => {
  const app = await startApp();
  t.after(() => app.stop());

  const teacher = await login(app.base, 'professor', 'fablab123');

  const noBody = await request(app.base, '/api/posts', {
    method: 'POST',
    cookie: teacher.cookie,
    body: { title: 'Só título' }
  });
  assert.equal(noBody.status, 400);

  const httpImage = await request(app.base, '/api/posts', {
    method: 'POST',
    cookie: teacher.cookie,
    body: { title: 'Com imagem', body: 'Teste', imageUrl: 'http://exemplo.com/foto.jpg' }
  });
  assert.equal(httpImage.status, 400);
  assert.match(httpImage.data.error, /https/i);
});

test('post aceita até 5 imagens', async (t) => {
  const app = await startApp();
  t.after(() => app.stop());

  const teacher = await login(app.base, 'professor', 'fablab123');
  const images = (count) =>
    Array.from({ length: count }, (_, index) => `https://exemplo.com/foto-${index}.jpg`);

  const five = await request(app.base, '/api/posts', {
    method: 'POST',
    cookie: teacher.cookie,
    body: { title: 'Cinco fotos', body: 'Teste', images: images(5) }
  });
  assert.equal(five.status, 201, five.text);
  assert.deepEqual(five.data.post.images, images(5));
  assert.equal(five.data.post.imageUrl, images(5)[0]);

  const six = await request(app.base, '/api/posts', {
    method: 'POST',
    cookie: teacher.cookie,
    body: { title: 'Seis fotos', body: 'Teste', images: images(6) }
  });
  assert.equal(six.status, 400);
  assert.match(six.data.error, /5 imagens/);
});
