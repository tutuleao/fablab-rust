-- ---------------------------------------------------------------------------
-- Checklist de agendamentos ("Certinho")
-- Execute no SQL Editor do Supabase caso o projeto já existisse antes desta
-- versão. Em projetos novos, o schema.sql já cria a coluna.
-- ---------------------------------------------------------------------------

alter table public.bookings
  add column if not exists done_at timestamptz;
