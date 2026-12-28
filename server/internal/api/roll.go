package api

import (
	"io"
	"log"
	"net/http"

	"github.com/tekne-studio/planet/server/internal/mundos"
	"github.com/tekne-studio/planet/server/internal/world"
)

// What a roll may weigh: tens of thousands of accounts.
const maxRoll = 1 << 20

// rolled is the number of the roll the world holds.
type rolled struct {
	// "old" when the one sent is not newer than the one held.
	Error  string `json:"error,omitempty"`
	Number int64  `json:"number"`
}

// roll takes from mundos the list of who holds a role here, whole and
// signed: the body is the token. From then on every key and every session
// has the level the list gives its account.
//
// 200 with its number. 409 with the number held for one that is not newer:
// mundos signs again over it, so one brought back from a backup, or whose
// clock was set back, is never passed over in silence. 422 for a list with
// no admin: every world has one, so a list without is a fault of whoever
// read it, and what is held stands. No account is ever logged.
func (s *Server) roll(w http.ResponseWriter, r *http.Request) {
	token, err := io.ReadAll(http.MaxBytesReader(w, r.Body, maxRoll))
	if err != nil {
		fail(w, http.StatusBadRequest, "body")
		return
	}
	said, err := mundos.VerifyRoll(string(token), s.cfg.PublicKey, s.cfg.Name, s.now())
	if err != nil {
		log.Print("roll: a token was refused")
		fail(w, http.StatusUnauthorized, "token")
		return
	}
	levels, admins := make(map[string]world.Level, len(said.Levels)), 0
	for account, name := range said.Levels {
		level, known := world.ParseLevel(name)
		if !known || account == "" {
			fail(w, http.StatusBadRequest, "level")
			return
		}
		if level == world.LevelAdmin {
			admins++
		}
		levels[account] = level
	}
	if admins == 0 {
		log.Print("roll: refused, it names no admin")
		fail(w, http.StatusUnprocessableEntity, "admin")
		return
	}
	held, taken := s.hub.Roll(said.Number, levels)
	if !taken {
		answer(w, http.StatusConflict, rolled{Error: "old", Number: held})
		return
	}
	log.Printf("roll: %d accounts hold a role here", len(levels))
	answer(w, http.StatusOK, rolled{Number: held})
}
