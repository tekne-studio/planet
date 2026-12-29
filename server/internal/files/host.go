package files

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"net/http"
	"os"
	"sort"
	"sync"
	"time"
)

const (
	// How many files are handed at once: the rest wait here, and whoever
	// sent one waits with it.
	atOnce = 2
	// How long the host has to answer, and what each byte of a file adds to
	// that: it hands the file on before it answers, and tries more than once.
	patience = 45 * time.Second
	perByte  = 20 * time.Microsecond
	// The wait before the folder is carried again after a try that failed,
	// twice as long each time up to the longest.
	firstWait   = 15 * time.Second
	longestWait = 5 * time.Minute
	// What a list of files may weigh: over a hundred thousand of them.
	maxList = 16 << 20
)

// Host is a world whose host keeps its files: each is handed over as it
// comes, and is kept once the host says so. What the world's folder already
// holds, and what its version carries, [Host.Carry] hands over; until all of
// it is there, the world serves its files itself.
type Host struct {
	folder *Files
	home   Home
	client *http.Client
	turns  chan struct{}

	mu sync.Mutex
	// The files the host is known to hold. Another copy of this world may
	// have handed it more since the list was read.
	there map[string]int64
	// The host's list was read: until then nobody can say what it lacks.
	listed bool
	// Everything the folder holds is with the host.
	whole bool
}

func newHost(folder *Files, home Home) *Host {
	return &Host{
		folder: folder,
		home:   home,
		client: &http.Client{
			// The key goes to the address it was given for and to no other.
			CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse },
		},
		turns: make(chan struct{}, atOnce),
		there: map[string]int64{},
	}
}

// Keep hands bytes to the host, and says they are kept when it does. The
// folder takes no copy.
func (h *Host) Keep(ctx context.Context, content []byte) (Kept, bool, error) {
	kept, err := Name(content)
	if err != nil {
		return Kept{}, false, err
	}
	if h.has(kept.Name) {
		return kept, true, nil
	}
	select {
	case h.turns <- struct{}{}:
		defer func() { <-h.turns }()
	case <-ctx.Done():
		return Kept{}, false, ctx.Err()
	}
	answer, err := h.ask(ctx, http.MethodPut, under(h.home.Keep, kept.Name), content)
	if err != nil {
		return Kept{}, false, err
	}
	answer.Close()
	h.mu.Lock()
	defer h.mu.Unlock()
	h.there[kept.Name] = kept.Bytes
	return kept, false, nil
}

