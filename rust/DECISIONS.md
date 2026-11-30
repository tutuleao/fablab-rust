# Decisões (ADRs)

## ADR-001: Rust é o front door; Node responde o que ainda não foi portado

Status: accepted (2026-11-25)

Context: o app é um servidor HTTP Node (`server.js`) com `lib/` acoplado. O
usuário quer as partes pesadas em Rust, mantendo o site original como backup e
sem deploy.

Decision: `rust/app` (axum) é o processo que atende as requisições. Rotas ainda
não portadas são encaminhadas ao servidor Node original, que roda em uma porta
interna. Cada unidade portada é ligada com `app wire` e o fallback diminui.

Consequences: o app segue executável a cada passo; o replay mede a taxa de
fallback. `app lift` só acontece com autorização explícita do usuário.

Atualização (2026-11-26): todas as rotas foram portadas; o replay roda com
`fallback: null` e o Node não é mais necessário para servir o app localmente.

## ADR-002: O frontend continua em HTML/CSS/JS

Status: accepted (2026-11-25)

Context: `public/` tem ~2.9k linhas de JS de navegador, HTML e CSS que funcionam
e definem a identidade visual.

Decision: `public/` é unidade `keep`. O binário Rust serve os mesmos arquivos,
com os mesmos MIME types, cache e versões (`?v=`). Nada de WASM nesta fase.

Consequences: nenhuma mudança visual; o port concentra risco no servidor.

## ADR-003: Duas implementações de store — JSON local e Supabase via REST

Status: accepted (2026-11-25)

Context: hoje `lib/store.js` escolhe entre um arquivo JSON local e o Supabase
quando `SUPABASE_URL` e `SUPABASE_SERVICE_ROLE_KEY` existem. Os testes e o dev
local dependem do JSON; a produção depende do Supabase.

Decision: uma trait `Store` em Rust com `LocalStore` (serde_json sobre
`data/db.json`, mesmo formato de arquivo) e `SupabaseStore` (PostgREST/Storage via
`reqwest`). A escolha segue as mesmas variáveis de ambiente.

Consequences: dev e testes rodam sem rede; o Supabase não ganha dependência nova.

Atualização (2026-11-26): o `SupabaseStore` foi implementado em
`rust/app/src/supabase.rs` (PostgREST via `ureq`, bloqueante e fora do runtime
tokio) e escolhido pelas mesmas variáveis. Foi exercitado ponta a ponta contra
um stub de PostgREST em localhost (`rust/supabase-stub`, 49/49), mas ainda não
contra um projeto Supabase real.

## ADR-004: Compatibilidade total com o contrato HTTP atual

Status: accepted (2026-11-25)

Context: o frontend, o PWA e o ESP32 já falam com as rotas atuais.

Decision: mesmas rotas, métodos, status, corpos JSON, nomes de cookie
(`fablab_session`), formato do token (base64url JSON + HMAC-SHA256), hashes de
senha scrypt (`saltHex:hashHex`, 64 bytes) e as mesmas variáveis de ambiente.
A barra é o replay do `app record` em 100%.

Consequences: usuários e sessões existentes continuam válidos.

## ADR-005: Stack Rust

Status: accepted (2026-11-25)

Context: servidor HTTP com JSON, arquivos estáticos, chamadas ao Supabase e
criptografia de sessão/senha.

Decision: `axum` + `tokio` (HTTP), `serde`/`serde_json` (JSON),
`reqwest` com rustls (upload para o Supabase Storage), `ureq` bloqueante
(PostgREST do Supabase, que não pode usar o cliente `reqwest::blocking` dentro
do runtime tokio), `scrypt` (senha), `hmac`+`sha2` (sessão), `base64`,
`chrono`+`chrono-tz` (datas e fuso). Sem ORM e sem cliente Supabase de
terceiros: o REST é pequeno e mapeado 1:1 ao que o app já chama.

Consequences: binário único, sem runtime Node para as rotas portadas.

## ADR-006: Sem deploy; localhost e checkpoint por wave

Status: accepted (2026-11-25)

Context: o site original está em produção em `C:\Users\Aluno\fablab`.

Decision: nada é enviado para Vercel ou Supabase de produção. O port roda em
localhost com o store JSON. Ao fim de cada wave o usuário revisa antes da próxima.

Consequences: o backup permanece a referência de produção.
