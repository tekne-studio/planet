package api

import (
	"errors"
	"io"
	"log"
	"net/http"
	"os"
	"strconv"
	"strings"

	"github.com/tekne-studio/planet/server/internal/files"
	"github.com/tekne-studio/planet/server/internal/world"
)

// filesDir is where the world folder keeps its files.
const filesDir = "files"

// asset is what a kept file answers with: the name a record keeps.
type asset struct {
	Asset string `json:"asset"`
	Bytes int64  `json:"bytes"`
}

func named(kept files.Kept) asset {
	return asset{Asset: "asset://" + kept.Name, Bytes: kept.Bytes}
}

// upload takes a file from a session that may build: the body as it is, its
// kind read off its bytes. 201 with the asset's name, 200 when the world
// held it already. A file the judge refuses is never kept: 422, with the
// judge's code. A file the world holds is not judged again: it was when it
// was kept, and refusing it now would keep it all the same. A host that
// keeps the world's files and does not take this one says so, `not_now` or
// `full`, and nothing is kept.
func (s *Server) upload(w http.ResponseWriter, r *http.Request) {
	identity, may := s.may(w, r, world.LevelBuilder)
	if !may {
		return
	}
	content, err := io.ReadAll(http.MaxBytesReader(w, r.Body, files.Cap))
	var tooLarge *http.MaxBytesError
	switch {
	case errors.As(err, &tooLarge):
		fail(w, http.StatusRequestEntityTooLarge, "size")
		return
	case err != nil:
		fail(w, http.StatusBadRequest, "body")
		return
	}
	// A file takes as long to arrive as whoever sends it likes: the level is
	// the one held now that it is here.
	if _, may := s.may(w, r, world.LevelBuilder); !may {
		return
	}
	kind, known := files.Kind(content)
	if !known {
		fail(w, http.StatusUnsupportedMediaType, "kind")
		return
	}
	if s.judge != nil && !s.holds(content) {
		refused, err := s.judge.Judge(r.Context(), kind, content)
		switch {
		case err != nil:
			log.Printf("files: %v", err)
			fail(w, http.StatusInternalServerError, "fault")
			return
		case refused != "":
			log.Printf("a file of %d bytes, a %s, is refused, %s, from %q", len(content), kind, refused, identity.UserID)
			fail(w, http.StatusUnprocessableEntity, refused)
			return
		}
	}
	kept, held, err := s.files.Keep(r.Context(), content)
	switch {
	case errors.Is(err, files.ErrFull):
		log.Printf("a file of %d bytes from %q: %v", len(content), identity.UserID, err)
		fail(w, http.StatusInsufficientStorage, "full")
		return
	case errors.Is(err, files.ErrNotNow):
		log.Printf("a file of %d bytes from %q: %v", len(content), identity.UserID, err)
		fail(w, http.StatusServiceUnavailable, "not_now")
		return
	case err != nil:
		log.Printf("files: %v", err)
		fail(w, http.StatusInternalServerError, "unwritable")
		return
	}
	status := http.StatusCreated
	if held {
		status = http.StatusOK
	} else {
		log.Printf("the file %s is kept, %d bytes, by %q", kept.Name, kept.Bytes, identity.UserID)
	}
	answer(w, status, named(kept))
}

// maxPass is the longest pass a host gives.
const maxPass = 4 << 10

// bring takes a file by its name alone from a session that may build, for
// the world's host to copy from where the pass in the body says it is.
// `elsewhere` asks for the bytes: of a cartridge, which is judged by what it
// holds, and of a file the host does not have.
func (s *Server) bring(w http.ResponseWriter, r *http.Request) {
	identity, may := s.may(w, r, world.LevelBuilder)
	if !may {
		return
	}
	name := r.PathValue("name")
	pass, err := io.ReadAll(http.MaxBytesReader(w, r.Body, maxPass))
	if err != nil {
		fail(w, http.StatusBadRequest, "body")
		return
	}
	if strings.HasSuffix(name, "."+files.Cartridge) {
		fail(w, http.StatusConflict, "elsewhere")
		return
	}
	kept, err := s.files.Bring(r.Context(), name, string(pass))
	switch {
	case errors.Is(err, files.ErrNotThere):
		fail(w, http.StatusConflict, "elsewhere")
	case errors.Is(err, files.ErrFull):
		fail(w, http.StatusInsufficientStorage, "full")
	case err != nil:
		log.Printf("the file %s from %q: %v", name, identity.UserID, err)
		fail(w, http.StatusServiceUnavailable, "not_now")
	default:
		log.Printf("the file %s is brought, %d bytes, by %q", kept.Name, kept.Bytes, identity.UserID)
		answer(w, http.StatusCreated, named(kept))
	}
}

// holds says whether the world is known to hold these bytes: a file it only
// may find elsewhere is judged as a new one.
func (s *Server) holds(content []byte) bool {
	kept, err := files.Name(content)
	if err != nil {
		return false
	}
	return s.files.Holds(kept.Name)
}

// held lists the files the world holds, to a session that may build.
func (s *Server) held(w http.ResponseWriter, r *http.Request) {
	if _, may := s.may(w, r, world.LevelBuilder); !may {
		return
	}
	kept, err := s.files.List()
	if err != nil {
		log.Printf("files: %v", err)
		fail(w, http.StatusInternalServerError, "unreadable")
		return
	}
	assets := make([]asset, 0, len(kept))
	for _, each := range kept {
		assets = append(assets, named(each))
	}
	answer(w, http.StatusOK, assets)
}

// file serves one file the world holds, or says where it is read. Its name is
// its content, so a browser keeps it for good. A HEAD asks whether the world
// holds it, and what it weighs, and is answered here and never sent on: the place files are read
// from may remember for long that it lacks one that is about to come.
func (s *Server) file(w http.ResponseWriter, r *http.Request) {
	name := r.PathValue("name")
	place := s.files.Find(name)
	switch {
	case place.URL != "" && r.Method == http.MethodHead:
		if !s.files.Holds(name) {
			http.NotFound(w, r)
			return
		}
		if place.Bytes > 0 {
			w.Header().Set("Content-Length", strconv.FormatInt(place.Bytes, 10))
		}
		return
	case place.URL != "":
		// Not kept by the browser: the folder may hold the file tomorrow.
		w.Header().Set("Cache-Control", "no-store")
		http.Redirect(w, r, place.URL, http.StatusFound)
		return
	case place.Path == "":
		http.NotFound(w, r)
		return
	}
	file, err := os.Open(place.Path)
	if err != nil {
		http.NotFound(w, r)
		return
	}
	defer file.Close()
	info, err := file.Stat()
	if err != nil {
		http.NotFound(w, r)
		return
	}
	header := w.Header()
	header.Set("Content-Type", contentType(name))
	header.Set("Cache-Control", forGood)
	http.ServeContent(w, r, "", info.ModTime(), file)
}
