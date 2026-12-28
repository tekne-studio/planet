package api

import (
	"bytes"
	"crypto/ed25519"
	"log"
	"net/http"
	"net/http/httptest"
	"os"
	"strings"
	"testing"

	pb "github.com/tekne-studio/planet/server/internal/protocol"
)

// signed is the list mundos would sign for this world.
func signed(t *testing.T, private ed25519.PrivateKey, number int64, levels map[string]string) string {
	t.Helper()
	return tokenWith(t, private, map[string]any{"scope": "roll", "number": number, "levels": levels})
}

func roll(t *testing.T, web *httptest.Server, token string) (int, map[string]any) {
	t.Helper()
	return postAs(t, web.URL+"/api/roll", "", []byte(token))
}

func postAs(t *testing.T, url, key string, body []byte) (int, map[string]any) {
	t.Helper()
	request, _ := http.NewRequest("POST", url, bytes.NewReader(body))
	request.Header.Set("Authorization", "Bearer "+key)
	return answered(t, request)
}

// entering is the token of an account's entry, signed `ago` seconds before now.
func entering(t *testing.T, private ed25519.PrivateKey, account, level string, ago int64) string {
	t.Helper()
	return tokenWith(t, private, map[string]any{"sub": account, "level": level, "iat": now.Unix() - ago})
}

func granted(t *testing.T, web *httptest.Server, key string) string {
	t.Helper()
	_, me := call(t, "GET", web.URL+"/api/me", key, nil)
	level, _ := me["level"].(string)
	return level
}

// The four ways a role taken in mundos went on building, each closed by the
// list that leaves the account out.
func TestARoleTakenIsTakenFromEveryKeyAndEverySession(t *testing.T) {
	web, private := hosted(t)
	owner := enter(t, web, entering(t, private, "owner", "admin", 5))["key"].(string)
	call(t, "POST", web.URL+"/api/world", owner, earth)
	key := enter(t, web, entering(t, private, "ada", "builder", 5))["key"].(string)
	other := enter(t, web, entering(t, private, "ada", "builder", 4))["key"].(string)
	page, welcome := linked(t, web, key, &pb.Hello{})
	defer page.CloseNow()
	if welcome.Level != pb.Level_LEVEL_BUILDER {
		t.Fatalf("a builder is welcomed as one: %v", welcome.Level)
	}
	file := func(key string) int {
		status, _ := postAs(t, web.URL+"/api/files", key, []byte("no file of a kind it knows"))
		return status
	}
	if got := file(key); got != http.StatusUnsupportedMediaType {
		t.Fatalf("a builder's file is weighed: %d", got)
	}

	// Taken: the list names the owner alone.
	if status, _ := roll(t, web, signed(t, private, now.UnixMilli(), map[string]string{"owner": "admin"})); status != http.StatusOK {
		t.Fatalf("the list is taken: %d", status)
	}
	if got := hear(t, page, (*pb.ServerMessage).GetGranted); got.Level != pb.Level_LEVEL_SIGNED_IN {
		t.Fatalf("the open socket is told: %v", got)
	}
	for name, held := range map[string]string{"the page's key": key, "the account's other key": other} {
		if got := file(held); got != http.StatusForbidden {
			t.Fatalf("%s sends no file: %d", name, got)
		}
		again, welcome := linked(t, web, held, &pb.Hello{})
		if welcome.Level != pb.Level_LEVEL_SIGNED_IN {
			t.Fatalf("%s opens a socket at the level it has now: %v", name, welcome.Level)
		}
		_ = again.CloseNow()
	}
	// A token signed before the role went opens no more than the list says.
	if who := enter(t, web, entering(t, private, "ada", "builder", 1)); who["level"] != "signed_in" {
		t.Fatalf("a token older than the list: %v", who)
	}
	if got := granted(t, web, owner); got != "admin" {
		t.Fatalf("the owner's stands: %q", got)
	}

	// Given again, the same socket hears it, with no reload.
	roll(t, web, signed(t, private, now.UnixMilli()+1, map[string]string{"owner": "admin", "ada": "admin"}))
	if got := hear(t, page, (*pb.ServerMessage).GetGranted); got.Level != pb.Level_LEVEL_ADMIN {
		t.Fatalf("a role given arrives too: %v", got)
	}
}

func TestAnEntryNewerThanTheListHolds(t *testing.T) {
	web, private := hosted(t)
	roll(t, web, signed(t, private, now.UnixMilli()-5000, map[string]string{"owner": "admin"}))
	older := enter(t, web, entering(t, private, "ada", "signed_in", 10))["key"].(string)
	enter(t, web, entering(t, private, "ada", "builder", 1))
	if got := granted(t, web, older); got != "builder" {
		t.Fatalf("a role given a moment ago holds before its list comes, for the older key too: %q", got)
	}
	enter(t, web, entering(t, private, "ada", "admin", 3))
	if got := granted(t, web, older); got != "builder" {
		t.Fatalf("and an older token brought late changes nothing: %q", got)
	}
}

