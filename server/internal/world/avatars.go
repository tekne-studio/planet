package world

import (
	"regexp"

	pb "github.com/tekne-studio/planet/server/internal/protocol"
)

// Avatars is what the routes know of avatars and the world core does not,
// for one connection: who signed what, and the key the page comes back with.
type Avatars interface {
	// Proven is whether `proof` lets this connection's person wear the URL.
	Proven(avatar, proof string) bool
	// Keep makes the URL the account's own for its key's life, empty for
	// none: what the welcome says when a link comes back.
	Keep(avatar string)
}

// offered is an avatar of the version's own set, by its reference: a file
// the world's own origin serves, so a client that follows it calls nobody.
var offered = regexp.MustCompile(`^avatars/[A-Za-z0-9_-]{1,64}\.vrm$`)

// own is whether the avatar is one the session brings, as against one the
// world has: a reference every client would fetch from elsewhere.
func own(avatar string) bool {
	return avatar != "" && !offered.MatchString(avatar)
}

// may is whether the session may wear an avatar. Every client in the world
// fetches what a session wears, so an address passes only signed.
func (s *session) may(avatar string, proven bool) bool {
	return !own(avatar) || proven || avatar == s.identity.Avatar || avatar == s.identity.Signed
}

// dress puts the session in an avatar it may wear. An account's own is kept
// with its key, and one of the version's puts it aside.
func (s *session) dress(avatar string) {
	s.avatar = avatar
	if s.identity.Visitor() {
		return
	}
	if !own(avatar) {
		avatar = ""
	}
	if avatar != s.identity.Avatar {
		s.identity.Avatar = avatar
		s.avatars.Keep(avatar)
	}
}

// arrive dresses the session in what it said on arriving. An account's own
// avatar wins over one of the version's, as the welcome says it, and a URL
// it may not wear leaves what stands: the entry is never refused for it.
func (s *session) arrive(avatar string, proven bool) {
	switch {
	case !s.may(avatar, proven):
		s.refused = avatar
		s.avatar = s.identity.Avatar
	case own(avatar), s.identity.Avatar == "":
		s.dress(avatar)
	default:
		s.avatar = s.identity.Avatar
	}
}

// refuse tells the session, and nobody else, that it does not wear `avatar`,
// and what it wears still.
func (s *session) refuse(avatar string) {
	s.send(&pb.ServerMessage{Message: &pb.ServerMessage_Wearing{Wearing: &pb.Wearing{
		Session: s.id,
		Avatar:  s.avatar,
		Refused: avatar,
	}}})
}
