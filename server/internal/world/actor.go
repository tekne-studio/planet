package world

import (
	"log"
	"slices"
	"strings"
	"time"
	"unicode/utf8"

	"google.golang.org/protobuf/proto"

	pb "github.com/tekne-studio/planet/server/internal/protocol"
)

// TickRate is how often stances go out, per second. A client sends its own
// at most this often too, so nothing is relayed twice in a tick.
const TickRate = 15

// heartbeat bounds the silence: an empty Stances goes out at least this
// often, so a client can tell a quiet room from a dead link.
const heartbeat = 2 * time.Second

// NameChars is the most a name carries. A UI holds the same limit.
const NameChars = 24

// cleanName is a name as the world keeps it: one line, trimmed, cut at
// NameChars. Empty is nobody in particular, which is allowed.
func cleanName(name string) string {
	if !utf8.ValidString(name) {
		return ""
	}
	name = strings.Join(strings.Fields(name), " ")
	if runes := []rune(name); len(runes) > NameChars {
		name = string(runes[:NameChars])
	}
	return strings.TrimSpace(name)
}

// WayBytes and HandBytes are the most a stance's way and hand carry, as
// the schema says them to both sides. A longer one names nothing, and is
// cleared.
const (
	WayBytes  = int(pb.Limit_LIMIT_WAY_BYTES)
	HandBytes = int(pb.Limit_LIMIT_HAND_BYTES)
)

// cleanStance is a stance as the world relays it: the server reads none of
// it, and keeps what it relays to its size. A body in no way carries
// nothing. Fields this schema does not name are dropped, so no client rides
// bytes to every session on each tick.
func cleanStance(stance *pb.Stance) *pb.Stance {
	stance.ProtoReflect().SetUnknown(nil)
	if len(stance.GetWay()) > WayBytes {
		stance.Way = ""
	}
	if len(stance.GetHand()) > HandBytes {
		stance.Hand = ""
	}
	if stance.GetWay() == "" {
		stance.Carrier = 0
	}
	return stance
}

// A sound's voice and its rate, as the schema says them to both sides: a
// voice is a short name, and a session sounds at most SoundBurst of them in
// SoundWindow, the rest dropped unheard. Every other session hears each one
// whatever the distance, so the burst keeps one client from flooding them.
const (
	VoiceBytes  = int(pb.Limit_LIMIT_VOICE_BYTES)
	SoundBurst  = int(pb.Limit_LIMIT_SOUND_BURST)
	SoundWindow = time.Duration(pb.Limit_LIMIT_SOUND_WINDOW_MS) * time.Millisecond
)

// A relay's payload and its rate, as the schema says them to both sides: a
// session relays at most RelayPerSecond payloads, RelayBurst at once after
// a quiet while, each at most RelayBytes; one past them is dropped for
// every holder alike. Within them a session can still send a holder more
// than a slow link carries, and that holder is dropped as too slow to
// follow: dropping a relay for one holder alone would break the one order
// every holder reads.
const (
	RelayBytes     = int(pb.Limit_LIMIT_RELAY_BYTES)
	RelayPerSecond = float64(pb.Limit_LIMIT_RELAY_PER_SECOND)
	RelayBurst     = float64(pb.Limit_LIMIT_RELAY_BURST)
)

// How many days a session asks for at once, as the schema says it: each
// one that lands is a write to the world folder inside the actor, so a
// burst keeps one client from stalling everyone's relays.
const (
	DayBurst  = int(pb.Limit_LIMIT_DAY_BURST)
	DayWindow = time.Duration(pb.Limit_LIMIT_DAY_WINDOW_MS) * time.Millisecond
)

type inboundKind uint8

const (
	joinKind inboundKind = iota
	leaveKind
	messageKind
	// The admin switched a plugin: `on` says which are on now.
	switchKind
	// What some account may do changed: the hub's levels say to what.
	levelsKind
)

