package main

import (
	"testing"
	"time"
)

// RFC 6238 appendix B vectors, shortened to 6 digits.
func TestTOTP(t *testing.T) {
	key := []byte("12345678901234567890")
	for at, want := range map[int64]string{59: "287082", 1111111109: "081804", 1234567890: "005924", 2000000000: "279037"} {
		if got := totp(key, at/30); got != want {
			t.Errorf("time %d: got %s, want %s", at, got, want)
		}
	}
}

func TestMatchStep(t *testing.T) {
	secret, now := b32.EncodeToString([]byte("12345678901234567890")), time.Unix(59, 0)
	step, ok := matchStep(secret, "287082", now, 0)
	if !ok || step != 1 {
		t.Fatal("current code refused")
	}
	if _, ok := matchStep(secret, "287082", now, step); ok {
		t.Error("used code accepted again")
	}
	if _, ok := matchStep(secret, "287082", now.Add(90*time.Second), 0); ok {
		t.Error("expired code accepted")
	}
	if _, ok := matchStep("", "287082", now, 0); ok {
		t.Error("empty secret accepted")
	}
}

func TestNeedsMFA(t *testing.T) {
	t.Setenv("MFA_REQUIRED_ROLES", "admin,clinician")
	if !needsMFA("admin", false) || !needsMFA("clinician", false) {
		t.Error("required role let through")
	}
	if needsMFA("admin", true) || needsMFA("lab", false) {
		t.Error("blocked without cause")
	}
	t.Setenv("MFA_REQUIRED_ROLES", "")
	if needsMFA("admin", false) {
		t.Error("enforced when turned off")
	}
}
