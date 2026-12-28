package folder

import (
	"bytes"
	"database/sql"
	"fmt"
	"maps"
	"os"
	"os/exec"
	"path/filepath"
	"testing"
	"time"

	"github.com/tekne-studio/planet/server/internal/store"
)

// aCopy is a world with files beside its build, and the copy made of it.
func aCopy(t *testing.T) (from, to string) {
	t.Helper()
	from = aWorld(t)
	put(t, from, "world.json", "a recipe")
	put(t, from, "files/ab12.webp", "a picture")
	to = filepath.Join(t.TempDir(), "next world")
	if err := Copy(from, to); err != nil {
		t.Fatal(err)
	}
	return from, to
}

func put(t *testing.T, dir, name, what string) {
	t.Helper()
	path := filepath.Join(dir, name)
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(what), 0o644); err != nil {
		t.Fatal(err)
	}
}

func keep(t *testing.T, dir, owner string, writes ...store.Write) {
	t.Helper()
	world := store.Open(dir)
	defer world.Close()
	if err := world.Apply(owner, writes); err != nil {
		t.Fatal(err)
	}
}

func compared(t *testing.T, from, to string) Comparison {
	t.Helper()
	found, err := Compare(from, to)
	if err != nil {
		t.Fatal(err)
	}
	return found
}

// build is what a comparison says of the one owner these worlds have.
func build(t *testing.T, found Comparison) store.Difference {
	t.Helper()
	for _, owner := range found.Stores {
		if owner.Name == "build" {
			return owner.Difference
		}
	}
	t.Fatalf("the build was not compared: %+v", found)
	return store.Difference{}
}

func TestACopyIsTheSameAsItsWorld(t *testing.T) {
	from, to := aCopy(t)
	found := compared(t, from, to)
	d := build(t, found)
	if !found.Same || !d.Same || d.Source.Rows == 0 || d.Source != d.Copy {
		t.Fatalf("a whole copy differs: %+v", found)
	}
	if files := found.Files; !files.Same || files.Source != 2 || files.Copy != 2 || files.Differ == nil {
		t.Fatalf("its files differ: %+v", files)
	}
}

func TestWhatIsNotTheSameIsCounted(t *testing.T) {
	from, to := aCopy(t)
	keep(t, from, "build", store.Write{Key: []byte("only here"), Value: []byte("a")})
	keep(t, to, "build",
		store.Write{Key: []byte("last"), Value: []byte("changed")},
		store.Write{Key: []byte("\x00first"), Value: []byte("new")},
		store.Write{Key: []byte("\xff\xff\xff\xff\xffend"), Value: []byte("new")})
	put(t, to, "files/ab12.webp", "a pictura")
	for n := range 30 {
		put(t, from, fmt.Sprintf("files/lost%02d", n), "gone")
	}

	found := compared(t, from, to)
	if d := build(t, found); found.Same || d.Same || d.Lost != 1 || d.Changed != 1 || d.New != 2 {
		t.Fatalf("one lost, one changed, two new: %+v", d)
	}
	files := found.Files
	if files.Same || files.Source != 32 || files.Copy != 2 || files.Differing != 31 || len(files.Differ) != named || files.Differ[0] != "files/ab12.webp" {
		t.Fatalf("31 differ, 20 named: %+v", files)
	}
}

func TestAStoreIsMissedInTheCopyAlone(t *testing.T) {
	from, to := aCopy(t)
	keep(t, to, "chat", store.Write{Key: []byte("a"), Value: []byte("b")})
	if found := compared(t, from, to); !found.Same || found.Stores[1].Source.Fault != store.Missing || found.Stores[1].New != 1 {
		t.Fatalf("a newer world keeps what an older one did not: %+v", found)
	}
	if found := compared(t, to, from); found.Same || found.Stores[1].Copy.Fault != store.Missing || found.Stores[1].Lost != 1 {
		t.Fatalf("a store the copy lacks is lost: %+v", found)
	}
}

