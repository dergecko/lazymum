-- Aggregates are stored as JSON documents written by the adapter. Columns exist only where queries need them.

CREATE TABLE plans (
    id TEXT PRIMARY KEY NOT NULL,
    document TEXT NOT NULL
);

CREATE TABLE backup_places (
    id TEXT PRIMARY KEY NOT NULL,
    document TEXT NOT NULL
);

CREATE TABLE execution_records (
    id TEXT PRIMARY KEY NOT NULL,
    plan_id TEXT NOT NULL,
    -- The destination's place, NULL for skipped runs of a whole plan.
    destination_place_id TEXT,
    -- The folder inside the place, NULL for the place itself.
    destination_subfolder TEXT,
    -- Nanoseconds since the Unix epoch, so records sort exactly.
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    document TEXT NOT NULL
);

CREATE INDEX execution_records_by_plan
    ON execution_records (plan_id, started_at DESC, id DESC);

CREATE INDEX execution_records_unfinished
    ON execution_records (id)
    WHERE finished_at IS NULL;

-- The id of the computer lazymum runs on, a single row created on first use.
CREATE TABLE this_computer (
    id INTEGER PRIMARY KEY NOT NULL CHECK (id = 1),
    computer_id TEXT NOT NULL
);
