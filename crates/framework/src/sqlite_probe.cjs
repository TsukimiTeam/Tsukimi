const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const sqlite = require('./node_sqlite3.node');
Object.setPrototypeOf(sqlite.Database.prototype, EventEmitter.prototype);
Object.setPrototypeOf(sqlite.Statement.prototype, EventEmitter.prototype);

function check(error) {
    if (error) throw error;
}

const database = new sqlite.Database(':memory:', sqlite.OPEN_READWRITE | sqlite.OPEN_CREATE, error => {
    check(error);
    const statement = new sqlite.Statement(database, 'SELECT ? AS value, sqlite_version() AS version', check);
    statement.get('月见 SQLite', (queryError, row) => {
        check(queryError);
        assert.equal(row.value, '月见 SQLite');
        statement.finalize(finalizeError => {
            check(finalizeError);
            database.close(closeError => {
                check(closeError);
                process.stdout.write(row.version);
            });
        });
    });
});
