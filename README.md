# Fast Order API

REST API for [Fast Order](https://github.com/GS-Jatt/Fast-Order), a food-ordering web app for a
small local restaurant. Built with Rust, [axum](https://github.com/tokio-rs/axum) and Postgres.

## The web app

The React client lives in [Fast-Order](https://github.com/GS-Jatt/Fast-Order). Its
[README](https://github.com/GS-Jatt/Fast-Order/blob/main/README.md) covers the demo buttons,
features and how to run the two together.

## Run locally

Needs Docker. From the repo root:

```bash
cp .env.example .env            # then set JWT_SECRET: openssl rand -hex 32
docker compose up --build       # Postgres on :5433, API on :8080
curl localhost:8080/api/v1/categories
```

Then start the web app (`pnpm dev` in the Fast-Order repo) with
`VITE_SERVER_URL=http://localhost:8080/`.

To run the API outside Docker: `docker compose up -d db`, then `cargo run` (reads `.env`).

## Test

Tests run against a real Postgres; each test gets its own database with migrations applied.

```bash
docker compose up -d db
DATABASE_URL=postgres://fastorder:fastorder@localhost:5433/fastorder cargo test
cargo clippy --all-targets -- -D warnings
```

## API (`/api/v1`)

All bodies are JSON with camelCase fields. Money is integer paise (`24900` = ₹249). Errors are
`{"error": "message"}` with a matching status code.

| Method | Path | Auth | Notes |
|---|---|---|---|
| POST | `/auth/signup` | — | `{name, email, password}` → 201 `{token, user}` |
| POST | `/auth/login` | — | `{email, password}` → `{token, user}` |
| GET | `/auth/me` | user | current user |
| GET | `/categories` | — | ordered |
| GET | `/menu?category=&q=` | — | search matches name or ingredients |
| GET | `/menu/{id}` | — | |
| GET, PUT | `/cart` | user | PUT replaces the cart: `{items: [{menuItemId, quantity}]}` |
| GET, POST | `/orders` | user | POST `{deliveryName, phone, address, note?}` places the cart |
| GET | `/orders/{id}` | owner, staff | another user's order is 404 |
| POST | `/auth/demo` | — | `{role: "customer" \| "staff"}` → 201 `{token, user}`; a temporary demo account |
| GET | `/favorites` | user | the user's saved dishes |
| PUT, DELETE | `/favorites/{menuItemId}` | user | save or unsave a dish; both are idempotent (204) |
| POST | `/orders/{id}/reorder` | owner | adds the order's available dishes to the cart → `{cart, added, skipped}` |
| GET | `/orders/{id}/events` | owner, staff | Server-Sent Events: `status_changed` on every step |
| GET | `/admin/orders?status=` | staff | active orders oldest first, then orders finished in the last 24 h (max 200 in all) |
| PATCH | `/admin/orders/{id}/status` | staff | `{status}`; only the next step or `cancelled` → 409 otherwise |
| GET | `/admin/events` | staff | Server-Sent Events: `order_placed` and `status_changed` for the kitchen board |
| GET, POST | `/admin/menu` | staff | every live dish; POST adds one (201) |
| PATCH, DELETE | `/admin/menu/{id}` | staff | PATCH changes only the fields sent; DELETE removes the dish from the menu (204) |

Auth is `Authorization: Bearer <token>` (HS256, 24 h). The two event streams also accept
`?token=`, because the browser's `EventSource` cannot send headers. A stream that falls behind
receives `resync` and should refetch. A stream ends when its token expires; reconnecting with
that token is then a 401.

Demo staff see and change only orders placed by demo customers. Menu changes are public, and an
hourly job puts the seed menu back (`menu_item_seeds`) and purges expired demo accounts.

## Architecture

- `src/features/<feature>/`: one folder per feature (`auth`, `menu`, `cart`, `orders`, `favorites`), each with
  `mod.rs` (routes), `handlers.rs` (HTTP), `model.rs` (DTOs and validation), `repository.rs` (SQL).
- `src/shared/`: config (validated at startup), `AppError` (the JSON error type), app state,
  the `AppJson` extractor, the order event bus (`events.rs`) and the hourly job (`jobs.rs`).
- `migrations/`: sqlx migrations, embedded in the binary and applied at startup.
- Passwords are hashed with argon2id. Prices are always read from `menu_items`, never from the
  client. Checkout locks the cart row, so a double submit creates one order.

## Known limits

- Single instance: live updates use an in-process broadcast channel, so a second instance would
  not see the first one's events. A client that falls behind gets a `resync` event and refetches.
- The event streams take the token in the URL, so it can appear in proxy or access logs.
- The web app keeps the token in `localStorage`, which is simpler than cross-site cookies between
  Vercel and Render, at the cost of exposure to XSS.

Deploying: [DEPLOY.md](DEPLOY.md).
