package notifications

import (
	"crypto/aes"
	"crypto/cipher"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/sha256"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"math/big"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"strings"
	"testing"
	"time"
)

// The example of RFC 8291, appendix A.
const (
	rfcPlaintext     = "When I grow up, I want to be a watermelon"
	rfcServerPrivate = "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw"
	rfcBrowserKey    = "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"
	rfcBrowserSecret = "q1dXpw3UpT5VOmu_cf_v6ih07Aems3njxI-JWgLcM94"
	rfcSalt          = "DGv6ra1nlYgDCS1FRnbzlw"
	rfcAuth          = "BTBZMqHH6r4Tts7J_aSIgg"
	rfcShared        = "kyrL1jIIOHEzg3sM2ZWRHDRB62YACZhhSlknJ672kSs"
	rfcMessage       = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
)

func mustDecode(t *testing.T, value string) []byte {
	t.Helper()

	decoded, ok := decodeKey(value)
	if !ok {
		t.Fatalf("%q isn't base64url", value)
	}

	return decoded
}

// open decrypts an aes128gcm push body for the browser with this private key and secret.
func open(t *testing.T, body []byte, browser *ecdh.PrivateKey, auth []byte) []byte {
	t.Helper()

	if len(body) < 86 || body[20] != 65 || string(body[16:20]) != "\x00\x00\x10\x00" {
		t.Fatalf("the body has no aes128gcm header of a 4096-byte record and a 65-byte key: % x", body[:min(len(body), 21)])
	}
	server, err := ecdh.P256().NewPublicKey(body[21:86])
	if err != nil {
		t.Fatal(err)
	}
	shared, err := browser.ECDH(server)
	if err != nil {
		t.Fatal(err)
	}
	key, nonce, err := recordKeys(shared, browser.PublicKey().Bytes(), body[21:86], auth, body[:16])
	if err != nil {
		t.Fatal(err)
	}
	block, _ := aes.NewCipher(key)
	gcm, _ := cipher.NewGCM(block)
	plain, err := gcm.Open(nil, nonce, body[86:], nil)
	if err != nil {
		t.Fatalf("the record doesn't open: %v", err)
	}

	return plain
}

// OpenPush decrypts a push for the browser of RFC 8291's example, whose keys the tests of
// package notifications_test subscribe with, and returns its payload.
func OpenPush(t *testing.T, body []byte) []byte {
	t.Helper()

	browser, err := ecdh.P256().NewPrivateKey(mustDecode(t, rfcBrowserSecret))
	if err != nil {
		t.Fatal(err)
	}
	plain := open(t, body, browser, mustDecode(t, rfcAuth))
	if len(plain) == 0 || plain[len(plain)-1] != 2 {
		t.Fatalf("the push has no delimiter of a last record: %q", plain)
	}

	return plain[:len(plain)-1]
}

func TestEncryptionMatchesTheExampleOfRFC8291(t *testing.T) {
	server, err := ecdh.P256().NewPrivateKey(mustDecode(t, rfcServerPrivate))
	if err != nil {
		t.Fatal(err)
	}
	browser, err := ecdh.P256().NewPrivateKey(mustDecode(t, rfcBrowserSecret))
	if err != nil {
		t.Fatal(err)
	}
	if encodeKey(browser.PublicKey().Bytes()) != rfcBrowserKey {
		t.Fatal("the browser's private key of the example doesn't give its public key")
	}
	shared, _ := server.ECDH(browser.PublicKey())
	if encodeKey(shared) != rfcShared {
		t.Fatalf("the shared secret is %s, want %s", encodeKey(shared), rfcShared)
	}

	body, err := encryptWith([]byte(rfcPlaintext), mustDecode(t, rfcBrowserKey), mustDecode(t, rfcAuth), server, mustDecode(t, rfcSalt))
	if err != nil {
		t.Fatal(err)
	}
	if got := encodeKey(body); got != rfcMessage {
		t.Errorf("the message is\n%s\nwant\n%s", got, rfcMessage)
	}
	if plain := open(t, mustDecode(t, rfcMessage), browser, mustDecode(t, rfcAuth)); string(plain) != rfcPlaintext+"\x02" {
		t.Errorf("the example opens as %q", plain)
	}
}

