# Deploy no Render (container)

O app roda como um único container (`Dockerfile` na raiz). Contexto de build =
esta pasta. O `public/` é copiado para `/app/public` e `PUBLIC_DIR=/app/public`.

## 1. GitHub (repo vazio, privado, sem README)

```powershell
cd C:\Users\Aluno\fablab-rust
git remote add origin https://github.com/SEU_USUARIO/fablab-rust.git
git branch -M main
git push -u origin main
```

Se pedir senha, use um PAT (classic, escopo `repo`) no lugar da senha.

## 2. Render

1. Entrar em https://dashboard.render.com (login com GitHub).
2. Autorizar o app do Render para este repositório (Settings → GitHub → Configure
   access), senão o repo não aparece.
3. New + → **Blueprint** → escolher `fablab-rust` → Apply.
   O `render.yaml` já define: runtime docker, plano free, região oregon,
   health check em `/api/health`.
4. Abrir o serviço → Environment → colar (mesmos valores da Vercel):
   - `SUPABASE_SERVICE_ROLE_KEY`
   - `SESSION_SECRET`
   - `DEVICE_TOKEN`
5. Deploy. A URL fica `https://fablab-rust.onrender.com`.

`SUPABASE_URL` já vem preenchido no `render.yaml`.

## 3. Testes depois do deploy

```powershell
$base = "https://fablab-rust.onrender.com"
curl.exe "$base/api/health?deep=1"
curl.exe -c "$env:TEMP\c.txt" -H "content-type: application/json" -d '{\"username\":\"admin\",\"password\":\"admin123\"}' "$base/api/admin/login"
curl.exe -b "$env:TEMP\c.txt" "$base/api/config"
curl.exe -b "$env:TEMP\c.txt" "$base/api/admin/overview"
```

Esperado: `{"ok":true,"mode":"supabase",...}` no health.

## Limites

- Plano free do Render hiberna após ~15 min sem tráfego; primeiro acesso pode
  levar ~1 min.
- As duas instâncias (Vercel/Node e Render/Rust) podem apontar para o mesmo
  Supabase; o seed só insere quando a tabela de máquinas está vazia.
