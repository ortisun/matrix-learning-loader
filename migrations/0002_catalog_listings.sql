CREATE SCHEMA catalog;
CREATE TABLE catalog.program (
    program_id text PRIMARY KEY CHECK (program_id <> ''),
    name text NOT NULL CHECK (name <> ''),
    listed boolean NOT NULL DEFAULT false
);
