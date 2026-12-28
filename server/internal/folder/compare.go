package folder

import (
	"bufio"
	"bytes"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strings"

	"github.com/tekne-studio/planet/server/internal/store"
)

// How many of the files that differ are named; all are counted.
const named = 20

// Comparison is what sets a world's next generation apart from the one it was
// copied from.
type Comparison struct {
	Same   bool    `json:"same"`
	Stores []Owner `json:"stores"`
	Files  Files   `json:"files"`
}

// Owner is what an owner keeps in each, by its name.
type Owner struct {
	Name string `json:"name"`
	store.Difference
}

// Files is every other file: how many each folder holds, and which are not
// the same in both.
type Files struct {
	Same      bool     `json:"same"`
	Source    int      `json:"source"`
	Copy      int      `json:"copy"`
	Differing int      `json:"differing"`
	Differ    []string `json:"differ"`
}

// Compare says whether a world folder holds all that the one it was copied
// from does. Both are only read, and both are worlds that are stopped: a
// source that runs moves on from its copy and differs from it by that, and a
// copy that runs may refuse an edit while its file is read.
//
// A source with no recipe is refused: two folders that hold no world would be
// the same.
func Compare(source, copied string) (Comparison, error) {
	var none Comparison
	a, err := contents(source)
	if err != nil {
		return none, fmt.Errorf("compare: %w", err)
	}
	if _, founded := a[fileName]; !founded {
		return none, fmt.Errorf("compare: %s holds no founded world", source)
	}
	b, err := contents(copied)
	if err != nil {
		return none, fmt.Errorf("compare: %w", err)
	}

	found := Comparison{Same: true, Stores: []Owner{}, Files: Files{Differ: []string{}}}
	either := maps.Clone(a)
	maps.Copy(either, b)
	for _, rel := range slices.Sorted(maps.Keys(either)) {
		if store.IsFile(rel) {
			owner := Owner{
				Name:       strings.TrimSuffix(rel, filepath.Ext(rel)),
				Difference: store.Compare(filepath.Join(source, rel), filepath.Join(copied, rel)),
			}
			found.Stores = append(found.Stores, owner)
			found.Same = found.Same && owner.Same
			continue
		}
		was, there := a[rel]
		is, here := b[rel]
		same := there && here && was == is
		if same {
			if same, err = equal(filepath.Join(source, rel), filepath.Join(copied, rel)); err != nil {
				return none, fmt.Errorf("compare: %s: %w", rel, err)
			}
		}
		if there {
			found.Files.Source++
		}
		if here {
			found.Files.Copy++
		}
		if !same {
			found.Files.Differing++
			if len(found.Files.Differ) < named {
				found.Files.Differ = append(found.Files.Differ, filepath.ToSlash(rel))
			}
		}
	}
	found.Files.Same = found.Files.Differing == 0
	found.Same = found.Same && found.Files.Same
	return found, nil
}

// contents is every file of a world folder and its size, by its path there. A
// journal is a part of an owner's file, and goes with it.
func contents(dir string) (map[string]int64, error) {
	held := map[string]int64{}
	err := filepath.WalkDir(dir, func(path string, entry fs.DirEntry, err error) error {
		if err != nil || entry.IsDir() {
			return err
		}
		rel, err := filepath.Rel(dir, path)
		if err != nil {
			return err
		}
		if !entry.Type().IsRegular() {
			return fmt.Errorf("%s is no file", rel)
		}
		if store.IsJournal(rel) {
			return nil
		}
		info, err := entry.Info()
		if err != nil {
			return err
		}
		held[rel] = info.Size()
		return nil
	})
	return held, err
}

// equal reads two files of one size side by side, a piece at a time.
func equal(one, other string) (bool, error) {
	a, err := os.Open(one)
	if err != nil {
		return false, err
	}
	defer a.Close()
	b, err := os.Open(other)
	if err != nil {
		return false, err
	}
	defer b.Close()
	const piece = 64 << 10
	left, right := bufio.NewReaderSize(a, piece), bufio.NewReaderSize(b, piece)
	for {
		x, errX := left.Peek(piece)
		y, errY := right.Peek(piece)
		if err := errors.Join(notEnd(errX), notEnd(errY)); err != nil {
			return false, err
		}
		if !bytes.Equal(x, y) {
			return false, nil
		}
		if errX != nil {
			return errY != nil, nil
		}
		_, _ = left.Discard(len(x))
		_, _ = right.Discard(len(y))
	}
}

func notEnd(err error) error {
	if errors.Is(err, io.EOF) {
		return nil
	}
	return err
}
