'use strict';

// Teste de fumaça do backend Supabase do servidor Rust contra o stub local.
// Exercita login, seed, agenda, visitas, alunos, projetos e senha pelo HTTP,
// ou seja, o mesmo caminho que o frontend usa. Roda em localhost apenas.
const { spawn } = require('node:child_process');
const net = require('node:net');
const path = require('node:path');
const stub = require('./stub');

const EXE = path.resolve(__dirname, '..', 'app', 'target', 'debug', 'server.exe');
const DEVICE = 'device-token-rust';
let passed = 0;
let failed = 0;

function check(name, condition, detail = '') {
  if (condition) {
    passed += 1;
    console.log('PASS ', name);
  } else {
    failed += 1;
    console.log('FAIL ', name, detail);
  }
}

function freePort() {
  return new Promise((resolve) => {
    const server = net.createServer();
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

function saoPauloNow() {
  return new Intl.DateTimeFormat('pt-BR', {
    timeZone: 'America/Sao_Paulo',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false
  }).format(new Date());
}

async function main() {
  const stubServer = await stub.start();
  const port = await freePort();
  const base = `http://127.0.0.1:${port}`;
  const app = spawn(EXE, [], {
    cwd: path.resolve(__dirname, '..'),
    env: {
      ...process.env,
      PORT: String(port),
      DEVICE_TOKEN: DEVICE,
      SESSION_SECRET: 'stub-secret',
      SUPABASE_URL: `http://127.0.0.1:${stubServer.port}`,
      SUPABASE_SERVICE_ROLE_KEY: 'chave-stub',
      SUPABASE_STORAGE_URL: '',
      SUPABASE_STORAGE_KEY: ''
    },
    stdio: ['ignore', 'pipe', 'pipe']
  });
  let output = '';
  app.stdout.on('data', (chunk) => (output += chunk));
  app.stderr.on('data', (chunk) => (output += chunk));

  let ready = false;
  for (let attempt = 0; attempt < 100; attempt += 1) {
    try {
      const response = await fetch(`${base}/api/health`);
      if (response.ok) {
        ready = true;
        break;
      }
    } catch {
      // ainda subindo
    }
    await new Promise((resolve) => setTimeout(resolve, 150));
  }
  if (!ready) {
    console.error(output);
    throw new Error('servidor rust nao subiu');
  }

  async function call(method, route, { body, cookie, device } = {}) {
    const headers = {};
    if (body !== undefined) headers['content-type'] = 'application/json';
    if (cookie) headers.cookie = cookie;
    if (device) headers['x-device-token'] = device;
    const response = await fetch(base + route, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(15000)
    });
    const text = await response.text();
    let json = null;
    try {
      json = JSON.parse(text);
    } catch {
      // resposta sem JSON
    }
    const setCookie = response.headers.get('set-cookie');
    return {
      status: response.status,
      json,
      text,
      cookie: setCookie ? setCookie.split(';')[0] : cookie
    };
  }

  try {
    const health = await call('GET', '/api/health?deep=1');
    check('health responde ok', health.status === 200 && health.json.ok === true);
    check('health usa modo supabase', health.json.mode === 'supabase', health.text);
    check('health deep lê visit_requests', health.json.checks.visitRequests === 'ok (0)', health.text);

    const anonSession = await call('GET', '/api/session');
    check('sessão anônima é nula', anonSession.json.user === null);

    const adminLogin = await call('POST', '/api/admin/login', {
      body: { username: 'admin', password: 'admin123' }
    });
    check('admin entra', adminLogin.status === 200 && adminLogin.json.user.username === 'admin');
    check('login define cookie fablab_session', adminLogin.cookie.startsWith('fablab_session='));
    const admin = adminLogin.cookie;

    const config = await call('GET', '/api/config', { cookie: admin });
    check('config carrega', config.status === 200 && Array.isArray(config.json.weeks));
    check('seed criou as 5 máquinas', config.json.machines.length === 5, config.text);
    check('máquina tem id e createdAt', Boolean(config.json.machines[0].id && config.json.machines[0].createdAt));

    const newMachine = await call('POST', '/api/admin/machines', {
      cookie: admin,
      body: { name: 'Laser de teste' }
    });
    check('admin cria máquina', newMachine.status === 201 && newMachine.json.machine.name === 'Laser de teste');
    const machines = await call('GET', '/api/admin/machines', { cookie: admin });
    check('máquina criada aparece na lista', machines.json.machines.some((item) => item.name === 'Laser de teste'));

    const register = await call('POST', '/api/students/register', {
      body: {
        name: 'Aluno Stub',
        username: 'aluno.stub',
        rm: 'RM123',
        password: 'senha123',
        bio: 'Teste',
        github: 'aluno'
      }
    });
    check('aluno se cadastra', register.status === 201 && register.json.pending === true, register.text);

    const pendingLogin = await call('POST', '/api/login', {
      body: { username: 'aluno.stub', password: 'senha123' }
    });
    check('login bloqueado enquanto pendente', pendingLogin.status === 403, pendingLogin.text);

    const pendingStudents = await call('GET', '/api/admin/students?status=pending', { cookie: admin });
    const student = (pendingStudents.json.students || []).find((item) => item.username === 'aluno.stub');
    check('aluno pendente aparece para o admin', Boolean(student) && student.status === 'pending');

    const approve = await call('POST', `/api/admin/students/${student.id}/approve`, { cookie: admin });
    check('admin aprova o aluno', approve.status === 200 && approve.json.student.status === 'active');

    const studentLogin = await call('POST', '/api/login', {
      body: { username: 'aluno.stub', password: 'senha123' }
    });
    check('aluno aprovado entra', studentLogin.status === 200 && studentLogin.json.redirect === '/projetos');
    const studentCookie = studentLogin.cookie;

    const post = await call('POST', '/api/posts', {
      cookie: studentCookie,
      body: { title: 'Projeto Stub', body: 'Feito no teste', images: [] }
    });
    check('aluno cria projeto pendente', post.status === 201 && post.json.post.status === 'pending', post.text);
    check('projeto não tem curtidas ainda', post.json.post.likeCount === 0);
    const postId = post.json.post.id;

    const adminPending = await call('GET', '/api/admin/posts?status=pending', { cookie: admin });
    check('projeto aparece na moderação', (adminPending.json.posts || []).some((item) => item.id === postId));

    const published = await call('POST', `/api/admin/posts/${postId}/approve`, { cookie: admin });
    check('admin publica o projeto', published.status === 200 && published.json.post.status === 'published');

    const like = await call('POST', `/api/posts/${postId}/like`, { cookie: studentCookie });
    check('curtida funciona', like.status === 200 && like.json.liked === true && like.json.count === 1, like.text);

    const comment = await call('POST', `/api/posts/${postId}/comments`, {
      cookie: studentCookie,
      body: { body: 'Comentário do stub' }
    });
    check('comentário é criado', comment.status === 201 && comment.json.comment.body === 'Comentário do stub', comment.text);
    check('comentário traz autor', comment.json.comment.author.username === 'aluno.stub');

    const share = await call('POST', `/api/posts/${postId}/share`, { cookie: studentCookie });
    check('compartilhamento conta', share.status === 200 && share.json.count === 1, share.text);
    check('link do post usa o host', String(share.json.url).includes(`/projetos#post-${postId}`));

    const feed = await call('GET', '/api/posts', { cookie: studentCookie });
    const feedPost = (feed.json.posts || []).find((item) => item.id === postId);
    check('feed traz curtida, comentário e share', feedPost && feedPost.likeCount === 1 && feedPost.commentCount === 1 && feedPost.shareCount === 1);
    check('feed marca likedByMe', feedPost && feedPost.likedByMe === true);
    check('feed traz o comentário', feedPost && feedPost.comments[0].author.username === 'aluno.stub');

    const users = await call('GET', '/api/admin/users', { cookie: admin });
    check('lista de usuários inclui o aluno', (users.json.users || []).some((item) => item.username === 'aluno.stub' && item.createdAt));

    // Agenda: escolhe um dia futuro da primeira semana com bloco válido.
    const weeks = config.json.weeks;
    let chosen = null;
    for (const week of weeks) {
      for (const day of week.days) {
        if (day.past) continue;
        const slots = config.json.availability[day.key].slots;
        const now = saoPauloNow();
        const usable = day.date === config.json.today ? slots.filter((slot) => slot.start > now) : slots;
        if (usable.length) {
          chosen = { week, day, slot: usable[0] };
          break;
        }
      }
      if (chosen) break;
    }
    check('agenda tem um bloco futuro', Boolean(chosen));

    const professor = await call('POST', '/api/login', {
      body: { username: 'professor', password: 'fablab123' }
    });
    check('professor entra', professor.status === 200 && professor.json.redirect === '/app');

    const booking = await call('POST', '/api/bookings', {
      cookie: professor.cookie,
      body: {
        date: chosen.day.date,
        room: '6A',
        purpose: 'Aula do stub',
        students: 10,
        machineId: config.json.machines[0].id,
        slots: [{ start: chosen.slot.start }]
      }
    });
    check('agendamento é criado', booking.status === 201, booking.text);
    check('agendamento guarda a máquina', booking.json && booking.json.booking.machineName === config.json.machines[0].name);
    check('agendamento guarda os blocos', booking.json && booking.json.booking.slots[0].start === chosen.slot.start);
    const bookingId = booking.json.booking.id;

    const weekBookings = await call('GET', `/api/bookings?week=${chosen.week.start}`, { cookie: professor.cookie });
    check('agenda da semana lista o agendamento', (weekBookings.json.bookings || []).some((item) => item.id === bookingId));

    const removeBooking = await call('DELETE', `/api/bookings/${bookingId}`, { cookie: professor.cookie });
    check('agendamento é cancelado', removeBooking.status === 200);

    const visitRequest = await call('POST', '/api/student-visits', {
      cookie: professor.cookie,
      body: { room: '7B', purpose: 'Projeto de ciências', students: 5, avgTime: '50 min' }
    });
    check('envio de alunos fica pendente', visitRequest.status === 202 && visitRequest.json.pending === true, visitRequest.text);

    const devicePending = await call('GET', '/api/device/visit-requests/pending', { device: DEVICE });
    check('ESP32 vê o pedido pendente', devicePending.status === 200 && devicePending.json.request && devicePending.json.request.room === '7B', devicePending.text);
    check('pedido mostra a hora do fuso', devicePending.json.request.time !== '--:--');

    const decision = await call('POST', `/api/device/visit-requests/${devicePending.json.request.id}/decision`, {
      device: DEVICE,
      body: { decision: 'accept' }
    });
    check('ESP32 aceita o pedido', decision.status === 200 && decision.json.status === 'accepted', decision.text);

    const visits = await call('GET', '/api/admin/student-visits', { cookie: admin });
    check('visita aceita entra no histórico', (visits.json.visits || []).some((item) => item.room === '7B' && item.students === 5));

    const overview = await call('GET', '/api/admin/overview', { cookie: admin });
    check('overview conta a visita', overview.json.stats.studentVisits >= 1 && overview.json.stats.totalStudents >= 5, overview.text);
    check('overview conta as máquinas', overview.json.stats.machines === 6, overview.text);

    const notifications = await call('GET', '/api/admin/notifications', { cookie: admin });
    check('notificações respondem', notifications.status === 200 && Array.isArray(notifications.json.items));

    // Troca de senha invalida o cookie antigo do professor (versão da senha).
    const professorId = professor.json.user.id;
    const changePassword = await call('PATCH', `/api/admin/users/${professorId}/password`, {
      cookie: admin,
      body: { password: 'nova123' }
    });
    check('admin troca a senha', changePassword.status === 200);
    const oldCookie = await call('GET', '/api/me', { cookie: professor.cookie });
    check('cookie antigo é invalidado', oldCookie.status === 401, oldCookie.text);
    const newLogin = await call('POST', '/api/login', {
      body: { username: 'professor', password: 'nova123' }
    });
    check('nova senha entra', newLogin.status === 200);

    const removePost = await call('DELETE', `/api/posts/${postId}`, { cookie: studentCookie });
    check('autor exclui o projeto', removePost.status === 200);
    const afterDelete = await call('GET', '/api/posts', { cookie: studentCookie });
    check('projeto sai do feed', !(afterDelete.json.posts || []).some((item) => item.id === postId));

    // Recusa do admin: fotos saem do bucket e as referências somem do post.
    const photoUrl = 'https://stub.local/storage/v1/object/public/projects/aluno/foto.jpg';
    const photoPost = await call('POST', '/api/posts', {
      cookie: studentCookie,
      body: { title: 'Projeto com foto', body: 'Teste', images: [photoUrl] }
    });
    check('projeto com foto é criado', photoPost.status === 201 && photoPost.json.post.images.length === 1, photoPost.text);

    const rejected = await call('POST', `/api/admin/posts/${photoPost.json.post.id}/reject`, { cookie: admin });
    check('admin recusa o projeto', rejected.status === 200 && rejected.json.post.status === 'rejected', rejected.text);
    check(
      'recusa apaga a foto do Storage',
      stub.deletedObjects.includes('projects/aluno/foto.jpg'),
      JSON.stringify(stub.deletedObjects)
    );
    check(
      'recusa limpa as fotos do post',
      (rejected.json.post.images || []).length === 0 && rejected.json.post.imageUrl === '',
      rejected.text
    );
    const photoRow = stub.tables.posts.find((row) => row.id === photoPost.json.post.id);
    check('banco fica sem image_urls', photoRow && (photoRow.image_urls || []).length === 0);

    const adminDelete = await call('DELETE', `/api/posts/${photoPost.json.post.id}`, { cookie: admin });
    check('admin exclui post de outro autor', adminDelete.status === 200, adminDelete.text);
    check(
      'post apagado sai do banco',
      !stub.tables.posts.some((row) => row.id === photoPost.json.post.id)
    );
  } finally {
    app.kill();
    stubServer.server.close();
  }

  console.log(`\n${passed} passaram, ${failed} falharam`);
  process.exitCode = failed ? 1 : 0;
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