type inbound struct {
	kind    inboundKind
	session *session
	message *pb.ClientMessage
	// With a Wear: its proof holds.
	proven bool
	on     map[string]bool
}

// actor is the world actor: the one goroutine that owns an active world's
// state. Every session speaks to it through the inbox and hears from it
// through its own outbox, so nothing here needs a lock.
type actor struct {
	hub    *Hub
	recipe Recipe
	inbox  chan inbound
	// Joins counted by the hub and not yet heard here. Guarded by hub.mu.
	pending int
	// Closed when the actor stops, so nobody waits on its inbox.
	stopped chan struct{}

	sessions map[uint32]*session
	next     uint32
	// Every plugin the version carries, on or off, in the config's order.
	plugins []*plugged
	// Stances changed since the last tick, by session.
	dirty    map[uint32]*pb.Stance
	lastSent time.Time
	// Who holds each thing an owner linked, in the order it said them.
	links map[link][]uint32
}

// link is one thing of an owner that sessions hold together.
type link struct {
	owner string
	thing uint64
}

func newActor(hub *Hub, recipe Recipe, plugins []*plugged) *actor {
	return &actor{
		hub:      hub,
		recipe:   recipe,
		inbox:    make(chan inbound, 256),
		stopped:  make(chan struct{}),
		sessions: map[uint32]*session{},
		plugins:  plugins,
		dirty:    map[uint32]*pb.Stance{},
		links:    map[link][]uint32{},
	}
}

func (a *actor) run() {
	tick := time.NewTicker(time.Second / TickRate)
	defer tick.Stop()
	defer close(a.stopped)
	for {
		select {
		case in := <-a.inbox:
			switch in.kind {
			case joinKind:
				a.join(in.session)
			case leaveKind:
				a.leave(in.session)
			case messageKind:
				a.handle(in)
			case switchKind:
				a.turn(in.on)
			case levelsKind:
				a.grant()
			}
			if len(a.sessions) == 0 && a.hub.retire(a) {
				return
			}
		case now := <-tick.C:
			a.flush(now)
		}
	}
}

func (a *actor) join(s *session) {
	a.hub.joined(a)
	a.next++
	s.id = a.next

	s.told = a.hub.Now(s.identity).Level
	peers := make([]*pb.Peer, 0, len(a.sessions))
	for _, other := range a.sessions {
		peers = append(peers, other.peer())
	}
	a.sessions[s.id] = s
	s.send(&pb.ServerMessage{Message: &pb.ServerMessage_Welcome{Welcome: &pb.Welcome{
		Session:    s.id,
		Recipe:     a.recipe.Wire(),
		Peers:      peers,
		Level:      s.told.wire(),
		Avatar:     s.identity.Avatar,
		Plugins:    wirePlugins(spoken(a.plugins)),
		ClockMs:    uint64(time.Now().UnixMilli()),
		Visitor:    s.identity.Visitor(),
		DayMinutes: a.hub.days.DayMinutes(),
	}}})
	if s.refused != "" {
		s.refuse(s.refused)
	}
	a.broadcast(&pb.ServerMessage{Message: &pb.ServerMessage_Joined{Joined: &pb.Joined{Peer: s.peer()}}}, s)
}

func (a *actor) leave(s *session) {
	if _, here := a.sessions[s.id]; !here {
		return
	}
	delete(a.sessions, s.id)
	delete(a.dirty, s.id)
	a.unlink(s.id)
	for _, p := range a.plugins {
		p.plugin.Gone(s.id)
	}
	s.end()
	a.broadcast(&pb.ServerMessage{Message: &pb.ServerMessage_Left{Left: &pb.Left{Session: s.id}}}, nil)
}

