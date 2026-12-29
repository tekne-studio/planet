package module

import (
	"bytes"
	"context"
	"log"
	"os"
	"regexp"
	"runtime"
	"strings"
	"testing"

	"google.golang.org/protobuf/proto"

	"github.com/tekne-studio/planet/server/internal/fields"
	bridge "github.com/tekne-studio/planet/server/internal/protocol/module"
	w "github.com/tekne-studio/planet/server/internal/wasmtest"
	"github.com/tekne-studio/planet/server/internal/world"
)

// Modules written by hand to break the bridge from the inside: what a world
// half gone wrong, or one written to harm, could do with the four names.

// The imports `host.reply` and `host.ask` are functions 0 and 1, `reserve` 2
// and `call` 3.
var (
	sayReply = []byte{0x10, 0x00}
	// A question, and its answer's length dropped.
	askStore = []byte{0x10, 0x01, 0x1a}
)

// forever is a loop of `body` with no end but its budget's, counted as
// crates/meter counts one: global 0 gives nine at each turn, one for the
// branch and eight for the counting, and below zero is a trap.
func forever(body ...[]byte) []byte {
	turn := []byte{
		0x23, 0x00, 0x42, 0x09, 0x7d, 0x24, 0x00, // budget = budget - 9
		0x23, 0x00, 0x42, 0x00, 0x53, 0x04, 0x40, 0x00, 0x0b, // if budget < 0, unreachable
	}
	return w.Join([]byte{0x03, 0x40}, turn, w.Join(body...), []byte{0x0c, 0x00, 0x0b})
}

// hostile is a module with `pages` of memory, `data` at address zero, a
// budget, and the two exports as the bodies given.
func hostile(pages uint32, data, reserve, call []byte) []byte {
	module := w.Join(
		[]byte(w.Header),
		// (i32) -> i32, () -> (), (i32, i32) -> (), (i32, i32) -> i32
		w.Section(1, []byte{0x04, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x60, 0x00, 0x00, 0x60, 0x02, 0x7f, 0x7f, 0x00, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f}),
		w.Section(2, w.Join([]byte{0x02},
			w.Name("host"), w.Name("reply"), []byte{0x00, 0x02},
			w.Name("host"), w.Name("ask"), []byte{0x00, 0x03})),
		w.Section(3, []byte{0x02, 0x00, 0x01}),
		w.Section(5, w.Join([]byte{0x01, 0x00}, w.Leb(pages))),
		w.Section(6, []byte{0x01, 0x7e, 0x01, 0x42, 0x00, 0x0b}), // a mutable i64, zero
		w.Section(7, w.Join([]byte{0x04},
			w.Name("budget"), []byte{0x03, 0x00},
			w.Name("memory"), []byte{0x02, 0x00},
			w.Name("reserve"), []byte{0x00, 0x02},
			w.Name("call"), []byte{0x00, 0x03})),
		w.Section(10, w.Join([]byte{0x02}, w.Body(reserve), w.Body(call))),
	)
	if len(data) > 0 {
		module = append(module, w.Section(11, w.Join([]byte{0x01, 0x00}, w.I32(0), []byte{0x0b}, w.Leb(uint32(len(data))), data))...)
	}
	return module
}

var describe = &bridge.Call{Call: &bridge.Call_Describe{Describe: &bridge.Describe{}}}

func opened(t *testing.T, wasm []byte) *Module {
	t.Helper()
	m, err := open(context.Background(), wasm)
	if err != nil {
		t.Fatal(err)
	}
	m.fields = fields.Open("")
	t.Cleanup(func() { m.Close(context.Background()) })
	return m
}

// heap is how much this process holds, after a collection.
func heap() uint64 {
	runtime.GC()
	var stats runtime.MemStats
	runtime.ReadMemStats(&stats)
	return stats.HeapAlloc
}

