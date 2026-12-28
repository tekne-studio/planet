// Package mundos checks what mundos signs. mundos says who each person is
// for one entry into one world: a JWT signed with Ed25519, which a world
// reads with the public key it was given and can never forge.
package mundos

import (
	"crypto/ed25519"
	"crypto/x509"
	"encoding/base64"
	"encoding/json"
	"encoding/pem"
	"errors"
	"strings"
	"time"
)

// Leeway is the clock drift allowed on a token's expiry.
const Leeway = 30 * time.Second

// ErrToken is every reason a token is refused. Why is not said: whoever
// holds a bad token is a visitor either way.
var ErrToken = errors.New("the token is not valid")

// Claims is what a token says: the account's id, its name, its level in
// this world as mundos writes it (`admin`, `builder`, `signed_in`,
// `anonymous`), and the avatar it wears.
type Claims struct {
	Sub   string `json:"sub"`
	Name  string `json:"name"`
	Level string `json:"level"`
	// The VRM's URL on mundos's CDN. Absent when the account has none.
	Avatar string `json:"avatar,omitempty"`
	// When it was signed, in seconds since the Unix epoch.
	Iat int64 `json:"iat"`
}

// ParsePublicKey reads the key as mundos hands it over: PEM (SPKI), with its
// newlines escaped so the value fits one line of an env file.
func ParsePublicKey(text string) (ed25519.PublicKey, error) {
	block, _ := pem.Decode([]byte(strings.ReplaceAll(text, `\n`, "\n")))
	if block == nil {
		return nil, errors.New("the public key is not PEM")
	}
	parsed, err := x509.ParsePKIXPublicKey(block.Bytes)
	if err != nil {
		return nil, err
	}
	key, ok := parsed.(ed25519.PublicKey)
	if !ok {
		return nil, errors.New("the public key is not Ed25519")
	}
	return key, nil
}

// Verify reads a token mundos signed for `world`. The signature is checked
// before a claim is believed.
func Verify(token string, key ed25519.PublicKey, world string, now time.Time) (Claims, error) {
	var claims Claims
	// An entry has no scope: a token signed for one thing alone opens no world.
	if !read(token, key, world, "", now, &claims) || claims.Sub == "" {
		return Claims{}, ErrToken
	}
	return claims, nil
}

// Wear is what a proof of an avatar says: the account it was signed for,
// empty for a visitor, and the VRM's URL.
type Wear struct {
	Sub    string `json:"sub"`
	Avatar string `json:"avatar"`
}

// VerifyWear reads the proof that someone in `world` may wear an avatar.
func VerifyWear(token string, key ed25519.PublicKey, world string, now time.Time) (Wear, error) {
	var wear Wear
	if !read(token, key, world, "wear", now, &wear) || wear.Avatar == "" {
		return Wear{}, ErrToken
	}
	return wear, nil
}

// Roll is what mundos says of everyone who holds a role in a world: each
// account's level, by its id. An account it leaves out holds none.
type Roll struct {
	// When the list was about to be read, in milliseconds since the Unix
	// epoch, or one past the number the world holds when that is higher: of
	// two rolls the higher is the newer.
	Number int64             `json:"number"`
	Levels map[string]string `json:"levels"`
}

// VerifyRoll reads the list of who holds a role in `world`.
func VerifyRoll(token string, key ed25519.PublicKey, world string, now time.Time) (Roll, error) {
	var roll Roll
	if !read(token, key, world, "roll", now, &roll) || roll.Number <= 0 {
		return Roll{}, ErrToken
	}
	return roll, nil
}

// read checks a token mundos signed for `world` and `scope`, and only then
// reads its claims into `into`.
func read(token string, key ed25519.PublicKey, world, scope string, now time.Time, into any) bool {
	parts := strings.Split(token, ".")
	if len(parts) != 3 {
		return false
	}
	var header struct {
		Alg string `json:"alg"`
	}
	if !decode(parts[0], &header) || header.Alg != "EdDSA" {
		return false
	}
	signature, err := base64.RawURLEncoding.DecodeString(parts[2])
	if err != nil || !ed25519.Verify(key, []byte(parts[0]+"."+parts[1]), signature) {
		return false
	}

	var body struct {
		Iss string `json:"iss"`
		// The world's name, never an address: a token for one world opens no other.
		Aud string `json:"aud"`
		// The one thing the token is good for. Empty for an entry.
		Scope string `json:"scope"`
		Exp   int64  `json:"exp"`
	}
	if !decode(parts[1], &body) {
		return false
	}
	if body.Iss != "mundos" || body.Aud != world || body.Scope != scope {
		return false
	}
	if body.Exp == 0 || now.After(time.Unix(body.Exp, 0).Add(Leeway)) {
		return false
	}
	return decode(parts[1], into)
}

func decode(part string, into any) bool {
	raw, err := base64.RawURLEncoding.DecodeString(part)
	return err == nil && json.Unmarshal(raw, into) == nil
}
