# Deploy checklist (Render + Neon + Vercel)

The first deploy of api v1 **drops the legacy tables** (`users`, `menus`, `cart`, `orders`) and
creates the new schema. Deploy the API and the web app together: the old web app cannot talk to
the new API.

1. **Rotate the Neon password.** The old `DATABASE_URL` is in this repo's public git history.
2. **Try the migration on a Neon branch first.** Create a branch of the production database in
   Neon, then run the API against it once:
   `DATABASE_URL=<branch url> JWT_SECRET=$(openssl rand -hex 32) cargo run`.
   It should log `listening on 0.0.0.0:8080`; `GET /api/v1/categories` should return 6 categories.
   If `CREATE EXTENSION citext` fails, stop and report it before touching production.
3. **Render service settings**
   - Runtime: Docker (uses `Dockerfile` at the repo root). Health check path: `/`.
   - Environment:
     - `DATABASE_URL`: the Neon **direct** (non-pooled) connection string, with `sslmode=require`
     - `JWT_SECRET`: `openssl rand -hex 32` (at least 32 bytes; changing it logs everyone out)
     - `ALLOWED_ORIGINS`: `https://fast-order.vercel.app` (required; exact origin, no trailing
       slash; comma-separate several. The server refuses to start without it)
     - `RUST_LOG`: `info`
   - `PORT` is set by Render; the server reads it.
4. **Deploy the API**, then check `https://<render-host>/api/v1/categories`.
5. **Deploy the web app** on Vercel with `VITE_SERVER_URL=https://<render-host>/`.
6. Sign up on the live site, add an item, place an order.

Free Render and Neon instances may sleep when idle; the first request after a pause can take a
while.
