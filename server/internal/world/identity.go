package world

import pb "github.com/tekne-studio/planet/server/internal/protocol"

// Level is what a session may do, as mundos says it. The order
// is the order of trust, and the wire's `Level` counts the same way.
type Level int

const (
	LevelAnonymous Level = iota
	LevelSignedIn
	LevelBuilder
	LevelAdmin
)

var levelNames = [...]string{"anonymous", "signed_in", "builder", "admin"}

// ParseLevel reads a level as mundos writes it. False for any other word.
func ParseLevel(name string) (Level, bool) {
	for level, known := range levelNames {
		if name == known {
			return Level(level), true
		}
	}
	return LevelAnonymous, false
}

func (l Level) String() string {
	if l < 0 || int(l) >= len(levelNames) {
		return levelNames[LevelAnonymous]
	}
	return levelNames[l]
}

func (l Level) wire() pb.Level {
	return pb.Level(l)
}

// Identity is who a session is, as it was settled before the socket opened.
// The world core is told; asking mundos is the routes' work.
type Identity struct {
	// The account's id in mundos. Empty for a visitor, who enters as a guest.
	UserID string
	// The account's name, as mundos signed it. Empty for a visitor.
	Name string
	// What the account may do. As it was on entering, wherever it is kept:
	// `Levels.Now` reads it anew, and whoever decides by it asks there.
	Level Level
	// The account's own avatar, as it wears it now: the VRM's URL. Empty
	// when it wears none of its own, and for a visitor.
	Avatar string
	// The avatar mundos signed with the entry, which the account may go back
	// to with no proof.
	Signed string
}

// Visitor is a session without an account.
func (i Identity) Visitor() bool {
	return i.UserID == ""
}
