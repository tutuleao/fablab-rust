# supabase-js → raw HTTP (for a reqwest port)

Scope: every call in `lib/store.js` (586–982) + the upload handler in `server.js` (1247–1316).
Verdict: no Supabase crate — plain `reqwest` against PostgREST + Storage REST.

## 1. Base URL and headers

`{BASE} = {SUPABASE_URL}/rest/v1` — https://supabase.com/docs/guides/api

- `apikey: <key>` on **every** request; `Authorization: Bearer <key>` **only** for legacy JWT keys,
  not `sb_secret_…`/`sb_publishable_…` —
  https://raw.githubusercontent.com/supabase/supabase-js/master/packages/core/supabase-js/src/lib/fetch.ts
- `SUPABASE_SERVICE_ROLE_KEY` bypasses RLS; server-side only —
  https://supabase.com/docs/guides/database/postgres/row-level-security#bypassing-row-level-security
- `.json(&body)` sets `Content-Type: application/json` —
  https://docs.rs/reqwest/latest/reqwest/struct.RequestBuilder.html#method.json

## 2. Call → HTTP map (all of `store.js`)

| JS | HTTP |
|---|---|
| `from('users').select('*')` | `GET /users?select=*` |
| `.eq('username','x').maybeSingle()` | `GET /users?select=*&username=eq.x` |
| `.in('date',[...])` | `GET /bookings?select=*&date=in.(a,b)` |
| `.gte('date',today)` | `&date=gte.<today>` |
| `.order(...)` ×2 | `&order=date.asc,start_time.asc` |
| `.select('id',{count:'exact',head:true})` | `HEAD /users?select=id` + `Prefer: count=exact` |
| `.insert(row).select('*').single()` | `POST /users?select=*` + `Prefer: return=representation` |
| `.insert(row)` (no `.select`) | `POST /users` + `Prefer: return=minimal`, empty body |
| `.update({..}).eq('id',id).select('*')` | `PATCH /users?id=eq.<id>&select=*` |
| `.delete().eq('id',id)` | `DELETE /users?id=eq.<id>` + `return=minimal` |

Filters are `col=op.value`, operators `eq, gte, in.` —
https://docs.postgrest.org/en/v12/references/api/tables_views.html#operators
Repeated `.order()` comma-join into one param —
https://raw.githubusercontent.com/supabase/postgrest-js/master/src/PostgrestTransformBuilder.ts
`.select()` after a write adds `Prefer: return=representation`; writes otherwise send `return=minimal`
and an empty body (POST → 201) — https://docs.postgrest.org/en/v12/references/api/preferences.html
Count: `HEAD` + `Prefer: count=exact`; total is the part after `/` in `Content-Range` —
https://docs.postgrest.org/en/v12/references/api/pagination_count.html
Bulk array insert (`store.js:618`) adds `columns="a","b"`; keys must be uniform —
https://raw.githubusercontent.com/supabase/postgrest-js/master/src/PostgrestQueryBuilder.ts
`.in()` dedupes and quotes strings containing `,()`: `?a=in.("hi,there","yes")` —
https://raw.githubusercontent.com/supabase/postgrest-js/master/src/PostgrestFilterBuilder.ts
reqwest `.query(&[("select","*"),("username",format!("eq.{u}"))])` percent-encodes values and keeps
duplicate keys — https://docs.rs/reqwest/latest/reqwest/struct.RequestBuilder.html#method.query
`select` spaces are stripped client-side outside quotes; never send raw spaces in `select` —
https://raw.githubusercontent.com/supabase/postgrest-js/master/src/PostgrestBuilder.ts

## 3. Row shape: single vs array

- No `Accept` header → array (0..n). Embedded to-many → array, to-one → object —
  https://docs.postgrest.org/en/v12/references/api/resource_embedding.html
- `.single()` → `Accept: application/vnd.pgrst.object+json`; ≠1 row → **406** `PGRST116` —
  https://docs.postgrest.org/en/v12/references/api/resource_representation.html#singular-plural
- `.maybeSingle()` is **not** a header. Client sends plain JSON: GET maps 0→`null`, 1→object,
  >1→synthetic `PGRST116`; a write sends the object Accept first and maps error `details` containing
  `0 rows` → `null` — https://raw.githubusercontent.com/supabase/postgrest-js/master/src/PostgrestBuilder.ts
- `POST_SELECT` (`store.js:109`) embeds `post_likes`, `post_comments`, `post_shares` → three
  **arrays**; `postFromRow` maps them and sorts comments itself (`store.js:95–103`).
- `*` keeps null columns as `null`, not omitted —
  https://docs.postgrest.org/en/v12/references/api/resource_representation.html#stripped-nulls
- `timestamptz` arrives as ISO-8601 with offset (`2023-10-18T05:37:59.611-07:00`); keep it a `String`,
  Node never re-parses it — https://docs.postgrest.org/en/v12/references/api/preferences.html#timezone