func TestAnAdminLoweredFoundsNothingAndSwitchesNothing(t *testing.T) {
	web, private := hosted(t)
	key := enter(t, web, entering(t, private, "ada", "admin", 5))["key"].(string)
	roll(t, web, signed(t, private, now.UnixMilli(), map[string]string{"owner": "admin", "ada": "builder"}))
	for route, body := range map[string]any{"/api/world": earth, "/api/plugins": map[string]any{"name": "chat", "on": false}} {
		if status, said := call(t, "POST", web.URL+route, key, body); status != http.StatusForbidden || said["error"] != "level" {
			t.Fatalf("%s: %d %v", route, status, said)
		}
	}
}

// A mundos brought back from a backup, or whose clock was set back, signs
// below what the world holds. It is told the number, goes one past it, and
// its list holds: nothing is passed over in silence.
func TestAMundosThatComesBackBelowGoesOnFromWhatTheWorldHolds(t *testing.T) {
	web, private := hosted(t)
	ahead := now.UnixMilli() + 3_600_000
	roll(t, web, signed(t, private, ahead, map[string]string{"owner": "admin", "ada": "builder"}))
	key := enter(t, web, entering(t, private, "ada", "builder", 0))["key"].(string)

	taken := map[string]string{"owner": "admin"}
	for _, number := range []int64{now.UnixMilli(), ahead} {
		status, said := roll(t, web, signed(t, private, number, taken))
		if status != http.StatusConflict || said["error"] != "old" || int64(said["number"].(float64)) != ahead {
			t.Fatalf("a list not newer is refused, with the number held: %d %v", status, said)
		}
	}
	if got := granted(t, web, key); got != "builder" {
		t.Fatalf("and changes nothing, replayed or not: %q", got)
	}
	if status, _ := roll(t, web, signed(t, private, ahead+1, taken)); status != http.StatusOK {
		t.Fatalf("one past it is taken: %d", status)
	}
	if got := granted(t, web, key); got != "signed_in" {
		t.Fatalf("and holds: %q", got)
	}
}

func TestAListThatIsNotRightLowersNobody(t *testing.T) {
	web, private := hosted(t)
	key := enter(t, web, entering(t, private, "ada", "builder", 5))["key"].(string)
	_, stranger, _ := ed25519.GenerateKey(nil)
	right := map[string]any{"scope": "roll", "number": now.UnixMilli(), "levels": map[string]string{"owner": "admin"}}
	with := func(name string, value any) string {
		claims := map[string]any{}
		for each, held := range right {
			claims[each] = held
		}
		claims[name] = value
		return tokenWith(t, private, claims)
	}
	for name, sent := range map[string]struct {
		token  string
		status int
	}{
		"forged":               {signed(t, stranger, now.UnixMilli(), map[string]string{"owner": "admin"}), http.StatusUnauthorized},
		"of another world":     {with("aud", "atelier"), http.StatusUnauthorized},
		"an entry's token":     {entering(t, private, "ada", "admin", 0), http.StatusUnauthorized},
		"run out":              {with("exp", now.Unix()-3600), http.StatusUnauthorized},
		"of no number":         {with("number", 0), http.StatusUnauthorized},
		"empty":                {with("levels", map[string]string{}), http.StatusUnprocessableEntity},
		"of no admin":          {with("levels", map[string]string{"ada": "builder"}), http.StatusUnprocessableEntity},
		"of a level not known": {with("levels", map[string]string{"owner": "admin", "ada": "king"}), http.StatusBadRequest},
		"nothing":              {"", http.StatusUnauthorized},
	} {
		if status, _ := roll(t, web, sent.token); status != sent.status {
			t.Fatalf("a list %s answers %d", name, status)
		}
		if got := granted(t, web, key); got != "builder" {
			t.Fatalf("a list %s lowers nobody: %q", name, got)
		}
	}
	if status, _ := call(t, "POST", web.URL+"/api/enter", "", map[string]string{"identity": tokenWith(t, private, right)}); status != http.StatusOK {
		t.Fatal(status)
	}
	if who := enter(t, web, tokenWith(t, private, right)); who["level"] != "anonymous" {
		t.Fatalf("and a list opens no door: %v", who)
	}
}

func TestAListIsNeverLogged(t *testing.T) {
	var said strings.Builder
	log.SetOutput(&said)
	defer log.SetOutput(os.Stderr)
	web, private := hosted(t)
	levels := map[string]string{"acc0000000000001": "admin", "acc0000000000002": "builder"}
	roll(t, web, signed(t, private, now.UnixMilli(), levels))
	roll(t, web, signed(t, private, now.UnixMilli(), levels))
	roll(t, web, signed(t, private, now.UnixMilli()+1, map[string]string{"acc0000000000002": "builder"}))
	if strings.Contains(said.String(), "acc0") || !strings.Contains(said.String(), "2 accounts") {
		t.Fatalf("how many, never who: %s", said.String())
	}
}

func TestAWorldAloneHasNoRoll(t *testing.T) {
	web := instance(t, Config{Version: "test"})
	if status, _ := roll(t, web, "x"); status != http.StatusNotFound {
		t.Fatalf("no mundos, no list: %d", status)
	}
}