func TestEachPushHasAKeyAndSaltOfItsOwn(t *testing.T) {
	browser, _ := ecdh.P256().GenerateKey(nil)
	auth := []byte("0123456789abcdef")
	first, err := encrypt([]byte("hello"), browser.PublicKey().Bytes(), auth)
	if err != nil {
		t.Fatal(err)
	}
	second, _ := encrypt([]byte("hello"), browser.PublicKey().Bytes(), auth)
	if string(first[:16]) == string(second[:16]) || string(first[21:86]) == string(second[21:86]) {
		t.Error("two pushes share a salt or a key")
	}
	if plain := open(t, first, browser, auth); string(plain) != "hello\x02" {
		t.Errorf("the push opens as %q", plain)
	}

	if _, err := encrypt(make([]byte, maxPushPayload+1), browser.PublicKey().Bytes(), auth); err == nil {
		t.Error("a payload over one record is encrypted")
	}
	if _, err := encrypt([]byte("hello"), browser.PublicKey().Bytes(), auth[:15]); err == nil {
		t.Error("a 15-byte authentication secret is accepted")
	}
	invalid := append([]byte{4}, make([]byte, 64)...)
	if _, err := encrypt([]byte("hello"), invalid, auth); err == nil {
		t.Error("a point that isn't on the curve is accepted")
	}
}

func TestTheVAPIDTokenIsSignedWithES256(t *testing.T) {
	public, private, err := generateVAPIDKeys()
	if err != nil {
		t.Fatal(err)
	}
	if len(mustDecode(t, private)) != 32 || len(mustDecode(t, public)) != 65 {
		t.Fatalf("the keys have %d and %d bytes, want a 32-byte scalar and a 65-byte point", len(mustDecode(t, private)), len(mustDecode(t, public)))
	}
	key, err := newVapid(public, private, "mailto:push@acme.test")
	if err != nil {
		t.Fatal(err)
	}

	for endpoint, audience := range map[string]string{
		"https://updates.push.services.mozilla.com:8443/path": "https://updates.push.services.mozilla.com:8443",
		"https://FCM.googleapis.com:443/fcm/send/device":      "https://fcm.googleapis.com",
	} {
		u, _ := url.Parse(endpoint)
		authorization, err := key.authorization(u, 1234)
		if err != nil {
			t.Fatal(err)
		}
		token, k, ok := strings.Cut(strings.TrimPrefix(authorization, "vapid t="), ", k=")
		if !ok || !strings.HasPrefix(authorization, "vapid t=") || k != public {
			t.Fatalf("the Authorization header is %q", authorization)
		}
		parts := strings.Split(token, ".")
		if len(parts) != 3 {
			t.Fatalf("the token has %d parts", len(parts))
		}
		if header := string(mustDecode(t, parts[0])); header != `{"typ":"JWT","alg":"ES256"}` {
			t.Errorf("the header is %s", header)
		}
		var claims map[string]any
		if err := json.Unmarshal(mustDecode(t, parts[1]), &claims); err != nil {
			t.Fatal(err)
		}
		want := map[string]any{"aud": audience, "exp": float64(1234), "sub": "mailto:push@acme.test"}
		if len(claims) != len(want) || claims["aud"] != want["aud"] || claims["exp"] != want["exp"] || claims["sub"] != want["sub"] {
			t.Errorf("the claims are %v, want %v", claims, want)
		}

		signature := mustDecode(t, parts[2])
		if len(signature) != 64 {
			t.Fatalf("the signature has %d bytes, want 64", len(signature))
		}
		verifier, err := ecdsa.ParseUncompressedPublicKey(elliptic.P256(), mustDecode(t, public))
		if err != nil {
			t.Fatal(err)
		}
		digest := sha256.Sum256([]byte(parts[0] + "." + parts[1]))
		r, s := new(big.Int).SetBytes(signature[:32]), new(big.Int).SetBytes(signature[32:])
		if !ecdsa.Verify(verifier, digest[:], r, s) {
			t.Error("the signature doesn't verify with the public key")
		}
		digest[0] ^= 1
		if ecdsa.Verify(verifier, digest[:], r, s) {
			t.Error("the signature verifies another token")
		}
	}

	if _, err := key.authorization(&url.URL{Scheme: "http", Host: "fcm.googleapis.com"}, 1234); err == nil {
		t.Error("an http endpoint gets a token")
	}
}

