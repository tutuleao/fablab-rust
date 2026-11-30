-- ---------------------------------------------------------------------------
-- Migração: pedidos de envio de alunos (aprovação no ESP32)
-- Execute uma vez no Supabase: SQL Editor > New query > Run.
-- ---------------------------------------------------------------------------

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

-- O servidor usa a chave service_role, que ignora RLS.
alter table public.visit_requests enable row level security;
