package world

import (
	"testing"
	"testing/synctest"
	"time"

	"google.golang.org/protobuf/proto"

	pb "github.com/tekne-studio/planet/server/internal/protocol"
)

// A role mundos does not say again lapses after a visit's length, for the
// key and the open socket alike, and comes back with its next word.
func TestARoleMundosGoesSilentOnLapses(t *testing.T) {
	now := time.Unix(1790000000, 0)
	levels := newLevels(func() time.Time { return now })
	ada := Identity{UserID: "ada", Level: LevelBuilder}
	is := func(want Level, when string) {
		t.Helper()
		if got := levels.Now(ada).Level; got != want {
			t.Fatalf("%s: %v", when, got)
		}
	}

	levels.Enter("ada", LevelBuilder, now.UnixMilli())
	now = now.Add(WordLife - time.Second)
	is(LevelBuilder, "an entry's word holds a visit")
	now = now.Add(time.Second)
	is(LevelSignedIn, "and no longer")

	roll := map[string]Level{"owner": LevelAdmin, "ada": LevelBuilder}
	levels.Take(now.UnixMilli(), roll)
	is(LevelBuilder, "a list gives it back")
	now = now.Add(WordLife - time.Second)
	levels.Take(now.UnixMilli(), roll)
	now = now.Add(WordLife - time.Second)
	is(LevelBuilder, "the same list said again starts the count anew")
	now = now.Add(time.Second)
	is(LevelSignedIn, "a list goes silent too")
	if got := levels.Now(Identity{Level: LevelAdmin}).Level; got != LevelAdmin {
		t.Fatalf("a world alone has nobody to hear from: %v", got)
	}
}

// Nobody has to ask for a page to learn that its role lapsed: the one that
// stayed open is told as it happens, once, and again when mundos speaks.
func TestAnOpenPageIsToldAsItsRoleLapses(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		hub := NewHub(founded(recipe(t)), &kept{}, []Installed{{Plugin: &echo{}, On: true}}, nil)
		levels := map[string]Level{"owner": LevelAdmin, "ada": LevelBuilder}
		hub.Roll(1, levels)
		ada := connectAs(t, hub, Identity{UserID: "ada", Name: "Ada", Level: LevelBuilder}, hello())
		defer ada.leave()
		var told []pb.Level
		// An open page says something every few seconds, so its link stands.
		for began := time.Now(); time.Since(began) < WordLife+time.Minute; time.Sleep(10 * time.Second) {
			if at := time.Since(began); len(told) > 0 && at < WordLife {
				t.Fatalf("told %v, %v before a visit's length", told, WordLife-at)
			}
			ada.say(&pb.ClientMessage{Message: &pb.ClientMessage_Stance{Stance: stance(0)}})
			synctest.Wait()
			for heard := true; heard; {
				select {
				case frame := <-ada.pipe.toClient:
					if granted := decoded(t, frame).GetGranted(); granted != nil {
						told = append(told, granted.Level)
					}
				default:
					heard = false
				}
			}
		}
		if len(told) != 1 || told[0] != pb.Level_LEVEL_SIGNED_IN {
			t.Fatalf("told that it lapsed, once: %v", told)
		}
		hub.Roll(2, levels)
		back := ada.hearUntil(func(m *pb.ServerMessage) bool { return m.GetGranted() != nil }).GetGranted()
		if back.Level != pb.Level_LEVEL_BUILDER {
			t.Fatalf("and given it back: %v", back)
		}
	})
}

func decoded(t *testing.T, frame []byte) *pb.ServerMessage {
	t.Helper()
	var message pb.ServerMessage
	if err := proto.Unmarshal(frame, &message); err != nil {
		t.Fatal(err)
	}
	return &message
}
