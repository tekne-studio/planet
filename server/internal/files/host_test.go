package files

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"log"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"
)

const (
	key  = "w1.a-key-of-this-world"
	read = "https://files.example/w1"
)

// taker is a host that keeps a world's files, and fails as it is told to.
type taker struct {
	mu     sync.Mutex
	held   map[string][]byte
	status int
	// What it answers a list with, in place of what it holds.
	lies string
	puts int
	// How many requests it holds at once, and the most it ever did.
	now, most int
	slow      time.Duration
}

func (k *taker) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	k.mu.Lock()
	k.now++
	k.most = max(k.most, k.now)
	status, slow := k.status, k.slow
	k.mu.Unlock()
	defer func() {
		k.mu.Lock()
		k.now--
		k.mu.Unlock()
	}()
	body, _ := io.ReadAll(r.Body)
	time.Sleep(slow)
	if r.Header.Get("Authorization") != "Bearer "+key {
		w.WriteHeader(http.StatusUnauthorized)
		return
	}
	if status != 0 {
		w.WriteHeader(status)
		return
	}
	k.mu.Lock()
	defer k.mu.Unlock()
	if r.Method == http.MethodPut {
		k.puts++
		k.held[strings.TrimPrefix(r.URL.Path, "/keep/")] = body
		w.WriteHeader(http.StatusNoContent)
		return
	}
	if r.Method == http.MethodPost {
		if string(body) != "a pass" || r.Header.Get("Content-Type") == "" {
			w.WriteHeader(http.StatusForbidden)
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"bytes": 7})
		return
	}
	if k.lies != "" {
		_, _ = io.WriteString(w, k.lies)
		return
	}
	said := []map[string]any{}
	for name, content := range k.held {
		said = append(said, map[string]any{"name": name, "bytes": len(content)})
	}
	_ = json.NewEncoder(w).Encode(said)
}

func (k *taker) says(status int) {
	k.mu.Lock()
	defer k.mu.Unlock()
	k.status = status
}

func (k *taker) has(name string) bool {
	k.mu.Lock()
	defer k.mu.Unlock()
	_, held := k.held[name]
	return held
}

// told is a host over a folder that holds `content` already.
func told(t *testing.T, content ...[]byte) (*Host, *taker, string) {
	t.Helper()
	taker := &taker{held: map[string][]byte{}}
	web := httptest.NewServer(taker)
	t.Cleanup(web.Close)
	dir := filepath.Join(t.TempDir(), "files")
	alone, err := Open(dir, "")
	if err != nil {
		t.Fatal(err)
	}
	for _, each := range content {
		if _, _, err := alone.Keep(t.Context(), each); err != nil {
			t.Fatal(err)
		}
	}
	home, err := NewHome(read, web.URL+"/keep/", key)
	if err != nil {
		t.Fatal(err)
	}
	kept, err := At(dir, "", home)
	if err != nil {
		t.Fatal(err)
	}
	return kept.(*Host), taker, dir
}

func gif(text string) []byte { return []byte("GIF89a" + text) }

func nameOf(t *testing.T, content []byte) string {
	t.Helper()
	kept, err := Name(content)
	if err != nil {
		t.Fatal(err)
	}
	return kept.Name
}

func TestAFileHandedOverIsKeptByTheHostAlone(t *testing.T) {
	host, taker, dir := told(t)
	picture := gif("new")
	kept, held, err := host.Keep(t.Context(), picture)
	if err != nil || held || !bytes.Equal(taker.held[kept.Name], picture) {
		t.Fatalf("the host has the bytes under their name: %v %t %v", kept, held, err)
	}
	if _, held, err := host.Keep(t.Context(), picture); err != nil || !held || taker.puts != 1 {
		t.Fatalf("the same bytes are not sent again: %t %v, %d sent", held, err, taker.puts)
	}
	if left, _ := os.ReadDir(dir); len(left) != 0 {
		t.Fatalf("the folder takes no copy: %v", left)
	}
	if place := host.Find(kept.Name); place.URL != read+"/"+kept.Name || place.Path != "" {
		t.Fatalf("and it is read from the host's address: %+v", place)
	}
	if list, _ := host.List(); len(list) != 1 || list[0] != kept {
		t.Fatalf("the world holds it: %v", list)
	}
}