## 4. Errors — mirror Node, not PostgREST

Body: `{"code","details","hint","message"}` —
https://supabase.com/docs/guides/api/rest/postgrest-error-codes
PostgREST statuses: `23505`→409, `42P01`→404, `42501`→401/403, `PGRST301`→401, `PGRST125`→404 —
https://docs.postgrest.org/en/v12/references/errors.html

Node throws `Error(message)` carrying only `.code` (`store.js:594`); `server.js:1764` maps
`23505`→**409** `Já existe um registro com esses dados.`, everything else→**500** with
`storeErrorHint()` or `Erro interno do servidor.`, `.code` exposed only on 5xx.

Rust: `enum StoreError { Duplicate, Other { code, message } }`. Never forward the HTTP status —
`PGRST205` (missing table), `PGRST116`, `22P02` (bad uuid text) and `42501` all become 500. Node's
transport failure is `TypeError: fetch failed`, code `''` → 500 + connection hint; map
`reqwest::Error` the same way.

## 5. Storage (`/api/upload/image`)

`POST {SUPABASE_URL}/storage/v1/object/projects/{filename}` with `apikey`, `Authorization: Bearer`,
`Content-Type: <mime>`, optional `x-upsert: true` → `{"Key":"projects/…","Id":"…"}`.

- Overwrite without `x-upsert` → **400** `Asset Already Exists` —
  https://supabase.com/docs/guides/storage/uploads/standard-uploads
- Public URL `{SUPABASE_URL}/storage/v1/object/public/projects/{filename}`; bucket must be public
  (ours is — `supabase/migration-project-images.sql`); private buckets need a signed URL —
  https://supabase.com/docs/guides/storage/serving/downloads
- `getPublicUrl` builds the string without checking visibility — verify it yourself —
  https://supabase.com/docs/reference/javascript/file-buckets-getpublicurl
- Visibility is a bucket setting — https://supabase.com/docs/guides/storage/buckets/fundamentals

## 6. Limits

- Hosted `api.max_rows` defaults to **1000**: silent truncation on `.select('*')` without `Range` —
  https://supabase.com/docs/guides/local-development/cli/config#api.max_rows
- PostgREST `db-max-rows` is unlimited by default, a hard cap when set —
  https://docs.postgrest.org/en/v12/references/configuration.html#db-max-rows
- Only `ensureSeed` counts; `listAllBookings`/`listAllVisits`/`listAllVisitRequests` page nothing.
  Match Node, revisit only if a table can pass 1000 rows.

## 7. Traps

1. **Embedded ordering**: parent `order=` does not order embedded arrays; `post_comments` needs
   `&post_comments.order=created_at.asc` or a local sort —
   https://docs.postgrest.org/en/v12/references/api/resource_embedding.html#embedded-filters
2. **`update` + `.select()` on 0 rows** → **200 with `[]`**, not 404. `decideVisitRequest`
   (`store.js:882`) depends on `data.length`; don't turn `[]` into an error.
3. **`maybeSingle` upper bound**: >1 row is an error even on GET. For parity send `limit=2` and error
   on 2 rows; a plain `.limit(1)` silently differs.
4. **UUID passthrough**: only `findBooking`/`findPost` validate; `findUserById`, `findMachine`,
   `findVisit`, `findVisitRequest` send raw ids → `22P02` → 500. Keep unless you fix both sides.
5. **Seed race**: `ensureSeed` ignores only `23505` (`store.js:626,638`) — success on a concurrent
   boot, fatal otherwise.
6. **Null vs missing**: `coauthor_id = patch.coauthorId || null` (`store.js:934`) sends explicit
   `null`; `Option::None` must serialize as `null`, never be skipped.
7. **`image_urls` is `text[]`**: JSON array in, JSON array out.
8. **`.in()` with `[]`** is a client-side no-op returning `[]`; a real `in.()` request errors —
   https://docs.postgrest.org/en/v12/references/api/tables_views.html#operators
9. **Upsert is unused**; if needed: `POST` + `Prefer: resolution=merge-duplicates` (+ `?on_conflict=`) —
   https://docs.postgrest.org/en/v12/references/api/tables_views.html#upsert

## 8. Minimal Rust shape

```rust
let res = client.get(format!("{base}/users"))
    .query(&[("select", "*"), ("username", format!("eq.{username}"))])
    .header("apikey", key)
    .header("Authorization", format!("Bearer {key}"))   // legacy JWT only
    .send().await?;                                     // transport err -> 500
if !res.status().is_success() {
    let e: PgError = res.json().await?;                 // {code,details,hint,message}
    return Err(if e.code == "23505" { StoreError::Duplicate } else { StoreError::Other(e) });
}
let rows: Vec<Row> = res.json().await?;                 // 0 rows => None for maybeSingle
```