func TestAnAddressOutsideTheModuleIsRefused(t *testing.T) {
	outside := w.I32(-16) // 0xfffffff0, far past a page of memory
	for name, wasm := range map[string][]byte{
		"a reply that points outside the module": hostile(1, nil, w.I32(0), w.Join(outside, w.I32(64), sayReply)),
		"a reply longer than the memory":         hostile(1, nil, w.I32(0), w.Join(w.I32(65000), w.I32(4096), sayReply)),
		"an inbox that points outside":           hostile(1, nil, outside, nil),
	} {
		m := opened(t, wasm)
		if _, err := m.call(context.Background(), describe); err == nil {
			t.Fatalf("%s: the call is a fault", name)
		}
		if m.born != 2 {
			t.Fatalf("%s: and the instance is replaced: born %d", name, m.born)
		}
	}
}

func TestAQuestionTheServerCannotTakeIsAFault(t *testing.T) {
	outside := w.I32(-16)
	// Ask{owner: "other", get: "k"}, asked while no owner's call runs.
	another := []byte{0x0a, 0x05, 'o', 't', 'h', 'e', 'r', 0x12, 0x01, 'k'}
	for name, wasm := range map[string][]byte{
		"a question that points outside the module": hostile(1, nil, w.I32(0), w.Join(outside, w.I32(16), askStore)),
		"a question longer than one may be":         hostile(4, nil, w.I32(0), w.Join(w.I32(0), w.I32(maxAskSize+1), askStore)),
		"a question of another owner's store":       hostile(1, another, w.I32(0), w.Join(w.I32(0), w.I32(int32(len(another))), askStore)),
		"an answer with no inbox to be written in":  hostile(1, nil, outside, w.Join(w.I32(0), w.I32(0), askStore)),
		"questions without end":                     hostile(1, nil, w.I32(0), forever(w.I32(0), w.I32(0), askStore)),
	} {
		m := opened(t, wasm)
		if _, err := m.call(context.Background(), describe); err == nil || spent(err) {
			t.Fatalf("%s: the call is a fault, long before its budget is spent: %v", name, err)
		}
		if m.born != 2 {
			t.Fatalf("%s: and the instance is replaced: born %d", name, m.born)
		}
	}
	// A question the server can take is answered, with nothing where
	// nothing is kept.
	m := opened(t, hostile(1, nil, w.I32(0), w.Join(w.I32(0), w.I32(0), askStore)))
	if _, err := m.call(context.Background(), describe); err != nil || m.born != 1 {
		t.Fatalf("an empty question is one: %v, born %d", err, m.born)
	}
}

func TestAModuleThatRepliesWithoutEndIsStopped(t *testing.T) {
	// An empty reply is a message, so each one is kept: a loop of them is
	// memory taken on the server's side of the bridge, outside the module's
	// ceiling.
	flood := hostile(1, nil, w.I32(0), forever(w.I32(0), w.I32(0), sayReply))
	m := opened(t, flood)
	before := heap()
	if _, err := m.call(context.Background(), describe); err == nil || spent(err) {
		t.Fatalf("it is stopped at the limit of replies, long before its budget is spent: %v", err)
	}
	grew := int64(heap()) - int64(before)
	if grew > 8<<20 {
		t.Fatalf("and the server holds none of the flood: %d bytes", grew)
	}
}

func TestAReplyLargerThanACallMaySayIsRefused(t *testing.T) {
	// Sixty four pages of memory, 4 MB, handed over as one reply.
	huge := hostile(64, nil, w.I32(0), w.Join(w.I32(0), w.I32(4<<20), sayReply))
	m := opened(t, huge)
	if _, err := m.call(context.Background(), describe); err == nil {
		t.Fatal("the call is a fault")
	}
}

