-- Files attached to tasks. `data` is ciphertext: the uploader's device encrypts each file with a
-- fresh key that travels inside the task's sealed content, so the server never holds a key and
-- cannot tell what a file is. Deleting the project deletes its files.
CREATE TABLE files (
    id           INTEGER PRIMARY KEY,
    project_id   INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    uploader_id  INTEGER REFERENCES users(id) ON DELETE SET NULL,
    size         INTEGER NOT NULL,
    created_at   INTEGER NOT NULL,
    data         BLOB    NOT NULL
);
CREATE INDEX files_project ON files(project_id);