func TestVAPIDKeysMustBeOnePairWithAContactSubject(t *testing.T) {
	public, private, _ := generateVAPIDKeys()
	_, unrelated, _ := generateVAPIDKeys()
	for name, keys := range map[string][3]string{
		"mismatched keys":       {public, unrelated, "https://acme.test"},
		"a subject without URL": {public, private, "push@acme.test"},
		"an http subject":       {public, private, "http://acme.test"},
		"a missing private key": {public, "", "mailto:push@acme.test"},
		"a short private key":   {public, private[:20], "mailto:push@acme.test"},
		"a public key of junk":  {"not a key!", private, "mailto:push@acme.test"},
	} {
		if _, err := newVapid(keys[0], keys[1], keys[2]); err == nil {
			t.Errorf("%s are accepted", name)
		}
	}
	// Keys pasted with padding, whitespace or standard base64 still load.
	padded := strings.NewReplacer("-", "+", "_", "/").Replace(private) + "=\n"
	if _, err := newVapid(" "+public, padded, "mailto:push@acme.test"); err != nil {
		t.Errorf("padded keys: %v", err)
	}
	if _, ok := decodeKey("QUJD==="); ok {
		t.Error("three padding characters decode")
	}
}

func TestOnlyListedPushServicesAreAccepted(t *testing.T) {
	p := &pusher{config: defaultPush()}
	for _, endpoint := range []string{
		"https://fcm.googleapis.com/fcm/send/abc",
		"https://FCM.GoogleAPIs.com/fcm/send/abc",
		"https://updates.push.services.mozilla.com/wpush/v2/abc",
		"https://web.push.apple.com/abc",
		"https://sub.a.push.apple.com/p",
		"https://wns2-par02p.notify.windows.com/w/?token=abc",
		"https://updates.push.services.mozilla.com:8443/path",
	} {
		if _, ok := p.endpoint(endpoint); !ok {
			t.Errorf("%s is refused", endpoint)
		}
	}
	for _, endpoint := range []string{
		"http://fcm.googleapis.com/p",
		"https://push.apple.com/p",
		"https://notpush.apple.com/p",
		"https://fcm.googleapis.com.attacker.test/p",
		"https://a.push.apple.com@localhost/p",
		"https://name@fcm.googleapis.com/p",
		"https://fcm.googleapis.com/p#fragment",
		"https://fcm.googleapis.com/p#",
		"https://fcm.googleapis.com/a b",
		"https://fcm.googleapis.com/a\\b",
		"https://a..push.apple.com/p",
		"https://a_b.push.apple.com/p",
		"https://fcm.googleapis.com/" + strings.Repeat("a", 2048),
		// U+212A is the Kelvin sign, which Unicode case folding turns into a k.
		"https://\u212Aa.push.apple.com/p",
	} {
		if _, ok := p.endpoint(endpoint); ok {
			t.Errorf("%s is accepted", endpoint)
		}
	}
}

