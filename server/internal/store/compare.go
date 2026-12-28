package store

import (
	"bytes"
	"context"
	"database/sql"
	"errors"
	"os"

	"modernc.org/sqlite"
	sqlite3 "modernc.org/sqlite/lib"
)

// Fault is why a file could not be compared; empty when it could.
type Fault string

const (
	// Missing: the folder holds no such file.
	Missing Fault = "missing"
	// Unfinished: its world died writing, or writes and gives no turn.
	Unfinished Fault = "unfinished"
	// Torn: SQLite finds a fault in it.
	Torn Fault = "torn"
	// Unreadable: anything else.
	Unreadable Fault = "unreadable"
)

// Side is what one of two files holds.
type Side struct {
	Fault Fault `json:"fault"`
	Rows  int   `json:"rows"`
}

// Difference is what sets the copy of an owner's file apart from its source,
// in rows. A side at fault, but for a missing one, leaves them uncounted.
type Difference struct {
	Same    bool `json:"same"`
	Source  Side `json:"source"`
	Copy    Side `json:"copy"`
	Lost    int  `json:"lost"`
	Changed int  `json:"changed"`
	New     int  `json:"new"`
}

// Compare says what sets a copy of an owner's file apart from its source.
// Both are only read, each as it is at one moment, with one row of each in
// memory at a time. A file only the copy has is no difference: a newer world
// may keep what an older one did not.
//
// Both are of worlds that are stopped: a file is held while it is read, and a
// world that runs on it gives up a write it cannot make in 5 seconds, so the
// edit is refused.
func Compare(source, copied string) Difference {
	a, b := read(source), read(copied)
	defer a.close()
	defer b.close()

	var d Difference
	a.next()
	b.next()
	for a.on || b.on {
		order := bytes.Compare(a.key, b.key)
		switch {
		case !b.on || a.on && order < 0:
			d.Lost++
			a.next()
		case !a.on || order > 0:
			d.New++
			b.next()
		default:
			if !bytes.Equal(a.value, b.value) {
				d.Changed++
			}
			a.next()
			b.next()
		}
	}
	d.Source, d.Copy = a.Side, b.Side
	if a.broken() || b.broken() {
		d.Lost, d.Changed, d.New = 0, 0, 0
	}
	born := a.Fault == Missing && b.Fault == ""
	d.Same = born || a.Fault == "" && b.Fault == "" && d.Lost+d.Changed+d.New == 0
	return d
}

// reading walks a file's rows in the order of their keys, in one transaction
// that began by asking SQLite whether the file is whole.
type reading struct {
	Side
	db   *sql.DB
	tx   *sql.Tx
	rows *sql.Rows

	// The row it is at, while it is at one.
	on         bool
	key, value sql.RawBytes
}

func read(path string) *reading {
	r := &reading{}
	if _, err := os.Stat(path); err != nil {
		r.fail(err)
		return r
	}
	var err error
	if r.db, err = sql.Open("sqlite", uri(path)+"?mode=ro&_pragma=busy_timeout("+patience+")"); err != nil {
		r.fail(err)
		return r
	}
	if r.tx, err = r.db.BeginTx(context.Background(), &sql.TxOptions{ReadOnly: true}); err != nil {
		r.fail(err)
		return r
	}
	var found string
	if err := r.tx.QueryRow(`PRAGMA integrity_check(1)`).Scan(&found); err != nil {
		r.fail(err)
		return r
	}
	if found != "ok" {
		r.Fault = Torn
		return r
	}
	// An owner's file is made before its first row is.
	var made int
	if err := r.tx.QueryRow(`SELECT count(*) FROM sqlite_schema WHERE name = 'kept'`).Scan(&made); err != nil {
		r.fail(err)
		return r
	}
	if made == 0 {
		return r
	}
	if r.rows, err = r.tx.Query(`SELECT key, value FROM kept ORDER BY key`); err != nil {
		r.fail(err)
	}
	return r
}

// next goes to the next row, or past the last.
func (r *reading) next() {
	r.on = false
	if r.rows == nil || r.Fault != "" {
		return
	}
	if !r.rows.Next() {
		r.fail(r.rows.Err())
		return
	}
	if err := r.rows.Scan(&r.key, &r.value); err != nil {
		r.fail(err)
		return
	}
	r.on = true
	r.Rows++
}

func (r *reading) broken() bool { return r.Fault != "" && r.Fault != Missing }

// fail names what went wrong, if anything did.
func (r *reading) fail(err error) {
	var refused *sqlite.Error
	switch {
	case err == nil:
	case errors.Is(err, os.ErrNotExist):
		r.Fault = Missing
	case !errors.As(err, &refused):
		r.Fault = Unreadable
	case refused.Code() == sqlite3.SQLITE_READONLY_ROLLBACK, refused.Code()&0xff == sqlite3.SQLITE_BUSY:
		r.Fault = Unfinished
	case refused.Code()&0xff == sqlite3.SQLITE_CORRUPT, refused.Code()&0xff == sqlite3.SQLITE_NOTADB:
		r.Fault = Torn
	default:
		r.Fault = Unreadable
	}
}

func (r *reading) close() {
	if r.rows != nil {
		_ = r.rows.Close()
	}
	if r.tx != nil {
		_ = r.tx.Rollback()
	}
	if r.db != nil {
		_ = r.db.Close()
	}
}
