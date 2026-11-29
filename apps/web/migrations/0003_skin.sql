-- One skin per Better Auth user. A missing row means steve / classic.
CREATE TABLE skin (
  user_id TEXT PRIMARY KEY NOT NULL REFERENCES "user"(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('steve', 'alex', 'custom')),
  model TEXT NOT NULL CHECK (model IN ('classic', 'slim')),
  image_hash TEXT,
  updated_at INTEGER NOT NULL,
  CHECK (
    (kind = 'steve' AND model = 'classic' AND image_hash IS NULL) OR
    (kind = 'alex' AND model = 'slim' AND image_hash IS NULL) OR
    (kind = 'custom' AND image_hash IS NOT NULL AND length(image_hash) = 64
      AND image_hash NOT GLOB '*[^0-9a-f]*')
  )
);
CREATE INDEX skin_image_hash ON skin(image_hash) WHERE image_hash IS NOT NULL;
