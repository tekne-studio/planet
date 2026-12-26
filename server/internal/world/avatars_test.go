package world

import (
	"slices"
	"strings"
	"testing"

	pb "github.com/tekne-studio/planet/server/internal/protocol"
)

const (
	signedVRM = "https://assets.example/avatars/a/signed.vrm"
	chosenVRM = "https://assets.example/avatars/a/chosen.vrm"
	forgedVRM = "https://elsewhere.example/hears-everyone.vrm"
)

func wear(avatar, proof string) *pb.ClientMessage {
	return &pb.ClientMessage{Message: &pb.ClientMessage_Wear{Wear: &pb.Wear{Avatar: avatar, Proof: proof}}}
}

func (c *client) wearing() *pb.Wearing {
	c.t.Helper()
	return c.hearUntil(func(m *pb.ServerMessage) bool { return m.GetWearing() != nil }).GetWearing()
}

func TestAURLIsWornOnlyWithItsProof(t *testing.T) {
	hub := NewHub(founded(recipe(t)), &kept{}, nil, nil)
	other := connect(t, hub, hello())
	other.hear()
	avatars := &wardrobe{proofs: map[string]string{chosenVRM: "good"}}
	who := Identity{UserID: "u1", Level: LevelSignedIn, Avatar: signedVRM, Signed: signedVRM}
	ada := connectWearing(t, hub, who, avatars, &pb.Hello{Protocol: Protocol, Avatar: signedVRM})
	if got := ada.hear().GetWelcome().GetAvatar(); got != signedVRM {
		t.Fatalf("the avatar signed with the entry needs no proof: %q", got)
	}
	joined := other.hearUntil(func(m *pb.ServerMessage) bool { return m.GetJoined() != nil }).GetJoined()
	if joined.Peer.Avatar != signedVRM {
		t.Fatalf("the others see it on arriving: %v", joined)
	}

	// Refused: the asker alone hears it, with what still stands.
	for _, bad := range []*pb.ClientMessage{wear(forgedVRM, ""), wear(forgedVRM, "good"), wear(chosenVRM, ""), wear(chosenVRM, "bad"), wear("avatars/../api/me", ""), wear("//elsewhere.example/a.vrm", ""), wear("avatars/"+strings.Repeat("a", 65)+".vrm", "")} {
		ada.say(bad)
		if got := ada.wearing(); got.Refused != bad.GetWear().Avatar || got.Avatar != signedVRM {
			t.Fatalf("%v is refused: %v", bad, got)
		}
	}

	// What the other hears next is each change that landed, and no refusal.
	for _, good := range []*pb.ClientMessage{wear(chosenVRM, "good"), wear("avatars/Ada.vrm", ""), wear(signedVRM, ""), wear("", "")} {
		ada.say(good)
		if got := other.wearing(); got.Avatar != good.GetWear().Avatar || got.Refused != "" {
			t.Fatalf("%v is seen at once: %v", good, got)
		}
	}
	avatars.mu.Lock()
	defer avatars.mu.Unlock()
	if want := []string{chosenVRM, "", signedVRM, ""}; !slices.Equal(avatars.kept, want) {
		t.Fatalf("the key keeps the account's own, and none of the version's: %q", avatars.kept)
	}
}

func TestAnArrivalIsNeverRefusedForItsAvatar(t *testing.T) {
	account := Identity{UserID: "u1", Avatar: signedVRM, Signed: signedVRM}
	bare := Identity{UserID: "u1"}
	for name, c := range map[string]struct {
		who            Identity
		avatar, proof  string
		welcomed, seen string
		refused, keeps bool
	}{
		"a visitor's proof holds":                  {Identity{}, chosenVRM, "good", "", chosenVRM, false, false},
		"a visitor's proof ran out":                {Identity{}, chosenVRM, "old", "", "", true, false},
		"a visitor says any address":               {Identity{}, forgedVRM, "", "", "", true, false},
		"an account chose while the link was down": {account, chosenVRM, "good", chosenVRM, chosenVRM, false, true},
		"an account's proof ran out":               {account, chosenVRM, "old", signedVRM, signedVRM, true, false},
		"an account's own wins over the version's": {account, "avatars/Kyle.vrm", "", signedVRM, signedVRM, false, false},
		"an account's own wins over none":          {account, "", "", signedVRM, signedVRM, false, false},
		"an account with none of its own":          {bare, "avatars/Kyle.vrm", "", "", "avatars/Kyle.vrm", false, false},
	} {
		t.Run(name, func(t *testing.T) {
			hub := NewHub(founded(recipe(t)), &kept{}, nil, nil)
			other := connect(t, hub, hello())
			other.hear()
			avatars := &wardrobe{proofs: map[string]string{chosenVRM: "good"}}
			ada := connectWearing(t, hub, c.who, avatars, &pb.Hello{Protocol: Protocol, Avatar: c.avatar, Proof: c.proof})
			if got := ada.hear().GetWelcome(); got == nil || got.Avatar != c.welcomed {
				t.Fatalf("welcome, in %q: %v", c.welcomed, got)
			}
			joined := other.hearUntil(func(m *pb.ServerMessage) bool { return m.GetJoined() != nil }).GetJoined()
			if joined.Peer.Avatar != c.seen {
				t.Fatalf("the others see %q: %v", c.seen, joined)
			}
			if c.refused {
				if got := ada.wearing(); got.Refused != c.avatar || got.Avatar != c.seen {
					t.Fatalf("it hears what was refused: %v", got)
				}
			}
			avatars.mu.Lock()
			defer avatars.mu.Unlock()
			if (len(avatars.kept) == 1) != c.keeps {
				t.Fatalf("kept %q", avatars.kept)
			}
		})
	}
}
