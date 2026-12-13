-- Temporary accounts made by the demo buttons. They have no usable password and
-- are purged a day after they are created (see src/shared/jobs.rs).
ALTER TABLE users ADD COLUMN is_demo boolean NOT NULL DEFAULT false;
CREATE INDEX users_demo_created_at_idx ON users (created_at) WHERE is_demo;
