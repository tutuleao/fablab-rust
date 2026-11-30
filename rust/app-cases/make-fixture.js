'use strict';

// Gera rust/app-cases/fixtures/db.json com ids, hashes e datas fixos.
// Rodar uma vez: node rust/app-cases/make-fixture.js
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

function hash(password, salt) {
  return `${salt}:${crypto.scryptSync(password, salt, 64).toString('hex')}`;
}

const created = '2026-01-01T12:00:00.000Z';

const users = [
  {
    id: '11111111-1111-4111-8111-111111111111',
    name: 'Administrador',
    username: 'admin',
    role: 'admin',
    status: 'active',
    rm: '',
    bio: '',
    github: '',
    passwordHash: hash('admin123', 'a'.repeat(32)),
    createdAt: created
  },
  {
    id: '22222222-2222-4222-8222-222222222222',
    name: 'Professor(a)',
    username: 'professor',
    role: 'user',
    status: 'active',
    rm: '',
    bio: 'Coordena o Fab Lab.',
    github: 'fablab',
    passwordHash: hash('fablab123', 'b'.repeat(32)),
    createdAt: created
  },
  {
    id: '33333333-3333-4333-8333-333333333333',
    name: 'Ana Teste',
    username: 'ana.teste',
    role: 'student',
    status: 'active',
    rm: '12345',
    bio: 'Faço robótica.',
    github: 'anateste',
    passwordHash: hash('senha123', 'c'.repeat(32)),
    createdAt: created
  },
  {
    id: '44444444-4444-4444-8444-444444444444',
    name: 'Bia Souza',
    username: 'bia.souza',
    role: 'student',
    status: 'pending',
    rm: '54321',
    bio: '',
    github: '',
    passwordHash: hash('senha123', 'd'.repeat(32)),
    createdAt: created
  },
  {
    id: '55555555-5555-4555-8555-555555555555',
    name: 'Caio Rejeitado',
    username: 'caio.rejeitado',
    role: 'student',
    status: 'rejected',
    rm: '99999',
    bio: '',
    github: '',
    passwordHash: hash('senha123', 'e'.repeat(32)),
    createdAt: created
  }
];

const machines = [
  { id: '6a000000-0000-4000-8000-000000000001', name: 'Impressora 3D', createdAt: created },
  { id: '6a000000-0000-4000-8000-000000000002', name: 'Cortadora a laser', createdAt: created },
  { id: '6a000000-0000-4000-8000-000000000003', name: 'Plotter de recorte', createdAt: created },
  { id: '6a000000-0000-4000-8000-000000000004', name: 'Fresadora CNC', createdAt: created },
  { id: '6a000000-0000-4000-8000-000000000005', name: 'Scanner 3D', createdAt: created }
];

const posts = [
  {
    id: '77777777-7777-4777-8777-777777777777',
    authorId: users[1].id,
    coauthorId: users[2].id,
    title: 'Braço robótico de papelão',
    body: 'Construído com servo motores e papelão reciclado.',
    imageUrl: 'https://exemplo-img.test/projects/1.jpg',
    images: ['https://exemplo-img.test/projects/1.jpg', 'https://exemplo-img.test/projects/2.jpg'],
    status: 'published',
    likes: [users[2].id],
    shares: [users[2].id],
    comments: [
      {
        id: '7c000000-0000-4000-8000-000000000001',
        postId: '77777777-7777-4777-8777-777777777777',
        userId: users[2].id,
        body: 'Ficou ótimo!',
        createdAt: created
      }
    ],
    createdAt: created,
    updatedAt: created
  },
  {
    id: '88888888-8888-4888-8888-888888888888',
    authorId: users[2].id,
    coauthorId: null,
    title: 'Robô de sucata',
    body: 'Aguardo aprovação do administrador.',
    imageUrl: '',
    images: [],
    status: 'pending',
    likes: [],
    shares: [],
    comments: [],
    createdAt: created,
    updatedAt: created
  },
  {
    id: '99999999-9999-4999-8999-999999999999',
    authorId: users[2].id,
    coauthorId: null,
    title: 'Projeto recusado',
    body: 'Post recusado pelo admin.',
    imageUrl: '',
    images: [],
    status: 'rejected',
    likes: [],
    shares: [],
    comments: [],
    createdAt: created,
    updatedAt: created
  }
];

const db = {
  users,
  machines,
  bookings: [
    {
      id: '7a000000-0000-4000-8000-000000000001',
      userId: users[1].id,
      userName: users[1].name,
      userLogin: users[1].username,
      date: '2030-01-15',
      weekStart: '2030-01-14',
      dayKey: 'tue',
      slots: [{ start: '08:00', end: '09:00', minutes: 50 }],
      start: '08:00',
      end: '09:00',
      room: 'A',
      students: 12,
      purpose: 'Aula de robótica',
      machineId: machines[0].id,
      machineName: machines[0].name,
      createdAt: created
    }
  ],
  studentVisits: [
    {
      id: '7d000000-0000-4000-8000-000000000001',
      userId: users[1].id,
      userName: users[1].name,
      userLogin: users[1].username,
      room: 'A',
      purpose: 'Aula de robótica',
      students: 12,
      avgTime: '50 min',
      createdAt: created
    }
  ],
  visitRequests: [
    {
      id: '7b000000-0000-4000-8000-000000000001',
      userId: users[2].id,
      userName: users[2].name,
      userLogin: users[2].username,
      room: 'B',
      purpose: 'Projeto de ciências',
      students: 5,
      avgTime: '50 min',
      status: 'pending',
      seen: false,
      createdAt: created
    }
  ],
  posts,
  postLikes: [],
  postComments: [],
  postShares: []
};

if (db.posts[0].likes.length) db.postLikes.push({ postId: posts[0].id, userId: users[2].id });
if (db.posts[0].shares.length) db.postShares.push({ id: '7e000000-0000-4000-8000-000000000001', postId: posts[0].id, userId: users[2].id });
db.postComments.push({ ...posts[0].comments[0] });

const out = path.join(__dirname, 'fixtures', 'db.json');
fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, `${JSON.stringify(db, null, 2)}\n`);
console.log(`fixture escrita em ${out}`);
