package notifications

import (
	"crypto/aes"
	"crypto/cipher"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/hkdf"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"encoding/json/v2"
	"errors"
	"fmt"
	"net/url"
	"strings"
)

// maxPushPayload is the longest payload, in bytes, that fits in the single 4096-byte record that
// every push service accepts: the record holds a 86-byte header, a padding delimiter and a 16-byte
// tag besides the payload.
const maxPushPayload = 3993

// encodeKey encodes bytes as unpadded base64url, the format of VAPID keys and browser keys.
func encodeKey(b []byte) string {
	return base64.RawURLEncoding.EncodeToString(b)
}

// decodeKey decodes base64url or standard base64, with or without padding, and ignores ASCII
// whitespace, as Laravel PHP and Laravel Rust accept the keys that browsers and tools export.
func decodeKey(value string) ([]byte, bool) {
	normalized := make([]byte, 0, len(value))
	for _, c := range []byte(value) {
		switch c {
		case ' ', '\t', '\n', '\f', '\r':
		case '-':
			normalized = append(normalized, '+')
		case '_':
			normalized = append(normalized, '/')
		default:
			normalized = append(normalized, c)
		}
	}
	trimmed := strings.TrimRight(string(normalized), "=")
	if len(normalized)-len(trimmed) > 2 {
		return nil, false
	}
	decoded, err := base64.RawStdEncoding.Strict().DecodeString(trimmed)

	return decoded, err == nil
}

// generateVAPIDKeys returns a new VAPID key pair as unpadded base64url: the public key as an
// uncompressed P-256 point, and the private key as its 32-byte scalar, the format that the
// inertia-notifications:vapid command prints and that Laravel PHP and Laravel Rust read.
func generateVAPIDKeys() (publicKey, privateKey string, err error) {
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		return "", "", err
	}
	public, err := key.PublicKey.Bytes()
	if err != nil {
		return "", "", err
	}
	private, err := key.Bytes()
	if err != nil {
		return "", "", err
	}

	return encodeKey(public), encodeKey(private), nil
}

// vapid is the application's VAPID key pair and contact subject, which sign each push (RFC 8292).
type vapid struct {
	key       *ecdsa.PrivateKey
	publicKey string
	subject   string
}

// newVapid loads a base64url public key and private scalar with a mailto: or https:// subject.
func newVapid(publicKey, privateKey, subject string) (*vapid, error) {
	if publicKey == "" || privateKey == "" {
		return nil, errors.New("notifications: Push needs the VAPID keys in PublicKey and PrivateKey: generate them with the inertia-notifications:vapid command")
	}
	if !strings.HasPrefix(subject, "mailto:") && !strings.HasPrefix(subject, "https://") {
		return nil, errors.New("notifications: the VAPID Subject must use mailto: or https://")
	}
	public, okPublic := decodeKey(publicKey)
	private, okPrivate := decodeKey(privateKey)
	if !okPublic || !okPrivate {
		return nil, errors.New("notifications: the VAPID public key or private key isn't valid base64url")
	}
	key, err := ecdsa.ParseRawPrivateKey(elliptic.P256(), private)
	if err != nil {
		return nil, errors.New("notifications: the VAPID private key isn't a P-256 key")
	}
	derived, err := key.PublicKey.Bytes()
	if err != nil || string(derived) != string(public) {
		return nil, errors.New("notifications: the VAPID public key and private key aren't one pair")
	}

	return &vapid{key: key, publicKey: encodeKey(public), subject: subject}, nil
}

// authorization returns the Authorization header of a push to this endpoint, with a token that
// expires at expiresAt, in Unix seconds.
func (v *vapid) authorization(endpoint *url.URL, expiresAt int64) (string, error) {
	if endpoint.Scheme != "https" || endpoint.Hostname() == "" {
		return "", errors.New("notifications: a push endpoint must use HTTPS")
	}
	claims, err := json.Marshal(struct {
		Audience string `json:"aud"`
		Expires  int64  `json:"exp"`
		Subject  string `json:"sub"`
	}{originOf(endpoint), expiresAt, v.subject})
	if err != nil {
		return "", err
	}
	signed := encodeKey([]byte(`{"typ":"JWT","alg":"ES256"}`)) + "." + encodeKey(claims)
	digest := sha256.Sum256([]byte(signed))
	r, s, err := ecdsa.Sign(rand.Reader, v.key, digest[:])
	if err != nil {
		return "", err
	}
	signature := make([]byte, 64)
	r.FillBytes(signature[:32])
	s.FillBytes(signature[32:])

	return "vapid t=" + signed + "." + encodeKey(signature) + ", k=" + v.publicKey, nil
}

