# Deployment

Production deployment guide for DuraDX.

## Prerequisites

- Linux server (Ubuntu 22.04+ recommended)
- PostgreSQL 14+ (or CockroachDB, SQLite for simpler setups)
- Rust toolchain (for building from source) or pre-built binary
- nginx (recommended for reverse proxy)
- PM2 or systemd (for process management)

## Build

### Backend (Rust)

```bash
# Build release binary
cargo build --release --bin duradx

# Binary at: target/release/duradx
```

### Console (SvelteKit)

```bash
cd duradx-console
pnpm install
VITE_API_ENDPOINT="https://your-domain.example.com/api" pnpm build
# Output: duradx-console/build/
```

## Deploy

### 1. Upload binaries

```bash
scp target/release/duradx <user>@<server-ip>:/opt/apps/duradx-server/duradx-server
scp -r duradx-console/build/ <user>@<server-ip>:/opt/apps/duradx-console/build/
```

### 2. Configure environment

Create `/opt/apps/duradx-server/.env`:

```bash
DURADX_DATABASE_URL=postgres://<db-user>:<password>@<db-host>:5432/duradx
DURADX_ADMIN_PORT=8034
RUST_LOG=info
```

### 3. PM2 process manager

Create `ecosystem.config.cjs`:

```javascript
module.exports = {
  apps: [{
    name: 'duradx_server',
    script: './duradx-server',
    cwd: '/opt/apps/duradx-server',
    args: 'start',
    env: {
      DURADX_DATABASE_URL: 'postgres://<db-user>:<password>@<db-host>:5432/duradx',
      DURADX_ADMIN_PORT: '8034',
      RUST_LOG: 'info'
    }
  }]
};
```

```bash
pm2 start ecosystem.config.cjs
pm2 save
```

### 4. Nginx reverse proxy

```nginx
server {
    listen 80;
    server_name your-domain.example.com;

    # API proxy
    location /api/ {
        rewrite ^/api/(.*) /$1 break;
        proxy_pass http://127.0.0.1:8034;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
    }

    # Console SPA
    location / {
        root /opt/apps/duradx-console/build;
        try_files $uri $uri/ /index.html;
    }
}
```

### 5. Verify

```bash
curl http://localhost:8034/duradx-healthz
# Should return JSON with status, executor_id, version
```

## Database Setup

DuraDX auto-runs migrations on startup. Ensure the database and schema exist:

```bash
psql -h <db-host> -U <db-user> -d duradx -c "CREATE SCHEMA IF NOT EXISTS duradx;"
```

## Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `DURADX_DATABASE_URL` | PostgreSQL connection string | required |
| `DURADX_ADMIN_PORT` | Admin API port | 3001 |
| `DURADX__APPVERSION` | Application version tag | auto |
| `DURADX__VMID` | Executor identifier | "local" |
| `RUST_LOG` | Log level | info |

## Cross-compilation (macOS to Linux)

```bash
# Install dependencies
brew install zig
cargo install cargo-zigbuild
rustup target add x86_64-unknown-linux-gnu

# Build
cargo zigbuild --release --target x86_64-unknown-linux-gnu --bin duradx
```