func (a *actor) handle(in inbound) {
	s, message := in.session, in.message
	if _, here := a.sessions[s.id]; !here {
		return
	}
	switch m := message.Message.(type) {
	case *pb.ClientMessage_Stance:
		s.stance = cleanStance(m.Stance)
		a.dirty[s.id] = s.stance
	case *pb.ClientMessage_Wear:
		if !s.may(m.Wear.Avatar, in.proven) {
			s.refuse(m.Wear.Avatar)
			return
		}
		s.dress(m.Wear.Avatar)
		a.broadcast(&pb.ServerMessage{Message: &pb.ServerMessage_Wearing{Wearing: &pb.Wearing{
			Session: s.id,
			Avatar:  s.avatar,
		}}}, s)
	case *pb.ClientMessage_Envelope:
		a.do(s, m.Envelope)
	case *pb.ClientMessage_Rename:
		// An account is called what mundos signed: only a visitor takes a name here.
		if !s.identity.Visitor() {
			return
		}
		s.name = cleanName(m.Rename.Name)
		a.broadcast(&pb.ServerMessage{Message: &pb.ServerMessage_Renamed{Renamed: &pb.Renamed{
			Session: s.id,
			Name:    s.name,
		}}}, s)
	case *pb.ClientMessage_Relay:
		a.pass(s, m.Relay, time.Now())
	case *pb.ClientMessage_Day:
		a.day(s, m.Day.GetMinutes(), time.Now())
	case *pb.ClientMessage_Sound:
		voice := m.Sound.GetVoice()
		if voice == "" || len(voice) > VoiceBytes || !s.sounds(time.Now()) {
			return
		}
		a.broadcast(&pb.ServerMessage{Message: &pb.ServerMessage_Sounded{Sounded: &pb.Sounded{
			Session: s.id,
			Voice:   voice,
			Seed:    m.Sound.GetSeed(),
		}}}, s)
	}
}

// day takes an admin's word on how long the world's day is: one of the
// lengths the schema lists, kept in the world folder and said to everyone
// here, the asker too. The sun is the clock over the day, so it jumps at
// once in every eye to where the new length puts it. An ask of another
// level or another length is dropped unheard, as one the folder cannot
// keep, and so is the day in force, before anything is written. One past
// the session's burst, or one the folder fails to keep, is answered to the
// asker alone with the day still in force and why.
func (a *actor) day(s *session, minutes uint32, now time.Time) {
	if a.hub.Now(s.identity).Level < LevelAdmin || !ListedDay(minutes) || minutes == a.hub.days.DayMinutes() {
		return
	}
	refuse := func(refusal pb.DayRefusal) {
		s.send(&pb.ServerMessage{Message: &pb.ServerMessage_Day{Day: &pb.Day{
			Minutes: a.hub.days.DayMinutes(),
			Refusal: refusal,
		}}})
	}
	if !s.asksDay(now) {
		refuse(pb.DayRefusal_DAY_REFUSAL_RATE)
		return
	}
	if err := a.hub.days.KeepDay(minutes); err != nil {
		log.Printf("day: %v", err)
		refuse(pb.DayRefusal_DAY_REFUSAL_FAULT)
		return
	}
	log.Printf("the day is %d minutes long, by %q", minutes, s.identity.UserID)
	a.broadcast(&pb.ServerMessage{Message: &pb.ServerMessage_Day{Day: &pb.Day{Minutes: minutes}}}, nil)
}

// ListedDay says whether a day of so many minutes is one an admin may
// choose: one of the lengths the schema lists.
func ListedDay(minutes uint32) bool {
	for _, length := range pb.DayLength_value {
		if length != int32(pb.DayLength_DAY_LENGTH_NONE) && uint32(length) == minutes {
			return true
		}
	}
	return false
}

// pass relays one payload to every session that holds its thing, the sender
// among them, in the order the actor takes them: each holder hears the same
// sequence. A sender that holds nothing of it, a plugin that is off, a
// payload too long or one past the sender's rate is dropped unheard.
func (a *actor) pass(s *session, relay *pb.Relay, now time.Time) {
	holders := a.links[link{relay.GetPlugin(), relay.GetThing()}]
	if !slices.Contains(holders, s.id) || len(relay.GetPayload()) > RelayBytes || !a.on(relay.GetPlugin()) {
		return
	}
	if !s.relays(now) {
		return
	}
	a.relay(&pb.ServerMessage{Message: &pb.ServerMessage_Relayed{Relayed: &pb.Relayed{
		Plugin:  relay.GetPlugin(),
		Thing:   relay.GetThing(),
		Session: s.id,
		Payload: relay.GetPayload(),
		ClockMs: uint64(now.UnixMilli()),
	}}}, func(to *session) bool { return slices.Contains(holders, to.id) })
}