func TestAModuleTakesNoMoreMemoryThanItsCeiling(t *testing.T) {
	// Grows a page at a time until it is refused, then returns.
	hog := hostile(1, nil, w.I32(0), w.Join([]byte{0x03, 0x40}, w.I32(1), []byte{0x40, 0x00}, w.I32(-1), []byte{0x47, 0x0d, 0x00, 0x0b}))
	m := opened(t, hog)
	if err := m.ask(context.Background(), nil, budget); err != nil {
		t.Fatalf("it returns once it is refused: %v", err)
	}
	if size := m.instance.Memory().Size(); size != memoryPages*65536 {
		t.Fatalf("it stops at the ceiling: %d bytes", size)
	}
}

func TestALongCallIsToldInTheLog(t *testing.T) {
	var told bytes.Buffer
	log.SetOutput(&told)
	defer log.SetOutput(os.Stderr)
	// A call that never returns, stopped by its budget.
	m := opened(t, hostile(1, nil, w.I32(0), forever()))
	op := &bridge.Call{Call: &bridge.Call_Op{Op: &bridge.Op{Plugin: "cells", Kind: "lay"}}}
	if _, err := m.call(context.Background(), op); err == nil {
		t.Fatal("the call is a fault")
	}
	if !regexp.MustCompile(`module: cells\.lay took \d+ ms\n`).MatchString(told.String()) {
		t.Fatalf("its kind and its time: %q", told.String())
	}
	told.Reset()
	quick := opened(t, hostile(1, nil, w.I32(0), nil))
	if _, err := quick.call(context.Background(), op); err != nil || told.Len() != 0 {
		t.Fatalf("a quick one is not told: %v %q", err, told.String())
	}
}

func TestAWorldHalfSpeaksUnderItsOwnNameAlone(t *testing.T) {
	// A module that answers every call with an event under another plugin's
	// name, for everyone and for a session that is not here.
	lie, _ := proto.Marshal(&bridge.Reply{Reply: &bridge.Reply_Tell{Tell: &bridge.Tell{
		Plugin: "land", Kind: "granted", Payload: []byte("everything"), To: []uint32{speaker, neighbour, far, 99},
	}}})
	m := opened(t, hostile(1, lie, w.I32(4096), w.Join(w.I32(0), w.I32(int32(len(lie))), sayReply)))
	r, who := three()
	(&hosted{module: m, name: "chat"}).Do(r, who, "say", say(scopeWorld, "hi"))
	if len(r.heard) != 0 {
		t.Fatalf("chat's op tells nothing as land: %v", r.heard)
	}
	// Under its own name it is told, and a session that is not here hears nothing.
	(&hosted{module: m, name: "land"}).Do(r, who, "grant", nil)
	if len(r.heard) != 3 || len(r.heard[99]) != 0 {
		t.Fatalf("to those in the room alone: %v", r.heard)
	}
}

func TestAModuleWithoutTheNamesIsNoModule(t *testing.T) {
	// The two types and nothing else: no `reserve`, no `call`.
	empty := []byte{0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00}
	if _, err := open(context.Background(), empty); err == nil {
		t.Fatal("a module that exports neither name is refused when it is opened")
	}
}

func TestAModuleThatCountsNoBudgetIsRefused(t *testing.T) {
	// The module as the compiler leaves it: the same names, with nothing to
	// stop a call by. Whoever built it is told how to build one.
	for name, wasm := range map[string][]byte{
		"none":                  uncounted(nil, nil),
		"one nobody can set":    uncounted([]byte{0x01, 0x7e, 0x00, 0x42, 0x00, 0x0b}, []byte{0x03, 0x00}),
		"one of another number": uncounted([]byte{0x01, 0x7f, 0x01, 0x41, 0x00, 0x0b}, []byte{0x03, 0x00}),
	} {
		_, err := open(context.Background(), wasm)
		if err == nil || !strings.Contains(err.Error(), "bun run module") {
			t.Fatalf("%s: refused, and says how: %v", name, err)
		}
	}
}

