package api

import (
	"context"
	"errors"
	"net/http"

	"github.com/coder/websocket"

	"github.com/tekne-studio/planet/server/internal/mundos"
	"github.com/tekne-studio/planet/server/internal/world"
)

// socket turns the request into a session of the world and runs it to the
// end. The key in the query names who it is; the bare route is a visitor's.
func (s *Server) socket(w http.ResponseWriter, r *http.Request) {
	key := r.URL.Query().Get("key")
	identity, known := s.who(key)
	if !known {
		// The page hears this as a link that never opened, and enters again
		// through the door for a key that stands.
		fail(w, http.StatusUnauthorized, "key")
		return
	}

	conn, err := websocket.Accept(w, r, &websocket.AcceptOptions{
		// The only credential on this socket is the key, given to this page
		// when it entered. No cookie rides it, so there is nothing an origin
		// check would protect.
		InsecureSkipVerify: true,
	})
	if err != nil {
		// Accept has answered the request itself.
		return
	}
	// A change of many gestures is the largest thing a client says: a solid
	// platform on steep ground is a few thousand boxes.
	conn.SetReadLimit(1 << 20)

	err = s.hub.Join(r.Context(), identity, avatars{s, identity.UserID, key}, socketConn{conn})
	if errors.Is(err, world.ErrRefused) {
		return
	}
	_ = conn.Close(websocket.StatusNormalClosure, "")
}

// avatars answers the world core about one connection: its proofs are
// mundos's to sign, and what it wears of its own stays with its key.
type avatars struct {
	server  *Server
	account string
	key     string
}

func (a avatars) Proven(avatar, proof string) bool {
	if a.server.cfg.PublicKey == nil {
		return false
	}
	wear, err := mundos.VerifyWear(proof, a.server.cfg.PublicKey, a.server.cfg.Name, a.server.now())
	return err == nil && wear.Sub == a.account && wear.Avatar == avatar
}

func (a avatars) Keep(avatar string) {
	a.server.keys.Wear(a.key, avatar)
}

// socketConn is a WebSocket as the world core reads it: binary frames only.
type socketConn struct {
	*websocket.Conn
}

func (c socketConn) Read(ctx context.Context) ([]byte, error) {
	kind, frame, err := c.Conn.Read(ctx)
	if err != nil {
		return nil, err
	}
	if kind != websocket.MessageBinary {
		return nil, errors.New("a text frame on a binary protocol")
	}
	return frame, nil
}

func (c socketConn) Write(ctx context.Context, frame []byte) error {
	return c.Conn.Write(ctx, websocket.MessageBinary, frame)
}

func (c socketConn) Close(reason string) error {
	return c.Conn.Close(websocket.StatusPolicyViolation, reason)
}