// on says whether the owner `name` is on in this world.
func (a *actor) on(name string) bool {
	for _, p := range a.plugins {
		if p.plugin.Name() == name {
			return p.on
		}
	}
	return false
}

// hold says who holds a thing of an owner now, in place of what was said
// before; none lets it go. A session not here is left out.
func (a *actor) hold(owner string, thing uint64, sessions []uint32) {
	key := link{owner, thing}
	holders := make([]uint32, 0, len(sessions))
	for _, id := range sessions {
		if _, here := a.sessions[id]; here && !slices.Contains(holders, id) {
			holders = append(holders, id)
		}
	}
	if len(holders) == 0 {
		delete(a.links, key)
		return
	}
	a.links[key] = holders
}

// unlink lets a session that left go of every thing it held.
func (a *actor) unlink(id uint32) {
	for key, holders := range a.links {
		if !slices.Contains(holders, id) {
			continue
		}
		holders = slices.DeleteFunc(holders, func(held uint32) bool { return held == id })
		if len(holders) == 0 {
			delete(a.links, key)
		} else {
			a.links[key] = holders
		}
	}
}

// grant tells each session here whose level is another than it was last told.
func (a *actor) grant() {
	for _, s := range a.sessions {
		level := a.hub.Now(s.identity).Level
		if level == s.told {
			continue
		}
		s.told = level
		s.send(&pb.ServerMessage{Message: &pb.ServerMessage_Granted{Granted: &pb.Granted{Level: level.wire()}}})
	}
}

// turn takes the admin's word on which plugins are on, and says the world's
// statement again to everyone here. What an owner switched off linked is let
// go: it says again who holds what once it is on.
func (a *actor) turn(on map[string]bool) {
	for _, p := range a.plugins {
		p.on = on[p.plugin.Name()]
	}
	for key := range a.links {
		if !a.on(key.owner) {
			delete(a.links, key)
		}
	}
	a.broadcast(&pb.ServerMessage{Message: &pb.ServerMessage_Plugins{Plugins: &pb.Plugins{
		Plugins: wirePlugins(spoken(a.plugins)),
	}}}, nil)
}

// flush relays what moved since the last tick to everyone, in one frame
// encoded once. A quiet room still hears a heartbeat.
func (a *actor) flush(now time.Time) {
	if len(a.dirty) == 0 && now.Sub(a.lastSent) < heartbeat {
		return
	}
	moved := make([]*pb.Moved, 0, len(a.dirty))
	for id, stance := range a.dirty {
		moved = append(moved, &pb.Moved{Session: id, Stance: stance})
	}
	clear(a.dirty)
	a.lastSent = now
	a.broadcast(&pb.ServerMessage{Message: &pb.ServerMessage_Stances{Stances: &pb.Stances{Moved: moved}}}, nil)
}

// broadcast sends one message to every session but `except`.
func (a *actor) broadcast(message *pb.ServerMessage, except *session) {
	a.relay(message, func(s *session) bool { return s != except })
}

// relay sends one message, encoded once, to every session `to` admits. A
// session too slow to take it is dropped: the actor never waits for a client.
func (a *actor) relay(message *pb.ServerMessage, to func(*session) bool) {
	frame, err := proto.Marshal(message)
	if err != nil {
		return
	}
	var slow []*session
	for _, s := range a.sessions {
		if !to(s) {
			continue
		}
		if !s.offer(frame) {
			slow = append(slow, s)
		}
	}
	for _, s := range slow {
		a.leave(s)
	}
}