func TestAFileTheHostHasForSomebodyElseIsBroughtByAPass(t *testing.T) {
	host, taker, dir := told(t)
	name := nameOf(t, gif("a space's"))
	if _, err := host.Bring(t.Context(), name, "another pass"); !errors.Is(err, ErrNotThere) || host.Holds(name) {
		t.Fatalf("a pass the host refuses brings nothing: %v", err)
	}
	taker.says(http.StatusBadGateway)
	if _, err := host.Bring(t.Context(), name, "a pass"); !errors.Is(err, ErrNotNow) || host.Holds(name) {
		t.Fatalf("a host that is down is asked again: %v", err)
	}
	taker.says(0)
	kept, err := host.Bring(t.Context(), name, "a pass")
	if err != nil || kept.Bytes != 7 || !host.Holds(name) || taker.puts != 0 {
		t.Fatalf("it is held, and none of its bytes were sent: %v %v", kept, err)
	}
	if left, _ := os.ReadDir(dir); len(left) != 0 {
		t.Fatalf("the folder takes no copy: %v", left)
	}
	taker.says(http.StatusBadGateway)
	if again, err := host.Bring(t.Context(), name, "a pass"); err != nil || again != kept {
		t.Fatalf("one it holds is not asked for again: %v %v", again, err)
	}
	if _, err := host.Bring(t.Context(), "../x", "a pass"); !errors.Is(err, ErrNotThere) {
		t.Fatalf("a name that is no file's is asked of nobody: %v", err)
	}
}

func TestAHostThatDoesNotTakeAFileKeepsNothing(t *testing.T) {
	host, taker, dir := told(t)
	for status, want := range map[int]error{
		http.StatusBadGateway:          ErrNotNow,
		http.StatusServiceUnavailable:  ErrNotNow,
		http.StatusUnauthorized:        ErrNotNow,
		http.StatusFound:               ErrNotNow,
		http.StatusInsufficientStorage: ErrFull,
	} {
		taker.says(status)
		if _, _, err := host.Keep(t.Context(), gif("x")); !errors.Is(err, want) || strings.Contains(err.Error(), key) {
			t.Fatalf("%d is %v: %v", status, want, err)
		}
	}
	taker.says(0)
	late, cancel := context.WithTimeout(t.Context(), 20*time.Millisecond)
	defer cancel()
	taker.slow = 200 * time.Millisecond
	if _, _, err := host.Keep(late, gif("x")); !errors.Is(err, ErrNotNow) {
		t.Fatalf("one too slow did not take it: %v", err)
	}
	if left, _ := os.ReadDir(dir); len(left) != 0 || host.Holds(nameOf(t, gif("x"))) {
		t.Fatalf("nothing is held: %v", left)
	}
}

func TestTheFolderServesUntilTheHostHoldsItAll(t *testing.T) {
	one, two := gif("one"), gif("two")
	host, taker, dir := told(t, one, two)
	// The host has one of them already, from a start cut short.
	taker.held[nameOf(t, one)] = one

	taker.says(http.StatusServiceUnavailable)
	if _, err := host.pass(t.Context()); !errors.Is(err, ErrNotNow) || host.Base() != Route {
		t.Fatalf("with the host down the world serves its own: %v, %s", err, host.Base())
	}
	taker.says(0)
	if sent, err := host.pass(t.Context()); err != nil || sent != 1 {
		t.Fatalf("only what the host lacks is sent: %d %v", sent, err)
	}
	if host.Base() != read || !bytes.Equal(taker.held[nameOf(t, two)], two) {
		t.Fatalf("and then all is read from there: %s", host.Base())
	}
	if left, _ := os.ReadDir(dir); len(left) != 2 {
		t.Fatalf("the folder keeps its own: %v", left)
	}
	if place := host.Find(nameOf(t, one)); place.Path == "" {
		t.Fatalf("a page from before goes on by the folder: %+v", place)
	}
}

func TestAFileThatIsNotItsNameIsNeverSentAndHoldsTheSwitch(t *testing.T) {
	good := gif("good")
	host, taker, dir := told(t, good)
	hurt := strings.Repeat("0", 64) + ".gif"
	if err := os.WriteFile(filepath.Join(dir, hurt), gif("hurt"), 0o644); err != nil {
		t.Fatal(err)
	}
	if sent, err := host.pass(t.Context()); err == nil || sent != 1 || !taker.has(nameOf(t, good)) || taker.has(hurt) {
		t.Fatalf("the others go, and it does not: %d %v", sent, err)
	}
	if host.Base() != Route {
		t.Fatal("what the host lacks is still served by the world")
	}
}

