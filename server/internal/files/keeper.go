package files

import (
	"context"
	"errors"
	"fmt"
	"net/url"
	"strings"
)

// Route is where a world serves its own files, and what `asset://` stands
// for when no other place does.
const Route = "/files"

// Why a file was not kept, when nothing is wrong with the file.
var (
	// ErrNotNow is a host that did not take it this time: another try may do.
	ErrNotNow = errors.New("files: the host does not take files now")
	// ErrFull is a host with no room, which another try does not mend.
	ErrFull = errors.New("files: the host has no room")
	// ErrNotThere is a file nobody but its sender has: its bytes are to be sent.
	ErrNotThere = errors.New("files: the host has no such file to bring")
)

// Keeper is where a world's files are kept: its own folder ([Files]), or its
// host ([Host]).
type Keeper interface {
	// Keep names bytes and keeps them, and says whether they were held
	// already. Once it answers, whoever reads the world finds the file.
	Keep(ctx context.Context, content []byte) (Kept, bool, error)
	// Bring has the host take a named file from where a pass of its own says
	// it is kept, none of its bytes passing by here.
	Bring(ctx context.Context, name, pass string) (Kept, error)
	// Holds says whether the world is known to hold a named file.
	Holds(name string) bool
	// Find is where a named file is read; the zero Place for one there is not.
	Find(name string) Place
	// List is every file the world holds, by name.
	List() ([]Kept, error)
	// Base is what `asset://` stands for now.
	Base() string
}

// Place is where a file is read: a path on this disk, or an address
// elsewhere. Zero for nowhere.
type Place struct {
	Path string
	URL  string
	// Bytes is what a file at an address weighs, 0 where nobody here knows.
	Bytes int64
}

// Home says where a world's files go. Zero for a world that keeps them in its
// folder.
type Home struct {
	// Base is the address files are read from, `<Base>/<name>`.
	Base string
	// Keep is the address files are handed to, `PUT <Keep>/<name>`, and
	// brought to from elsewhere with the host, `POST <Keep>/<name>`, and
	// listed at, `GET <Keep>`; Key says which world hands them. Both empty
	// for a world whose folder keeps what is new, and which still reads from
	// Base what the folder lacks.
	Keep string
	Key  string
}

// NewHome checks what the environment says. The key is in no error.
func NewHome(base, keep, key string) (Home, error) {
	if (keep == "") != (key == "") {
		return Home{}, errors.New("where files are handed and the key to hand them are set together or not at all")
	}
	if keep != "" && base == "" {
		return Home{}, errors.New("files are handed to a host, and nothing says where they are read from")
	}
	home := Home{Base: strings.TrimRight(base, "/"), Keep: strings.TrimRight(keep, "/"), Key: key}
	for _, address := range []string{home.Base, home.Keep} {
		if address == "" {
			continue
		}
		// An address with a password in it would reach a log.
		read, err := url.Parse(address)
		if err != nil || read.Host == "" || read.User != nil || read.RawQuery != "" || (read.Scheme != "https" && read.Scheme != "http") {
			return Home{}, errors.New("an address of the files is not a plain http one")
		}
	}
	return home, nil
}

// At opens where a world's files are kept: `dir` is its own folder of them,
// and `carried` the folder of the ones its version carries.
func At(dir, carried string, home Home) (Keeper, error) {
	kept, err := Open(dir, carried)
	if err != nil {
		return nil, err
	}
	kept.elsewhere = home.Base
	if home.Keep == "" {
		return kept, nil
	}
	return newHost(kept, home), nil
}

// under is a file's address below another.
func under(base, name string) string { return fmt.Sprintf("%s/%s", base, name) }
