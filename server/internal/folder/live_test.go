package folder

import (
	"bytes"
	"database/sql"
	"encoding/binary"
	"fmt"
	"maps"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"sync"
	"testing"
	"time"

	"github.com/tekne-studio/planet/server/internal/store"
)

// Rows of the world these tests write to, and how many one write changes.
const (
	kept    = 4000
	changed = 20
)

// round is one write of a world that never rests: rows here and there, each
// of another length than before, so the file's pages split, go and come back.
// The first row says which write was the last.
func round(n int) []store.Write {
	writes := []store.Write{{Key: []byte("last"), Value: fmt.Append(nil, n)}}
	for i := range changed {
		row := uint32((n*7919 + i) % kept * 2654435761)
		writes = append(writes, store.Write{
			Key:    binary.BigEndian.AppendUint32(nil, row),
			Value:  bytes.Repeat([]byte{byte(n)}, 200+(n*37+i*13)%3000),
			Forget: (n+i)%5 == 0,
		})
	}
	return writes
}

// TestAWorldThatWrites is no test: it is the world the others copy, a process
// of its own as a running one is, since SQLite's locks are between processes.
func TestAWorldThatWrites(t *testing.T) {
	dir := os.Getenv("WRITES_TO")
	if dir == "" {
		t.Skip("run by the tests of a copy")
	}
	world := store.Open(dir)
	for n := 1; ; n++ {
		if err := world.Apply("build", round(n)); err != nil {
			fmt.Println("refused:", err)
			os.Exit(1)
		}
	}
}

// aWorld is a folder whose build holds enough to take a while to read.
func aWorld(t *testing.T) string {
	t.Helper()
	dir := t.TempDir()
	world := store.Open(dir)
	var writes []store.Write
	for n := range kept {
		key := binary.BigEndian.AppendUint32(nil, uint32(n*2654435761))
		writes = append(writes, store.Write{Key: key, Value: make([]byte, 1500)})
	}
	if err := world.Apply("build", append(writes, round(0)...)); err != nil {
		t.Fatal(err)
	}
	if err := world.Close(); err != nil {
		t.Fatal(err)
	}
	return dir
}

// last is the write a world's file ends at.
func last(t *testing.T, dir string) int {
	t.Helper()
	world := store.Open(dir)
	defer world.Close()
	value, _, err := world.Get("build", []byte("last"))
	if err != nil {
		t.Fatal(err)
	}
	n, err := strconv.Atoi(string(value))
	if err != nil {
		t.Fatal(err)
	}
	return n
}

// whole fails unless a copy is a database SQLite finds no fault in, holding
// every row of the last write it ends at. It returns that write.
func whole(t *testing.T, dir string) int {
	t.Helper()
	db, err := sql.Open("sqlite", filepath.Join(dir, "build.sqlite"))
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	var found string
	if err := db.QueryRow(`PRAGMA integrity_check`).Scan(&found); err != nil || found != "ok" {
		t.Fatalf("the copy is a torn database: %.200s %v", found, err)
	}
	n := last(t, dir)
	world := store.Open(dir)
	defer world.Close()
	for _, write := range round(n) {
		value, there, err := world.Get("build", write.Key)
		if err != nil || there == write.Forget || there && !bytes.Equal(value, write.Value) {
			t.Fatalf("write %d is in the copy by half: %x %v", n, write.Key, err)
		}
	}
	return n
}

