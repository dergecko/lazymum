-- The user's preferences for lazymum itself, a single row.

CREATE TABLE user_preferences (
    id INTEGER PRIMARY KEY NOT NULL CHECK (id = 1),
    document TEXT NOT NULL
);
