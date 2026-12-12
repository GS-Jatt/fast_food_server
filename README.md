# Fast Order API

REST API for [Fast Order](https://github.com/GS-Jatt/Fast-Order), a food-ordering web app for a
small local restaurant. Built with Rust, [axum](https://github.com/tokio-rs/axum) and Postgres.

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
| GET | `/orders/{id}` | owner | another user's order is 404 |

Auth is `Authorization: Bearer <token>` (HS256, 24 h).

## Architecture

- `src/features/<feature>/`: one folder per feature (`auth`, `menu`, `cart`, `orders`), each with
  `mod.rs` (routes), `handlers.rs` (HTTP), `model.rs` (DTOs and validation), `repository.rs` (SQL).
- `src/shared/`: config (validated at startup), `AppError` (the JSON error type), app state,
  and the `AppJson` extractor.
- `migrations/`: sqlx migrations, embedded in the binary and applied at startup.
- Passwords are hashed with argon2id. Prices are always read from `menu_items`, never from the
  client. Checkout locks the cart row, so a double submit creates one order.

## Known limits

- Single instance: live updates (coming next) use an in-process channel.
- The web app keeps the token in `localStorage`, which is simpler than cross-site cookies between
  Vercel and Render, at the cost of exposure to XSS.

Deploying: [DEPLOY.md](DEPLOY.md).
