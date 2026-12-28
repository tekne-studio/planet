package store

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"io"
	"net/url"
	"os"
	"strings"

	"modernc.org/sqlite"
	sqlite3 "modernc.org/sqlite/lib"
)

const (
	extension = ".sqlite"
	// What SQLite adds to a file's name for its journal: the pages a
	// transaction changes as they were, there while it is written.
	journal = "-journal"
	// How long a copy waits for its turn between a world's writes.
	patience = "60000"
)

// IsFile says whether a file, by its path in a world folder, is an owner's,
// which only Copy copies whole. Another file that ends as one does is not:
// what a Mac's tar leaves beside each (`._cells.sqlite`) is no database.
func IsFile(name string) bool {
	owner, found := strings.CutSuffix(name, extension)
	return found && owned.MatchString(owner)
}

// IsJournal says whether it is the journal of an owner's file: a part of
// it, which Copy sees to.
func IsJournal(name string) bool {
	file, found := strings.CutSuffix(name, journal)
	return found && IsFile(file)
}

// Copy makes a new file of what an owner's holds at one moment, while a
// world may be writing to it. The source is only read, so it may sit on a
// read-only disk.
func Copy(from, to string) error {
	for {
		err := backup(from, to)
		var refused *sqlite.Error
		if !errors.As(err, &refused) || refused.Code() != sqlite3.SQLITE_READONLY_ROLLBACK {
			return err
		}
		// A world died writing, and only who may write puts its file right.
		// That is done on the copy, unless a world just did it.
		if done, err := recovered(from, to); done || err != nil {
			return err
		}
	}
}

// backup copies through SQLite's online backup, in one step: a write of the
// world waits for the whole of it, and a copy in many steps would begin again
// at each write between them.
func backup(from, to string) error {
	source, err := sql.Open("sqlite", uri(from)+"?mode=ro&_pragma=busy_timeout("+patience+")")
	if err != nil {
		return err
	}
	defer source.Close()
	conn, err := source.Conn(context.Background())
	if err != nil {
		return err
	}
	defer conn.Close()
	return conn.Raw(func(driver any) error {
		able, ok := driver.(interface {
			NewBackup(string) (*sqlite.Backup, error)
		})
		if !ok {
			return errors.New("store: this SQLite makes no backup")
		}
		copying, err := able.NewBackup(uri(to))
		if err != nil {
			return err
		}
		more, err := copying.Step(-1)
		if err == nil && more {
			err = errors.New("store: the backup ended before the file did")
		}
		return errors.Join(err, copying.Finish())
	})
}

// recovered copies the bytes of a file and of the journal a dead world left
// beside it, and has SQLite undo on the copy the write that never ended. A
// journal goes only once its file is right, so while the same one is still
// there the two copied belong together. False when it went meanwhile.
func recovered(from, to string) (bool, error) {
	left, err := os.Open(from + journal)
	if errors.Is(err, os.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	defer left.Close()
	if err := write(left, to+journal); err != nil {
		return false, err
	}
	source, err := os.Open(from)
	if err != nil {
		return false, err
	}
	defer source.Close()
	if err := write(source, to); err != nil {
		return false, err
	}
	if same, err := isAt(left, from+journal); err != nil || !same {
		return false, errors.Join(err, os.Remove(to), os.Remove(to+journal))
	}
	target, err := sql.Open("sqlite", uri(to))
	if err != nil {
		return false, err
	}
	// The first read is what undoes it.
	var tables int
	err = target.QueryRow(`SELECT count(*) FROM sqlite_schema`).Scan(&tables)
	return true, errors.Join(err, target.Close())
}

// isAt says whether an open file is still the one at a path.
func isAt(file *os.File, path string) (bool, error) {
	now, err := os.Stat(path)
	if errors.Is(err, os.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	was, err := file.Stat()
	return err == nil && os.SameFile(was, now), err
}

func write(source io.Reader, to string) error {
	target, err := os.Create(to)
	if err != nil {
		return err
	}
	_, err = io.Copy(target, source)
	return errors.Join(err, target.Sync(), target.Close())
}

// uri names a file to SQLite, whatever is in its path.
func uri(path string) string {
	return fmt.Sprintf("file:%s", (&url.URL{Path: path}).EscapedPath())
}