func TestATornCopyIsNeverTheSame(t *testing.T) {
	from, to := aCopy(t)
	path := filepath.Join(to, "build.sqlite")
	held, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	copy(held[len(held)/2:], bytes.Repeat([]byte{0xa5}, 8192))
	if err := os.WriteFile(path, held, 0o644); err != nil {
		t.Fatal(err)
	}
	d := build(t, compared(t, from, to))
	if d.Same || d.Copy.Fault != store.Torn || d.Source.Fault != "" || d.Lost != 0 {
		t.Fatalf("a torn copy: %+v", d)
	}
	put(t, to, "build.sqlite", "no database")
	if d := build(t, compared(t, from, to)); d.Same || d.Copy.Fault != store.Torn {
		t.Fatalf("no database at all: %+v", d)
	}
}

func TestAWorldThatDiedWritingIsUnfinished(t *testing.T) {
	from, to := aCopy(t)
	db, err := sql.Open("sqlite", filepath.Join(from, "build.sqlite"))
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	db.SetMaxOpenConns(1)
	if _, err := db.Exec(`PRAGMA cache_size = 10; BEGIN; UPDATE kept SET value = zeroblob(900)`); err != nil {
		t.Fatal(err)
	}
	died := t.TempDir()
	put(t, died, "world.json", "a recipe")
	for _, name := range []string{"build.sqlite", "build.sqlite-journal"} {
		if err := copyFile(filepath.Join(from, name), filepath.Join(died, name)); err != nil {
			t.Fatal(err)
		}
	}
	before := bytesOf(t, died)
	if d := build(t, compared(t, died, to)); d.Same || d.Source.Fault != store.Unfinished {
		t.Fatalf("a write that never ended: %+v", d)
	}
	if !maps.EqualFunc(before, bytesOf(t, died), bytes.Equal) {
		t.Fatal("a comparison only reads")
	}
}

func TestACopyIsComparedWhileItRuns(t *testing.T) {
	from, to := aCopy(t)
	var said bytes.Buffer
	world := exec.Command(os.Args[0], "-test.run=^TestAWorldThatWrites$")
	world.Env = append(os.Environ(), "WRITES_TO="+to)
	world.Stdout = &said
	if err := world.Start(); err != nil {
		t.Fatal(err)
	}
	defer func() {
		_ = world.Process.Kill()
		_ = world.Wait()
		if bytes.Contains(said.Bytes(), []byte("refused")) {
			t.Errorf("a comparison cost the world a write: %s", said.Bytes())
		}
	}()
	for deadline := time.Now().Add(time.Minute); last(t, to) == 0; {
		if time.Now().After(deadline) {
			t.Fatal("the world never wrote")
		}
	}
	for range 10 {
		if d := build(t, compared(t, from, to)); d.Same || d.Copy.Fault != "" || d.Changed == 0 {
			t.Fatalf("a world that writes is read between two writes: %+v", d)
		}
	}
}

func TestAFolderWithNoWorldIsNotCompared(t *testing.T) {
	from, _ := aCopy(t)
	outside := filepath.Dir(from)
	for _, pair := range [][2]string{{t.TempDir(), from}, {t.TempDir(), t.TempDir()}, {outside, outside}, {from, "nowhere"}} {
		if found, err := Compare(pair[0], pair[1]); err == nil {
			t.Fatalf("nothing to compare: %+v", found)
		}
	}
	if found := compared(t, from, t.TempDir()); found.Same || found.Files.Differing != 2 {
		t.Fatalf("a copy that holds nothing lost it all: %+v", found)
	}
}

func TestLargeFilesAreReadToTheirEnd(t *testing.T) {
	from, to := aCopy(t)
	for _, size := range []int{64 << 10, 64<<10 + 1, 200_000} {
		what := bytes.Repeat([]byte("a"), size)
		put(t, from, "files/big", string(what))
		put(t, to, "files/big", string(what))
		if found := compared(t, from, to); !found.Same {
			t.Fatalf("%d bytes alike: %+v", size, found.Files)
		}
		what[size-1] = 'b'
		put(t, to, "files/big", string(what))
		if found := compared(t, from, to); found.Same {
			t.Fatalf("the last of %d bytes differs", size)
		}
	}
}
