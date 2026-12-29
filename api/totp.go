package main

import (
	"crypto/hmac"
	"crypto/sha1"
	"crypto/subtle"
	"encoding/base32"
	"encoding/binary"
	"fmt"
	"time"
)

var b32 = base32.StdEncoding.WithPadding(base32.NoPadding)

// RFC 6238: HMAC-SHA1, 30 second steps, 6 digits.
func totp(key []byte, step int64) string {
	h := hmac.New(sha1.New, key)
	binary.Write(h, binary.BigEndian, uint64(step))
	s := h.Sum(nil)
	o := s[len(s)-1] & 0x0f
	return fmt.Sprintf("%06d", (binary.BigEndian.Uint32(s[o:o+4])&0x7fffffff)%1000000)
}

// matchStep allows one step of clock drift and never accepts a step twice.
func matchStep(secret, code string, now time.Time, last int64) (int64, bool) {
	key, err := b32.DecodeString(secret)
	if err != nil || len(key) == 0 {
		return 0, false
	}
	t := now.Unix() / 30
	for step := t - 1; step <= t+1; step++ {
		if step > last && subtle.ConstantTimeCompare([]byte(totp(key, step)), []byte(code)) == 1 {
			return step, true
		}
	}
	return 0, false
}
