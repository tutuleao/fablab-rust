# Handoff — port Rust do servidor Fab Lab

Data: 2026-11-26. Estado: port local **completo e verificado**; nada foi
deployado.

## O que existe

- `rust/app/` — servidor axum (`cargo build` em `rust/app`), binário
  `rust/app/target/debug/server.exe`.
  - `src/main.rs` — bootstrap, `PORT`, escolha do backend.
  - `src/api.rs` — todas as rotas `/api/*` (auth, agenda, visitas, projetos,
    admin, device/ESP32, upload Storage).
  - `src/store.rs` — backend local (`FABLAB_DATA_DIR`, padrão `data/db.json`),
    mesma estrutura/normalização/seed do Node, e o despacho `Backend`
    local/supabase.
  - `src/supabase.rs` — backend PostgREST (snake_case ↔ camelCase, seeds,
    filtros, embeddings de posts), via `ureq` bloqueante.
  - `src/session.rs` — cookie `fablab_session`, HMAC-SHA256, scrypt
    (`saltHex:hashHex`, 64 bytes), mesmas variáveis de ambiente.
  - `src/dates.rs` — slots, semanas, fuso America/Sao_Paulo.
  - `src/static_files.rs` — `public/` servido igual (MIME, `Cache-Control`,
    headers de segurança, SPA fallback, 404 HTML).
- `rust/app-cases/` — 289 casos HTTP gravados + fixture DB determinístico.
- `rust/supabase-stub/` — stub de PostgREST + `smoke.js` (49 verificações).
- `rust/MAP.md`, `rust/DECISIONS.md` — mapa e ADRs.

## Como rodar

Build (Windows, MinGW + cargo):

```powershell
cd C:\Users\Aluno\fablab-rust\rust\app
$mingw='C:\Users\Aluno\AppData\Local\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin'
$env:Path="$mingw;C:\Users\Aluno\.cargo\bin;$env:Path"
cargo build
```

Rodar local (equivalente ao `node server.js`):

```powershell
$env:PORT='3210'
$env:DEVICE_TOKEN='device-token-port'
$env:SESSION_SECRET='dev-port-secret'
& C:\Users\Aluno\fablab-rust\rust\app\target\debug\server.exe
```

Replay da equivalência:

```powershell
cd C:\Users\Aluno\fablab-rust
$env:PORT='3211'; $env:DEVICE_TOKEN='device-token-port'; $env:SESSION_SECRET='dev-port-secret'
$env:FABLAB_DATA_DIR='C:\Users\Aluno\fablab-rust\rust\app-cases\data'
& "$env:APPDATA\npm\node_modules\rust-anything\binaries\win32-x64\rust-anything.exe" app replay . --build "rust\app\target\debug\server.exe" --json
```

Resultado: **289/289**, `fallback: null`. Relatório em
`rust/app-cases/replay-report.md`.

E2E navegador (Chrome real, contra o binário):

```powershell
cd C:\Users\Aluno\AppData\Local\Temp\opencode\pw-fablab
node test-projects-ui-rust.js
```

Resultado: **39/39**. Script gera `test-projects-ui-rust.js` a partir do
original via `node make-rust-variant.js` (troca ROOT e o processo).

Backend Supabase contra o stub local (sem credenciais reais):

```powershell
cd C:\Users\Aluno\fablab-rust\rust\supabase-stub
node smoke.js
```

Resultado: **49/49**. O script sobe o stub PostgREST em memória, inicia o
`server.exe` com `SUPABASE_URL` apontando para ele e exercita login, seed,
agenda, visitas, alunos, projetos, curtidas/comentários/shares e troca de senha.

Rodar com um Supabase real: mesmas variáveis `SUPABASE_URL`,
`SUPABASE_SERVICE_ROLE_KEY`, `SESSION_SECRET`, `DEVICE_TOKEN`; o backend é
escolhido automaticamente. Sem `SUPABASE_*`, cai no JSON local.

## Limites conhecidos

- **Supabase real não testado.** O backend PostgREST passou no stub local, que
  imita apenas o subconjunto de query usado. Rodar contra um projeto de teste
  antes de qualquer produção (as migrations `supabase/*.sql` precisam estar
  aplicadas, incluindo os defaults de `created_at`/`id`).
- Recusar um projeto apaga as fotos do bucket `projects` e limpa `image_urls`
  (melhor esforço: falha do Storage não impede a recusa). Excluir um post
  publicado **não** apaga as fotos — só a recusa.
- O upload precisa do bucket: rode `supabase/migration-project-images.sql`.
- Sem deploy. Publicar exige autorização explícita e passa por
  `C:\Users\Aluno\fablab-deploy` (`vercel deploy --prod`).