// originOf returns the scheme, host and port of a URL, without the default port, as a browser
// serializes an origin.
func originOf(u *url.URL) string {
	host := asciiLower(u.Hostname())
	if strings.Contains(host, ":") {
		host = "[" + host + "]"
	}
	if port := u.Port(); port != "" && !(u.Scheme == "https" && port == "443" || u.Scheme == "http" && port == "80") {
		host += ":" + port
	}

	return u.Scheme + "://" + host
}

// browserKey parses a browser's P-256 public key, an uncompressed point of 65 bytes.
func browserKey(public []byte) (*ecdh.PublicKey, error) {
	if len(public) != 65 || public[0] != 4 {
		return nil, invalidField("keys.p256dh", "A valid uncompressed P-256 public key is required")
	}
	key, err := ecdh.P256().NewPublicKey(public)
	if err != nil {
		return nil, invalidField("keys.p256dh", "A valid uncompressed P-256 public key is required")
	}

	return key, nil
}

// encrypt encrypts a payload for a browser as one aes128gcm record (RFC 8291), with a fresh
// ECDH key and salt.
func encrypt(payload, browser, auth []byte) ([]byte, error) {
	server, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		return nil, err
	}
	salt := make([]byte, 16)
	if _, err := rand.Read(salt); err != nil {
		return nil, err
	}

	return encryptWith(payload, browser, auth, server, salt)
}

// encryptWith encrypts with the given server key and salt, which tests fix to the RFC 8291
// example's.
func encryptWith(payload, browser, auth []byte, server *ecdh.PrivateKey, salt []byte) ([]byte, error) {
	if len(payload) > maxPushPayload {
		return nil, fmt.Errorf("notifications: the push payload has %d bytes, more than the %d that fit in one record", len(payload), maxPushPayload)
	}
	if len(auth) != 16 {
		return nil, errors.New("notifications: the browser's authentication secret must have 16 bytes")
	}
	peer, err := browserKey(browser)
	if err != nil {
		return nil, err
	}
	shared, err := server.ECDH(peer)
	if err != nil {
		return nil, err
	}
	serverPublic := server.PublicKey().Bytes()
	key, nonce, err := recordKeys(shared, browser, serverPublic, auth, salt)
	if err != nil {
		return nil, err
	}
	block, err := aes.NewCipher(key)
	if err != nil {
		return nil, err
	}
	gcm, err := cipher.NewGCM(block)
	if err != nil {
		return nil, err
	}

	body := make([]byte, 0, 86+len(payload)+1+gcm.Overhead())
	body = append(body, salt...)
	body = binary.BigEndian.AppendUint32(body, 4096)
	body = append(body, byte(len(serverPublic)))
	body = append(body, serverPublic...)
	// The record ends with the delimiter 0x02, as the last record of a message.
	return gcm.Seal(body, nonce, append(append([]byte{}, payload...), 2), nil), nil
}

// recordKeys derives the content encryption key and nonce of a record from the ECDH secret, the
// browser's and the server's public keys, the browser's authentication secret and the salt.
func recordKeys(shared, browser, server, auth, salt []byte) (key, nonce []byte, err error) {
	prk, err := hkdf.Extract(sha256.New, shared, auth)
	if err != nil {
		return nil, nil, err
	}
	info := "WebPush: info\x00" + string(browser) + string(server)
	ikm, err := hkdf.Expand(sha256.New, prk, info, 32)
	if err != nil {
		return nil, nil, err
	}
	prk, err = hkdf.Extract(sha256.New, ikm, salt)
	if err != nil {
		return nil, nil, err
	}
	if key, err = hkdf.Expand(sha256.New, prk, "Content-Encoding: aes128gcm\x00", 16); err != nil {
		return nil, nil, err
	}
	nonce, err = hkdf.Expand(sha256.New, prk, "Content-Encoding: nonce\x00", 12)

	return key, nonce, err
}