func TestANameTheHostDoesNotListIsNowhere(t *testing.T) {
	host, taker, _ := told(t)
	unknown := strings.Repeat("a", 64) + ".png"
	// Nobody read a list yet: the reader is sent to look, and the question
	// whether the world holds it is not.
	if host.Find(unknown).URL == "" || host.Holds(unknown) {
		t.Fatal("before the list a reader is sent, and nothing is said to be held")
	}
	if host.Find("../world.json") != (Place{}) {
		t.Fatal("a name that is no file's goes nowhere")
	}
	taker.lies = `[{"name":"../../other/world.json","bytes":1},{"name":"` + strings.Repeat("b", 64) + `.png","bytes":2}]`
	if _, err := host.pass(t.Context()); err != nil {
		t.Fatal(err)
	}
	if host.Find(unknown) != (Place{}) {
		t.Fatal("after it, a name it lacks is nowhere")
	}
	if list, _ := host.List(); len(list) != 1 {
		t.Fatalf("and no name of another shape is believed: %v", list)
	}
	host, taker, _ = told(t)
	taker.lies = "<html>"
	if _, err := host.pass(t.Context()); !errors.Is(err, ErrNotNow) || host.Base() != Route {
		t.Fatalf("a list that does not read is none: %v", err)
	}
}

func TestFilesAreHandedTwoAtATime(t *testing.T) {
	host, taker, _ := told(t)
	taker.slow = 20 * time.Millisecond
	var all sync.WaitGroup
	for _, text := range []string{"a", "b", "c", "d", "e", "f"} {
		all.Go(func() {
			if _, _, err := host.Keep(t.Context(), gif(text)); err != nil {
				t.Error(err)
			}
		})
	}
	all.Wait()
	if taker.puts != 6 || taker.most > atOnce {
		t.Fatalf("%d sent, %d at once", taker.puts, taker.most)
	}
}

func TestCarryingGoesOnUntilTheHostAnswersAndSaysNoKey(t *testing.T) {
	var said bytes.Buffer
	log.SetOutput(&said)
	defer log.SetOutput(os.Stderr)
	host, taker, _ := told(t, gif("one"))
	taker.says(http.StatusBadGateway)
	done := make(chan struct{})
	go func() { host.carry(t.Context(), time.Millisecond); close(done) }()
	time.Sleep(30 * time.Millisecond)
	taker.says(0)
	select {
	case <-done:
	case <-time.After(5 * time.Second):
		t.Fatal("it never ended")
	}
	if host.Base() != read {
		t.Fatal("the host holds it all")
	}
	if strings.Contains(said.String(), key) || !strings.Contains(said.String(), "502") {
		t.Fatalf("the log says why, and no key: %s", said.String())
	}
}

// The way back: what is new stays in the folder, and what a host took before
// is still found.
func TestAWorldWhoseHostNoLongerTakesFilesKeepsThemAndReadsTheOldOnes(t *testing.T) {
	kept, err := At(filepath.Join(t.TempDir(), "files"), "", Home{Base: read})
	if err != nil {
		t.Fatal(err)
	}
	first, _, err := kept.Keep(t.Context(), gif("new"))
	if err != nil || kept.Find(first.Name).Path == "" || kept.Base() != Route {
		t.Fatalf("the folder keeps it: %v", err)
	}
	old := strings.Repeat("c", 64) + ".mp4"
	if kept.Find(old).URL != read+"/"+old || kept.Holds(old) {
		t.Fatal("a file of before is looked for there, and not said to be held")
	}
	if kept.Find("world.json") != (Place{}) {
		t.Fatal("a name that is no file's goes nowhere")
	}
}

func TestWhereFilesGoIsSaidWhole(t *testing.T) {
	const keep = "https://host.example/files"
	for _, good := range [][3]string{{}, {read}, {read + "/", keep, key}} {
		if _, err := NewHome(good[0], good[1], good[2]); err != nil {
			t.Fatalf("%v: %v", good, err)
		}
	}
	for _, bad := range [][3]string{
		{"", keep, key}, {read, keep, ""}, {read, "", key}, {"files.example"}, {"ftp://files.example"},
		{read, "https://someone:secret@example.com", key}, {read, keep + "?key=1", key},
	} {
		if _, err := NewHome(bad[0], bad[1], bad[2]); err == nil || strings.Contains(err.Error(), "secret") || strings.Contains(err.Error(), key) {
			t.Fatalf("%v: %v", bad, err)
		}
	}
}