// Bring has the host copy a file it keeps for somebody else into this
// world's, by the pass it gave them, and says what it weighs. One the world
// holds already is asked of nobody.
func (h *Host) Bring(ctx context.Context, name, pass string) (Kept, error) {
	if !named.MatchString(name) {
		return Kept{}, ErrNotThere
	}
	if h.Holds(name) {
		return Kept{Name: name, Bytes: h.weight(name)}, nil
	}
	select {
	case h.turns <- struct{}{}:
		defer func() { <-h.turns }()
	case <-ctx.Done():
		return Kept{}, ctx.Err()
	}
	answer, err := h.ask(ctx, http.MethodPost, under(h.home.Keep, name), []byte(pass))
	if err != nil {
		return Kept{}, err
	}
	defer answer.Close()
	var said struct {
		Bytes int64 `json:"bytes"`
	}
	if err := json.NewDecoder(io.LimitReader(answer, 1<<10)).Decode(&said); err != nil || said.Bytes <= 0 {
		return Kept{}, fmt.Errorf("%w: it does not say what %s weighs", ErrNotNow, name)
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	h.there[name] = said.Bytes
	return Kept{Name: name, Bytes: said.Bytes}, nil
}

// weight is what a file the world holds weighs: 0 for one nobody can say.
func (h *Host) weight(name string) int64 {
	if path, held := h.folder.Path(name); held {
		if info, err := os.Stat(path); err == nil {
			return info.Size()
		}
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	return h.there[name]
}

// Holds says whether the folder has a named file or the host is known to.
func (h *Host) Holds(name string) bool {
	_, held := h.folder.Path(name)
	return held || h.has(name)
}

// Find is where a file is read: in the folder, for one it holds, and else at
// the address the host's files are read from. A name the host's list lacks is
// nowhere, so that address is never asked for a file that may come later,
// and never remembers it as missing. Before the list is read nobody can say,
// and the reader is sent there unseen: a world that starts while its host is
// down still shows what it handed over before.
func (h *Host) Find(name string) Place {
	if path, held := h.folder.Path(name); held {
		return Place{Path: path}
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	if size, there := h.there[name]; there || (!h.listed && named.MatchString(name)) {
		return Place{URL: under(h.home.Base, name), Bytes: size}
	}
	return Place{}
}

// List is what the host is known to hold and what the folder does.
func (h *Host) List() ([]Kept, error) {
	kept, err := h.folder.List()
	if err != nil {
		return nil, err
	}
	inFolder := make(map[string]bool, len(kept))
	for _, each := range kept {
		inFolder[each.Name] = true
	}
	h.mu.Lock()
	for name, size := range h.there {
		if !inFolder[name] {
			kept = append(kept, Kept{Name: name, Bytes: size})
		}
	}
	h.mu.Unlock()
	sort.Slice(kept, func(i, j int) bool { return kept[i].Name < kept[j].Name })
	return kept, nil
}

// Base is the world's own route until the host holds everything the folder
// does, and then the address its files are read from. A page that asked
// before goes on by the route.
func (h *Host) Base() string {
	h.mu.Lock()
	defer h.mu.Unlock()
	if h.whole {
		return h.home.Base
	}
	return Route
}

// Carry hands the host every file of the folder that it lacks, and tries
// until it holds them all or ctx ends. The folder keeps its own. A start cut
// short goes on from the host's list.
func (h *Host) Carry(ctx context.Context) {
	h.carry(ctx, firstWait)
}

func (h *Host) carry(ctx context.Context, wait time.Duration) {
	for {
		sent, err := h.pass(ctx)
		if err == nil {
			log.Printf("files: the host holds every file of the folder, %d handed over now", sent)
			return
		}
		if ctx.Err() != nil {
			return
		}
		log.Printf("files: %d handed over, and the folder still serves them all: %v. Again in %s", sent, err, wait)
		select {
		case <-ctx.Done():
			return
		case <-time.After(wait):
		}
		wait = min(2*wait, longestWait)
	}
}

// pass reads the host's list and hands over what it lacks, going on past a
// file that fails. It says how many went, and the first failure.
func (h *Host) pass(ctx context.Context) (int, error) {
	if err := h.list(ctx); err != nil {
		return 0, err
	}
	kept, err := h.folder.List()
	if err != nil {
		return 0, err
	}
	sent := 0
	var failed error
	for _, each := range kept {
		if h.has(each.Name) {
			continue
		}
		if err := h.hand(ctx, each.Name); err != nil {
			if errors.Is(err, ErrNotNow) || errors.Is(err, ErrFull) || ctx.Err() != nil {
				return sent, err
			}
			failed = errors.Join(failed, err)
			continue
		}
		sent++
	}
	if failed == nil {
		h.mu.Lock()
		h.whole = true
		h.mu.Unlock()
	}
	return sent, failed
}

// hand gives the host one file of the folder, under the name it has there: a
// file whose bytes changed on the disk is not that file, and is not sent.
func (h *Host) hand(ctx context.Context, name string) error {
	path, held := h.folder.Path(name)
	if !held {
		return fmt.Errorf("files: %s left the folder", name)
	}
	content, err := os.ReadFile(path)
	if err != nil {
		return fmt.Errorf("files: %w", err)
	}
	if earned, err := Name(content); err != nil || earned.Name != name {
		return fmt.Errorf("files: the bytes of %s are not the ones it is named by", name)
	}
	_, _, err = h.Keep(ctx, content)
	return err
}

// list reads what the host holds of this world.
func (h *Host) list(ctx context.Context) error {
	body, err := h.ask(ctx, http.MethodGet, h.home.Keep, nil)
	if err != nil {
		return err
	}
	defer body.Close()
	var said []struct {
		Name  string `json:"name"`
		Bytes int64  `json:"bytes"`
	}
	if err := json.NewDecoder(io.LimitReader(body, maxList)).Decode(&said); err != nil {
		return fmt.Errorf("%w: its list does not read", ErrNotNow)
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	for _, each := range said {
		if named.MatchString(each.Name) {
			h.there[each.Name] = each.Bytes
		}
	}
	h.listed = true
	return nil
}

func (h *Host) has(name string) bool {
	h.mu.Lock()
	defer h.mu.Unlock()
	_, there := h.there[name]
	return there
}

// ask is one request to the host, and its answer's body when it did as asked.
// An error says the status alone: what the host writes back is not repeated.
func (h *Host) ask(ctx context.Context, method, address string, content []byte) (io.ReadCloser, error) {
	ctx, cancel := context.WithTimeout(ctx, patience+time.Duration(len(content))*perByte)
	request, err := http.NewRequestWithContext(ctx, method, address, bytes.NewReader(content))
	if err != nil {
		cancel()
		return nil, fmt.Errorf("files: %w", err)
	}
	request.Header.Set("Authorization", "Bearer "+h.home.Key)
	if method != http.MethodGet {
		// A body of no type is read as none by some servers.
		request.Header.Set("Content-Type", "application/octet-stream")
	}
	response, err := h.client.Do(request)
	if err != nil {
		cancel()
		return nil, fmt.Errorf("%w: %v", ErrNotNow, err)
	}
	switch {
	case response.StatusCode >= 200 && response.StatusCode < 300:
		return &answered{response.Body, cancel}, nil
	case response.StatusCode == http.StatusInsufficientStorage:
		err = ErrFull
	case method == http.MethodPost && response.StatusCode >= 400 && response.StatusCode < 500:
		// Not there, not this pass's, or a host that brings none.
		err = fmt.Errorf("%w: it answers %d", ErrNotThere, response.StatusCode)
	default:
		err = fmt.Errorf("%w: it answers %d", ErrNotNow, response.StatusCode)
	}
	response.Body.Close()
	cancel()
	return nil, err
}

// answered is a body whose request is let go of once it is read.
type answered struct {
	io.ReadCloser
	cancel context.CancelFunc
}

func (a *answered) Close() error {
	defer a.cancel()
	return a.ReadCloser.Close()
}
