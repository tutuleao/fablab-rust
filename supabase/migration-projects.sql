-- ---------------------------------------------------------------------------
-- Aba Projetos (rede social) e contas de aluno
-- Execute no SQL Editor do Supabase, depois do schema.sql.
-- Idempotente: pode rodar mais de uma vez.
-- ---------------------------------------------------------------------------

-- Perfil do aluno / selo de professor
alter table public.users add column if not exists rm text not null default '';
alter table public.users add column if not exists bio text not null default '';
alter table public.users add column if not exists github text not null default '';
alter table public.users add column if not exists status text not null default 'active';

-- role: 'user' = professor, 'student' = aluno, 'admin' = administrador
alter table public.users drop constraint if exists users_role_check;
alter table public.users
  add constraint users_role_check check (role in ('user', 'admin', 'student'));

do $$
begin
  if not exists (
    select 1 from pg_constraint
     where conrelid = 'public.users'::regclass and conname = 'users_status_check'
  ) then
    alter table public.users
      add constraint users_status_check check (status in ('pending', 'active', 'rejected'));
  end if;
end $$;

create index if not exists users_status_idx on public.users (status);

-- Posts da aba Projetos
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

-- Sem reposts: cada linha é só um compartilhamento (link) do post.
create table if not exists public.post_shares (
  id uuid primary key default gen_random_uuid(),
  post_id uuid not null references public.posts (id) on delete cascade,
  user_id uuid references public.users (id) on delete set null,
  created_at timestamptz not null default now()
);

create index if not exists post_shares_post_idx on public.post_shares (post_id);

alter table public.posts enable row level security;
alter table public.post_likes enable row level security;
alter table public.post_comments enable row level security;
alter table public.post_shares enable row level security;

select 'Aba Projetos pronta!' as resultado;
