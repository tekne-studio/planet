package api

import (
	"io"
	"net/http"
)

// Spaces is the instance that serves the page a space opens in. A space is a
// build its owner keeps in mundos, and the page there reads it and saves it
// itself, so this holds nothing: no world, no socket, no file of anyone's.
// Its front page is mundos's, where a person's spaces are listed.
func Spaces(mundos, webDir string) http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /api/health", func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Cache-Control", "no-store")
		_, _ = io.WriteString(w, "ok\n")
	})
	mux.HandleFunc("GET /api/spaces", func(w http.ResponseWriter, _ *http.Request) {
		answer(w, http.StatusOK, struct {
			Mundos string `json:"mundos"`
		}{mundos})
	})
	mux.Handle("/api/", http.NotFoundHandler())
	mux.Handle("GET /{$}", http.RedirectHandler(mundos+"/spaces", http.StatusSeeOther))
	mux.Handle("/", frontEnd(webDir))
	return mux
}
