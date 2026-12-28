package world

import (
	"sync"
	"time"
)

// WordLife is how long what mundos said of a role holds with nothing said
// since: as long as a key stands, which is as long as an entry ever held.
// mundos says a role that stands again every hour, so one that lapses is one
// it could neither confirm nor take away for a whole visit. Whoever held it
// goes on walking. Shorter, and a day with mundos down would stop a class
// that is building; with no end, a role taken in it would stand for as long
// as the page is open.
const WordLife = KeyLife

// Levels is what each account may do here: the one place a level is read
// from, by every key and every session, at each use. It is told in two
// ways: by a roll, the whole list of who holds a role, and by an entry, a
// token signed for one account. Both say when they were signed, and the
// newer word holds, for WordLife.
type Levels struct {
	now func() time.Time
	mu  sync.Mutex
	// The number of the roll held, zero while none came.
	number int64
	roll   map[string]Level
	// When it came, by this box's clock.
	taken time.Time
	// What the entries since that roll said, by account. Never swept: it
	// grows by accounts, not by entries, and each roll empties it.
	entries map[string]entry
}

// entry is what a token said of an account, when it was signed, in
// milliseconds since the Unix epoch, and when it came.
type entry struct {
	level Level
	at    int64
	taken time.Time
}

func newLevels(now func() time.Time) *Levels {
	return &Levels{now: now, entries: map[string]entry{}}
}

// Enter takes what a token signed at `at` says of an account. An older word
// than the one held changes nothing, and of two of one moment the lesser
// level holds: a token's moment is a whole second.
func (l *Levels) Enter(account string, level Level, at int64) {
	l.mu.Lock()
	defer l.mu.Unlock()
	if at <= l.number {
		return
	}
	held, said := l.entries[account]
	if !said || at > held.at || at == held.at && level < held.level {
		l.entries[account] = entry{level: level, at: at, taken: l.now()}
	}
}

// Take puts a roll in place of the one held, and of every entry signed
// before it. False, with the number held, for one that is not newer.
func (l *Levels) Take(number int64, roll map[string]Level) (int64, bool) {
	l.mu.Lock()
	defer l.mu.Unlock()
	if number <= l.number {
		return l.number, false
	}
	l.number, l.roll, l.taken = number, roll, l.now()
	for account, said := range l.entries {
		if said.at <= number {
			delete(l.entries, account)
		}
	}
	return number, true
}

// Now is an identity at the level it has now. A visitor has no account, and
// keeps the level it came with; so does an account nothing was said of. One
// a roll leaves out holds no role, and so does one whose role mundos has
// not said again for WordLife.
func (l *Levels) Now(identity Identity) Identity {
	if identity.Visitor() {
		return identity
	}
	l.mu.Lock()
	defer l.mu.Unlock()
	var taken time.Time
	if said, ok := l.entries[identity.UserID]; ok {
		identity.Level, taken = said.level, said.taken
	} else if l.number > 0 {
		identity.Level, taken = max(LevelSignedIn, l.roll[identity.UserID]), l.taken
	} else {
		return identity
	}
	if l.now().Sub(taken) >= WordLife {
		identity.Level = min(identity.Level, LevelSignedIn)
	}
	return identity
}