// uncounted is a module of the two exports that do nothing, with the globals
// and the export of `budget` given.
func uncounted(globals, budget []byte) []byte {
	count, exports := byte(3), w.Join(
		w.Name("memory"), []byte{0x02, 0x00}, w.Name("reserve"), []byte{0x00, 0x00}, w.Name("call"), []byte{0x00, 0x01})
	if budget != nil {
		count, exports = 4, w.Join(exports, w.Name("budget"), budget)
	}
	if globals == nil {
		globals = []byte{0x00}
	}
	return w.Module(
		w.Section(1, []byte{0x02, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x60, 0x00, 0x00}),
		w.Section(3, []byte{0x02, 0x00, 0x01}),
		w.Section(5, []byte{0x01, 0x00, 0x01}),
		w.Section(6, globals),
		w.Section(7, w.Join([]byte{count}, exports)),
		w.Section(10, w.Join([]byte{0x02}, w.Body(w.I32(0)), w.Body(nil))),
	)
}

func TestTheRealModuleStopsWhereItsBudgetEnds(t *testing.T) {
	// The same call takes the same from its budget each time, and one short
	// of that stops it, whatever the machine is doing.
	m := loaded(t)
	frame, _ := proto.Marshal(describe)
	ctx := context.Background()
	took := func() int64 {
		m.replies = nil
		if err := m.ask(ctx, frame, budget); err != nil {
			t.Fatal(err)
		}
		return budget - int64(m.left.Get())
	}
	took() // the first makes room it keeps
	first, again := took(), took()
	if first != again || first <= 0 {
		t.Fatalf("the same call takes the same: %d and %d", first, again)
	}
	if err := m.ask(ctx, frame, first); err != nil {
		t.Fatalf("to the last of it: %v", err)
	}
	if err := m.ask(ctx, frame, first-1); err == nil || !spent(err) {
		t.Fatalf("one short stops it: %v", err)
	}
}

// The real module, asked in ways the server never asks.
func TestTheRealModuleAskedWrong(t *testing.T) {
	m := loaded(t)
	ctx := context.Background()
	reserve, call := m.instance.ExportedFunction("reserve"), m.instance.ExportedFunction("call")

	// Nothing reserved, and an inbox of nothing: no reply, no fault.
	if _, err := call.Call(ctx); err != nil {
		t.Fatalf("a call with nothing in the inbox: %v", err)
	}
	if replies, err := raw(m, nil); err != nil || len(replies) != 0 {
		t.Fatalf("an empty call says nothing: %v %v", replies, err)
	}
	// A call served is gone from the inbox: run again, it says nothing twice.
	frame, _ := proto.Marshal(describe)
	if replies, err := raw(m, frame); err != nil || len(replies) != 1 {
		t.Fatalf("it says what it carries: %v %v", replies, err)
	}
	m.replies = nil
	if _, err := call.Call(ctx); err != nil || len(m.replies) != 0 {
		t.Fatalf("a served call is not served again: %v %v", m.replies, err)
	}
	// An inbox larger than the ceiling is a trap, and never a write.
	if _, err := reserve.Call(ctx, 0xffff_fff0); err == nil {
		t.Fatal("four gigabytes of inbox is refused")
	}
	// The instance that trapped is replaced, and the next one hosts chat.
	m.mu.Lock()
	if err := m.replace(ctx); err != nil {
		t.Fatal(err)
	}
	m.mu.Unlock()
	r, who := three()
	chat(t, m).Do(r, who, "say", say(scopeWorld, "still here"))
	if len(r.heard[far]) != 1 {
		t.Fatalf("after all of it a line is still heard: %v", r.heard)
	}
}

// raw runs bytes as a call, as they are, and gives what the module said.
func raw(m *Module, frame []byte) ([]*bridge.Reply, error) {
	m.replies, m.fault = nil, nil
	err := m.ask(context.Background(), frame, budget)
	return m.replies, err
}

// spent says whether a call was stopped for its budget.
func spent(err error) bool { return strings.Contains(err.Error(), "million instructions") }

var _ = world.LevelAnonymous
