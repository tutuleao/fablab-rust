-- ---------------------------------------------------------------------------
-- REDE FAB LAB PRESIDENTE PRUDENTE — esquema do Supabase
-- Execute este arquivo no SQL Editor do seu projeto Supabase.
-- ---------------------------------------------------------------------------

-- Usuários (professores, alunos e administrador)
create table if not exists public.users (
  id uuid primary key default gen_random_uuid(),
  name text not null,
  username text not null,
  role text not null default 'user' check (role in ('user', 'admin', 'student')),
  status text not null default 'active' check (status in ('pending', 'active', 'rejected')),
  rm text not null default '',
  bio text not null default '',
  github text not null default '',
  password_hash text not null,
  created_at timestamptz not null default now()
);

-- Login sempre em minúsculas
create unique index if not exists users_username_lower_key
  on public.users (lower(username));

-- Máquinas do Fab Lab
create table if not exists public.machines (
  id uuid primary key default gen_random_uuid(),
  name text not null,
  created_at timestamptz not null default now()
);

create unique index if not exists machines_name_lower_key
  on public.machines (lower(name));

-- Agendamentos da sala
create table if not exists public.bookings (
  id uuid primary key default gen_random_uuid(),
  user_id uuid references public.users (id) on delete set null,
  user_name text not null,
  user_login text not null,
  date date not null,
  week_start date not null,
  day_key text not null,
  slots jsonb not null default '[]'::jsonb,
  start_time text not null,
  end_time text not null,
  room text not null,
  students integer not null default 0,
  purpose text not null,
  machine_id uuid references public.machines (id) on delete set null,
  machine_name text,
  done_at timestamptz,
  created_at timestamptz not null default now()
);

create index if not exists bookings_date_idx on public.bookings (date);

-- Alunos enviados ao Fab Lab
create table if not exists public.student_visits (
  id uuid primary key default gen_random_uuid(),
  user_id uuid references public.users (id) on delete set null,
  user_name text not null,
  user_login text not null,
  room text not null,
  purpose text not null,
  students integer not null default 0,
  avg_time text not null,
  created_at timestamptz not null default now()
);

create index if not exists student_visits_user_idx on public.student_visits (user_id);

-- Pedidos de envio aguardando decisão no dispositivo do Fab Lab (ESP32)
create table if not exists public.visit_requests (
  id uuid primary key default gen_random_uuid(),
  user_id uuid references public.users (id) on delete set null,
  user_name text not null,
  user_login text not null,
  room text not null,
  purpose text not null,
  students integer not null default 0,
  avg_time text not null,
  status text not null default 'pending' check (status in ('pending', 'accepted', 'declined')),
  seen boolean not null default false,
  created_at timestamptz not null default now(),
  decided_at timestamptz
);

create index if not exists visit_requests_user_idx on public.visit_requests (user_id);
create index if not exists visit_requests_status_idx on public.visit_requests (status);

-- ---------------------------------------------------------------------------
-- Aba Projetos (rede social)
-- ---------------------------------------------------------------------------

create table if not exists public.posts (
  id uuid primary key default gen_random_uuid(),
  author_id uuid references public.users (id) on delete set null,
  coauthor_id uuid references public.users (id) on delete set null,
  title text not null,
  body text not null default '',
  image_url text not null default '',
  image_urls text[] not null default '{}',
  status text not null default 'pending' check (status in ('pending', 'published', 'rejected')),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create index if not exists posts_status_idx on public.posts (status, created_at desc);
create index if not exists posts_author_idx on public.posts (author_id);

create table if not exists public.post_likes (
  post_id uuid not null references public.posts (id) on delete cascade,
  user_id uuid not null references public.users (id) on delete cascade,
  created_at timestamptz not null default now(),
  primary key (post_id, user_id)
);

create table if not exists public.post_comments (
  id uuid primary key default gen_random_uuid(),
  post_id uuid not null references public.posts (id) on delete cascade,
  user_id uuid references public.users (id) on delete set null,
  body text not null,
  created_at timestamptz not null default now()
);

create index if not exists post_comments_post_idx on public.post_comments (post_id, created_at);

create table if not exists public.post_shares (
  id uuid primary key default gen_random_uuid(),
  post_id uuid not null references public.posts (id) on delete cascade,
  user_id uuid references public.users (id) on delete set null,
  created_at timestamptz not null default now()
);

create index if not exists post_shares_post_idx on public.post_shares (post_id);

-- ---------------------------------------------------------------------------
-- Segurança
-- O app acessa o banco apenas pelo servidor (Vercel) usando a chave
-- service_role, que ignora RLS. O navegador nunca recebe essa chave.
-- Com RLS ativado e sem políticas públicas, as chaves anon/authenticated
-- não conseguem ler nem escrever nada.
-- ---------------------------------------------------------------------------

alter table public.users enable row level security;
alter table public.machines enable row level security;
alter table public.bookings enable row level security;
alter table public.student_visits enable row level security;
alter table public.visit_requests enable row level security;
alter table public.posts enable row level security;
alter table public.post_likes enable row level security;
alter table public.post_comments enable row level security;
alter table public.post_shares enable row level security;

-- ---------------------------------------------------------------------------
-- Observação sobre os dados iniciais
-- O próprio servidor cria os usuários e as máquinas iniciais na primeira
-- requisição, caso as tabelas estejam vazias:
--   professor / fablab123
--   admin / admin123
-- Troque essas senhas no painel administrativo após o primeiro acesso.
-- ---------------------------------------------------------------------------
