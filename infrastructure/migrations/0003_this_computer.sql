-- The id of the computer lazymum runs on, a single row created on first use.

CREATE TABLE this_computer (
    id INTEGER PRIMARY KEY NOT NULL CHECK (id = 1),
    computer_id TEXT NOT NULL
);