func TestThePayloadMatchesTheSharedFixture(t *testing.T) {
	raw, err := os.ReadFile("../tests/Fixtures/push.json")
	if err != nil {
		t.Skip("the shared fixtures are not in the module")
	}
	want := jsontext.Value(raw)
	if err := want.Compact(); err != nil {
		t.Fatal(err)
	}
	payload := pushPayload{
		ID:        "9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47",
		Title:     "Invoice INV-7 paid",
		Body:      "Paid by card.",
		Navigate:  "https://acme.test/_inertia-notifications/9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47/open",
		Tag:       "inertiaui-inbox-9d3c1b6e-0b7a-4c1e-9a64-5f0d2a8e1c47",
		Icon:      "https://acme.test/avatars/sophie.png",
		Lang:      "en",
		Timestamp: 1794938400000,
		Context:   "5e2800deb8d23927533bbbae89e7b58b",
	}
	got, err := payload.json()
	if err != nil {
		t.Fatal(err)
	}
	// Byte for byte, as Laravel PHP's test compares it, so the key order and escaping match too.
	if string(got) != string(want) {
		t.Errorf("the payload is\n%s\nwant\n%s", got, want)
	}
	if topic := payload.topic(); len(topic) != 22 || strings.ContainsAny(topic, "+/=") {
		t.Errorf("the topic is %q, want 22 base64url characters", topic)
	}

	bare, _ := pushPayload{ID: "one", Title: "Renew the domain", Navigate: "https://acme.test/open", Tag: "inertiaui-inbox-one"}.json()
	if want := `{"web_push":8030,"notification":{"title":"Renew the domain","navigate":"https://acme.test/open","tag":"inertiaui-inbox-one","silent":false,"dir":"auto","data":{"id":"one"}},"mutable":true}`; string(bare) != want {
		t.Errorf("a payload without a body, icon or context is\n%s", bare)
	}
}

func TestLongPushesAreShortenedToOneRecord(t *testing.T) {
	decode := func(raw []byte) map[string]any {
		var envelope struct {
			Notification map[string]any `json:"notification"`
		}
		if err := json.Unmarshal(raw, &envelope); err != nil {
			t.Fatal(err)
		}

		return envelope.Notification
	}

	long := strings.Repeat("Paid by card. ", 400)
	raw, err := pushPayload{ID: "one", Title: "Invoice INV-7 paid", Body: long, Navigate: "https://app.test/open"}.json()
	if err != nil {
		t.Fatal(err)
	}
	notification := decode(raw)
	shortened, _ := notification["body"].(string)
	if len(raw) > maxPushPayload || len(raw) < maxPushPayload-20 || notification["title"] != "Invoice INV-7 paid" ||
		!strings.HasSuffix(shortened, "…") || !strings.HasPrefix(long, strings.TrimSuffix(shortened, "…")) {
		t.Errorf("a long body gives %d bytes and %.80v", len(raw), notification)
	}

	raw, err = pushPayload{ID: "one", Title: strings.Repeat("€", 4000), Body: strings.Repeat(`"`, 3000), Navigate: "https://app.test/open"}.json()
	if err != nil {
		t.Fatal(err)
	}
	notification = decode(raw)
	if len(raw) > maxPushPayload || notification["body"] != nil || !strings.HasSuffix(notification["title"].(string), "…") ||
		notification["navigate"] != "https://app.test/open" {
		t.Errorf("a long title and escaped body give %d bytes and %v", len(raw), notification)
	}

	fits := strings.Repeat("a", 3600)
	raw, _ = pushPayload{ID: "one", Title: "Title", Body: fits, Navigate: "https://app.test/open"}.json()
	if decode(raw)["body"] != fits {
		t.Error("a body that fits is shortened")
	}

	if _, err := (pushPayload{ID: "one", Title: "Title", Navigate: strings.Repeat("x", 4000)}).json(); err == nil {
		t.Error("a push that doesn't fit without its title is encoded")
	}
}

