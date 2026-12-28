package api

import (
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"testing"
)

func TestSpacesServeThePageAndNoWorld(t *testing.T) {
	dir := t.TempDir()
	if err := os.WriteFile(filepath.Join(dir, "alone.html"), []byte("the page"), 0o644); err != nil {
		t.Fatal(err)
	}
	web := httptest.NewServer(Spaces("https://mundos.example", dir))
	t.Cleanup(web.Close)

	if status, said := call(t, "GET", web.URL+"/api/spaces", "", nil); status != http.StatusOK || said["mundos"] != "https://mundos.example" {
		t.Errorf("/api/spaces answered %d, %v", status, said)
	}
	for _, route := range []string{"/api/world", "/api/socket", "/api/me", "/files/a.png"} {
		if status, _ := call(t, "GET", web.URL+route, "", nil); status != http.StatusNotFound {
			t.Errorf("GET %s answered %d: no world is here", route, status)
		}
	}
	for _, route := range []string{"/api/world", "/api/enter", "/api/files"} {
		if status, _ := call(t, "POST", web.URL+route, "", nil); status != http.StatusNotFound {
			t.Errorf("POST %s answered %d: no world is here", route, status)
		}
	}

	page, err := http.Get(web.URL + "/alone?space=a1")
	if err != nil {
		t.Fatal(err)
	}
	defer page.Body.Close()
	if body, _ := io.ReadAll(page.Body); string(body) != "the page" {
		t.Errorf("/alone answered %d, %q", page.StatusCode, body)
	}

	still := &http.Client{CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	front, err := still.Get(web.URL + "/")
	if err != nil {
		t.Fatal(err)
	}
	defer front.Body.Close()
	if to := front.Header.Get("Location"); to != "https://mundos.example/spaces" {
		t.Errorf("/ leads to %q", to)
	}
}
