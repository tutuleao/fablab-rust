# Port map — Fab Lab para Rust

## Goal

Reescrever o servidor do Fab Lab em Rust na pasta `C:\Users\Aluno\fablab-rust`,
com o Node como fallback até cada unidade passar no replay. O site original em
`C:\Users\Aluno\fablab` fica intocado como backup/produção. Sem deploy nesta fase.

## Decisões

ADRs em [`DECISIONS.md`](DECISIONS.md). Índice:

- ADR-001 — Rust é o front door; Node responde o que ainda não foi portado
- ADR-002 — Frontend continua em HTML/CSS/JS (unidade `keep`)
- ADR-003 — Duas implementações de store: JSON local e Supabase via REST
- ADR-004 — Compatibilidade total: rotas, status, corpos, cookies, env
- ADR-005 — Stack: axum + tokio + serde + reqwest + crates de scrypt/HMAC
- ADR-006 — Sem deploy; tudo testado em localhost, checkpoint por wave

## Unidades

| Unidade | Escopo | Onde | Estado |
|---|---|---|---|
| `lib/session` | cookie HMAC, TTL, versão de senha, parse de cookie | `rust/app/src/session.rs` | **done** |
| `lib/store` (local) | usuários, máquinas, agendamentos, visitas, posts, likes, comentários, shares | `rust/app/src/store.rs` | **done** |
| `lib/store` (Supabase) | mesmo store sobre PostgREST | `rust/app/src/supabase.rs` + `store.rs` | **done** (testado com stub local) |
| `server.js` auth | `/api/login`, `/api/logout`, `/api/me`, `/api/session`, `/api/config`, registro/aprovação de aluno | `rust/app/src/api.rs` | **done** |
| `server.js` agenda | máquinas, disponibilidade, agendamentos, slots, conflitos | `api.rs` + `dates.rs` | **done** |
| `server.js` visitas | visit requests, envio de alunos, notificações ESP32 | `api.rs` | **done** |
| `server.js` projetos | posts, like, comentário, share, coautor, moderação, upload Storage | `api.rs` | **done** |
| `server.js` admin | usuários, aprovações, overview, machines, notifications | `api.rs` | **done** |
| `server.js` estático | HTML/CSS/JS, headers, MIME, cache, SPA fallback, 404 HTML | `rust/app/src/static_files.rs` | **done** |
| datas/fuso | slots, semanas, timezone America/Sao_Paulo | `rust/app/src/dates.rs` | **done** |
| `api/[...path].js` | adaptador Vercel de 2 linhas | — | fora de escopo (Vercel) |
| `public/js`, `public/css`, HTML | interface no navegador | — | keep (JS) |
| `tools/make-icons.mjs` | ferramenta de build | — | keep |

## Prova de equivalência

- Replay do `app record`: **289/289 casos** idênticos, `fallback: null`.
- E2E Playwright contra o binário Rust: **39/39** passos, sem erro de página.
- Backend Supabase contra stub de PostgREST local: **49/49** verificações.
- Detalhes e comandos em [`HANDOFF.md`](HANDOFF.md).

## Questões abertas

- **Supabase real**: o backend Supabase passou no stub local, mas nunca rodou
  contra um projeto Supabase de verdade. Antes de produção, rodar o
  `rust/supabase-stub/smoke.js` adaptado (ou o site) contra um projeto de teste.
- Migração de produção só com autorização explícita do usuário.

## Fora de escopo

- Deploy (Vercel), DNS, secrets de produção.
- Reescrever a interface em WASM.
- Trocar o Supabase por outro banco.