func TestPushSettingsAreCheckedOnceEnabled(t *testing.T) {
	public, private, _ := generateVAPIDKeys()
	valid := PushConfig{Enabled: true, PublicKey: public, PrivateKey: private, Subject: "mailto:push@acme.test", TTL: time.Hour, Icon: "https://acme.test/icon.png"}
	if err := valid.validate(); err != nil {
		t.Fatal(err)
	}
	for name, change := range map[string]func(p *PushConfig){
		"no keys":                   func(p *PushConfig) { p.PublicKey, p.PrivateKey = "", "" },
		"no subject":                func(p *PushConfig) { p.Subject = "" },
		"a negative TTL":            func(p *PushConfig) { p.TTL = -time.Second },
		"a TTL of part of a second": func(p *PushConfig) { p.TTL = 1500 * time.Millisecond },
		"a relative icon":           func(p *PushConfig) { p.Icon = "/icon.png" },
	} {
		invalid := valid
		change(&invalid)
		if err := invalid.validate(); err == nil || !strings.HasPrefix(err.Error(), "notifications: ") {
			t.Errorf("%s gives %v", name, err)
		}
		invalid.Enabled = false
		if err := invalid.validate(); err != nil {
			t.Errorf("%s is checked while push is off: %v", name, err)
		}
	}
}

func TestTheHTTPSTransportSendsTheHeadersOfRFC8030(t *testing.T) {
	var header http.Header
	server := httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		header = r.Header
		switch r.URL.Path {
		case "/gone":
			w.WriteHeader(http.StatusGone)
			_, _ = w.Write([]byte(`{"code": 410, "reason": "push subscription has\nunsubscribed or expired."}`))
		case "/moved":
			http.Redirect(w, r, "/elsewhere", http.StatusFound)
		default:
			w.WriteHeader(http.StatusCreated)
		}
	}))
	defer server.Close()
	transport := newHTTPTransport()
	transport.client.Transport = server.Client().Transport
	push := func(path string) PushRequest {
		endpoint, _ := url.Parse(server.URL + path)

		return PushRequest{Endpoint: endpoint, Body: []byte("encrypted"), Authorization: "vapid t=token, k=key", TTL: 24 * time.Hour, Topic: "topic"}
	}

	response, err := transport.Post(t.Context(), push("/device"))
	if err != nil || response != (PushResponse{Status: http.StatusCreated}) {
		t.Fatalf("the push gives %v and %v", response, err)
	}
	for key, want := range map[string]string{
		"Content-Type": "application/octet-stream", "Content-Encoding": "aes128gcm", "Urgency": "normal",
		"Ttl": "86400", "Topic": "topic", "Authorization": "vapid t=token, k=key",
	} {
		if got := header.Get(key); got != want {
			t.Errorf("the %s header is %q, want %q", key, got, want)
		}
	}

	response, _ = transport.Post(t.Context(), push("/gone"))
	if response != (PushResponse{Status: http.StatusGone, Reason: "push subscription has unsubscribed or expired."}) {
		t.Errorf("a refusal gives %+v", response)
	}
	if response, _ := transport.Post(t.Context(), push("/moved")); response.Status != http.StatusFound {
		t.Errorf("a redirect is followed to %d", response.Status)
	}
	insecure := push("/device")
	insecure.Endpoint.Scheme = "http"
	if _, err := transport.Post(t.Context(), insecure); !errors.Is(err, errUnreachable) {
		t.Errorf("an http endpoint gives %v", err)
	}
	server.Close()
	if _, err := transport.Post(t.Context(), push("/device")); !errors.Is(err, errUnreachable) {
		t.Errorf("a push service that's down gives %v", err)
	}
	if reason := refusal(http.StatusTooManyRequests, []byte(strings.Repeat("é", 300))); reason != strings.Repeat("é", 200) {
		t.Errorf("a long refusal gives %q", reason)
	}
	if reason := refusal(http.StatusBadRequest, []byte(`{"error": {"message": "Bad key"}}`)); reason != "Bad key" {
		t.Errorf("a refusal with an error object gives %q", reason)
	}
	if reason := refusal(http.StatusBadRequest, nil); reason != "Bad Request" {
		t.Errorf("an empty refusal gives %q", reason)
	}
}
