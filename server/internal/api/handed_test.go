package api

import (
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/tekne-studio/planet/server/internal/fields"
	"github.com/tekne-studio/planet/server/internal/files"
	"github.com/tekne-studio/planet/server/internal/folder"
	"github.com/tekne-studio/planet/server/internal/world"
)

// A world whose host keeps its files, seen as a page sees it.
func TestAWorldWhoseHostKeepsItsFiles(t *testing.T) {
	var status atomic.Int32
	held := make(chan string, 8)
	host := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_, _ = io.Copy(io.Discard, r.Body)
		switch {
		case status.Load() != 0:
			w.WriteHeader(int(status.Load()))
		case r.Method == http.MethodPut:
			held <- r.URL.Path
			w.WriteHeader(http.StatusNoContent)
		default:
			_, _ = io.WriteString(w, "[]")
		}
	}))
	t.Cleanup(host.Close)
	kept, err := folder.Open(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	home := files.Home{Base: "https://files.example/w1", Keep: host.URL, Key: "k"}
	judge := &counted{}
	server, err := New(Config{DevLevel: world.LevelBuilder, Version: "test", Files: home}, kept, nil, fields.Open(carried), judge)
	if err != nil {
		t.Fatal(err)
	}
	web := httptest.NewServer(server.Handler())
	t.Cleanup(web.Close)
	server.Carry(t.Context())

	for code, want := range map[int32]string{502: "not_now", 507: "full"} {
		status.Store(code)
		if got, answer := post(t, web, "", []byte(model)); got < 500 || answer["error"] != want {
			t.Fatalf("a host that answers %d: %d %v", code, got, answer)
		}
		if held := heldBy(t, web); len(held) != 0 {
			t.Fatalf("nothing is kept: %v", held)
		}
	}
	bring := func(name string) (int, any) {
		response, err := http.Post(web.URL+"/api/files/"+name, "text/plain", strings.NewReader("a pass"))
		if err != nil {
			t.Fatal(err)
		}
		defer response.Body.Close()
		var answer map[string]any
		_ = json.NewDecoder(response.Body).Decode(&answer)
		return response.StatusCode, answer["error"]
	}
	hash := strings.Repeat("0", 64)
	for _, each := range []struct {
		host      int32
		name, why string
		code      int
	}{
		{403, hash + ".png", "elsewhere", 409},
		{405, hash + ".png", "elsewhere", 409},
		{502, hash + ".png", "not_now", 503},
		{507, hash + ".png", "full", 507},
		// Judged by what it holds: the host is not asked for one.
		{0, hash + ".wasm", "elsewhere", 409},
	} {
		status.Store(each.host)
		if code, why := bring(each.name); code != each.code || why != each.why {
			t.Fatalf("%s, brought from a host that answers %d: %d %v", each.name, each.host, code, why)
		}
	}
	status.Store(0)

	name := func() string {
		_, answer := post(t, web, "", []byte(model))
		return strings.TrimPrefix(answer["asset"].(string), "asset://")
	}()
	select {
	case path := <-held:
		if path != "/"+name {
			t.Fatalf("handed as %s", path)
		}
	case <-time.After(time.Second):
		t.Fatal("the host was handed nothing")
	}
	if judge.asked != 3 {
		t.Fatalf("each new try is judged before it is handed: %d", judge.asked)
	}

	response, err := http.Get(web.URL + "/api/world")
	if err != nil {
		t.Fatal(err)
	}
	var about map[string]any
	_ = json.NewDecoder(response.Body).Decode(&about)
	response.Body.Close()
	if about["files"] != home.Base {
		t.Fatalf("the page reads from there: %v", about["files"])
	}

	stay := &http.Client{CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	ask := func(method, name string) (int, string) {
		request, _ := http.NewRequest(method, web.URL+"/files/"+name, nil)
		response, err := stay.Do(request)
		if err != nil {
			t.Fatal(err)
		}
		response.Body.Close()
		return response.StatusCode, response.Header.Get("Location")
	}
	unknown := strings.Repeat("0", 64) + ".vox"
	if code, to := ask("GET", name); code != http.StatusFound || to != home.Base+"/"+name {
		t.Fatalf("a page with the old address is sent on: %d %s", code, to)
	}
	if code, to := ask("HEAD", name); code != http.StatusOK || to != "" {
		t.Fatalf("whether it is held is said here: %d %s", code, to)
	}
	if weighed, err := stay.Head(web.URL + "/files/" + name); err != nil || weighed.ContentLength != int64(len(model)) {
		t.Fatalf("and what it weighs, with none of its bytes: %v %v", weighed, err)
	}
	for _, method := range []string{"GET", "HEAD"} {
		if code, to := ask(method, unknown); code != http.StatusNotFound || to != "" {
			t.Fatalf("%s of a file there is not is never sent on: %d %s", method, code, to)
		}
	}
}