func TestAWorldIsCopiedWholeWhileItWrites(t *testing.T) {
	from := aWorld(t)
	var said bytes.Buffer
	world := exec.Command(os.Args[0], "-test.run=^TestAWorldThatWrites$")
	world.Env = append(os.Environ(), "WRITES_TO="+from)
	world.Stdout = &said
	if err := world.Start(); err != nil {
		t.Fatal(err)
	}
	stop := sync.OnceFunc(func() {
		_ = world.Process.Kill()
		_ = world.Wait()
	})
	defer stop()
	for deadline := time.Now().Add(time.Minute); last(t, from) == 0; {
		if time.Now().After(deadline) {
			t.Fatal("the world never wrote")
		}
	}

	before := 0
	for n := range 20 {
		to := filepath.Join(t.TempDir(), "next world")
		if err := Copy(from, to); err != nil {
			t.Fatalf("copy %d: %v", n, err)
		}
		now := whole(t, to)
		if held := bytesOf(t, to); len(held) != 1 {
			t.Fatalf("the copy is one file and no journal: %d", len(held))
		}
		if now < before {
			t.Fatalf("a later copy holds an earlier world: %d after %d", now, before)
		}
		before = now
	}
	if before == last(t, from) {
		t.Fatal("the world stopped writing under the copies")
	}
	stop()
	if bytes.Contains(said.Bytes(), []byte("refused")) {
		t.Fatalf("a copy cost the world a write: %s", said.Bytes())
	}
}

func TestAWorldThatDiedWritingIsCopiedWhole(t *testing.T) {
	running := aWorld(t)
	db, err := sql.Open("sqlite", filepath.Join(running, "build.sqlite"))
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	db.SetMaxOpenConns(1)
	// A write too large for the memory it is given is on the disk in part
	// before it ends.
	if _, err := db.Exec(`PRAGMA cache_size = 10; BEGIN; UPDATE kept SET value = zeroblob(900)`); err != nil {
		t.Fatal(err)
	}
	// What the disk holds if the box loses its power here.
	from := t.TempDir()
	for _, name := range []string{"build.sqlite", "build.sqlite-journal"} {
		if err := copyFile(filepath.Join(running, name), filepath.Join(from, name)); err != nil {
			t.Fatal(err)
		}
	}
	before := bytesOf(t, from)

	to := filepath.Join(t.TempDir(), "next")
	if err := Copy(from, to); err != nil {
		t.Fatal(err)
	}
	if n := whole(t, to); n != 0 {
		t.Fatalf("the copy is the world before the write that never ended: %d", n)
	}
	if held := bytesOf(t, to); len(held) != 1 {
		t.Fatalf("the copy is one file and no journal: %d", len(held))
	}
	if !maps.EqualFunc(before, bytesOf(t, from), bytes.Equal) {
		t.Fatal("the source is only read")
	}
}

func TestAFileThatOnlyEndsAsAnOwnersGoesAsItIs(t *testing.T) {
	from := aWorld(t)
	for _, name := range []string{"._build.sqlite", "._build.sqlite-journal"} {
		if err := os.WriteFile(filepath.Join(from, name), []byte("no database"), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	// An owner's file made and not yet written to.
	if err := os.WriteFile(filepath.Join(from, "chat.sqlite"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	to := filepath.Join(t.TempDir(), "next")
	if err := Copy(from, to); err != nil {
		t.Fatal(err)
	}
	whole(t, to)
	held := bytesOf(t, to)
	if string(held["._build.sqlite"]) != "no database" || string(held["._build.sqlite-journal"]) != "no database" {
		t.Fatalf("a file no owner keeps goes byte by byte: %q", held["._build.sqlite"])
	}
	next := store.Open(to)
	defer next.Close()
	if rows, err := next.Scan("chat", nil); err != nil || len(rows) != 0 {
		t.Fatalf("an owner that kept nothing keeps nothing in the copy: %v %v", rows, err)
	}
}

// bytesOf is every file of a folder.
func bytesOf(t *testing.T, dir string) map[string][]byte {
	t.Helper()
	entries, err := os.ReadDir(dir)
	if err != nil {
		t.Fatal(err)
	}
	held := map[string][]byte{}
	for _, entry := range entries {
		if held[entry.Name()], err = os.ReadFile(filepath.Join(dir, entry.Name())); err != nil {
			t.Fatal(err)
		}
	}
	return held
}
