-- ---------------------------------------------------------------------------
-- Fotos dos projetos no Supabase Storage (até 5 por post).
-- Rode este arquivo no SQL Editor do Supabase de produção.
-- ---------------------------------------------------------------------------

-- Lista de imagens do post; image_url guarda a primeira, para compatibilidade.
alter table public.posts
  add column if not exists image_urls text[] not null default '{}';

-- Bucket público: o servidor envia com a chave service_role (ignora RLS) e
-- qualquer pessoa lê as fotos pela URL pública.
insert into storage.buckets (id, name, public)
values ('projects', 'projects', true)
on conflict (id) do update set public = true;

select 'Fotos dos projetos prontas!' as resultado;
