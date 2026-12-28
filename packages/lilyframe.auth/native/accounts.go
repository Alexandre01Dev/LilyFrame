package main

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"database/sql"
	"encoding/hex"
	"encoding/json"
	"errors"
	"golang.org/x/crypto/argon2"
	"net/http"
	"os"
	"strings"
	"sync"
	"time"
	"unicode/utf8"
)

func nonce(size int) string {
	data := make([]byte, size)
	if _, err := rand.Read(data); err != nil {
		panic(err)
	}
	return hex.EncodeToString(data)
}
func proof(password, salt string) string {
	return hex.EncodeToString(argon2.IDKey([]byte(password), []byte(salt), 2, 19456, 1, 32))
}
func fingerprint(value string) string {
	h := sha256.Sum256([]byte(value))
	return hex.EncodeToString(h[:])
}
func token(cookies string) string {
	req := http.Request{Header: http.Header{"Cookie": []string{cookies}}}
	c, err := req.Cookie("lily_session")
	if err != nil || len(c.Value) != 64 {
		return ""
	}
	return fingerprint(c.Value)
}

type login struct{ Name, Password string }
type attempts struct {
	at    time.Time
	count int
}

var limiter = map[string]attempts{}
var guard sync.Mutex

func throttle(key string) bool {
	guard.Lock()
	defer guard.Unlock()
	now := time.Now()
	if len(limiter) >= 4096 {
		for k, v := range limiter {
			if now.After(v.at) {
				delete(limiter, k)
			}
		}
		if len(limiter) >= 4096 {
			return true
		}
	}
	v := limiter[key]
	if !now.Before(v.at) {
		v = attempts{now.Add(time.Minute), 0}
	}
	v.count++
	limiter[key] = v
	return v.count > 8
}
func (d *database) user(cookies string) (string, error) {
	id := token(cookies)
	if id == "" {
		return "", denied
	}
	ctx, cancel := timeout()
	defer cancel()
	var u string
	err := d.pool.QueryRowContext(ctx, "SELECT principal FROM lily_sessions WHERE ticket="+d.mark(1)+" AND expires>"+d.mark(2), id, time.Now().Unix()).Scan(&u)
	if errors.Is(err, sql.ErrNoRows) {
		return "", denied
	}
	return u, err
}
func (d *database) authenticate(ctx context.Context, in login, signup bool) (string, error) {
	name := strings.ToLower(strings.TrimSpace(in.Name))
	if !idPattern.MatchString(name) || utf8.RuneCountInString(in.Password) < 12 || len(in.Password) > 512 {
		return "", invalid
	}
	if throttle(name) {
		return "", fault("RATE")
	}
	var salt, stored string
	if signup {
		if os.Getenv("LILY_SIGNUP") != "1" {
			return "", denied
		}
		salt = nonce(16)
		hash := proof(in.Password, salt)
		_, err := d.pool.ExecContext(ctx, "INSERT INTO lily_users (principal,salt,proof) VALUES("+d.marks(3)+")", name, salt, hash)
		if err != nil {
			return "", conflict
		}
	} else {
		err := d.pool.QueryRowContext(ctx, "SELECT salt,proof FROM lily_users WHERE principal="+d.mark(1), name).Scan(&salt, &stored)
		if err != nil && !errors.Is(err, sql.ErrNoRows) {
			return "", err
		}
		if salt == "" {
			salt = nonce(16)
		}
		actual := proof(in.Password, salt)
		if subtle.ConstantTimeCompare([]byte(actual), []byte(stored)) != 1 || err != nil {
			return "", denied
		}
	}
	id := nonce(32)
	expires := time.Now().Add(sessionDuration())
	tx, err := d.pool.BeginTx(ctx, nil)
	if err != nil {
		return "", err
	}
	defer tx.Rollback()
	if _, err = tx.ExecContext(ctx, "DELETE FROM lily_sessions WHERE expires<="+d.mark(1), time.Now().Unix()); err != nil {
		return "", err
	}
	if _, err = tx.ExecContext(ctx, "INSERT INTO lily_sessions(ticket,principal,expires) VALUES("+d.marks(3)+")", fingerprint(id), name, expires.Unix()); err != nil {
		return "", err
	}
	if err = tx.Commit(); err != nil {
		return "", err
	}
	return makeCookie(id, expires), nil
}
func sessionDuration() time.Duration {
	if t, err := time.ParseDuration(os.Getenv("LILY_SESSION_TTL")); err == nil && t > 0 {
		return t
	}
	return 12 * time.Hour
}
func makeCookie(id string, expires time.Time) string {
	c := http.Cookie{Name: "lily_session", Value: id, Path: "/", HttpOnly: true, SameSite: http.SameSiteStrictMode, Secure: os.Getenv("LILY_DEV_HTTP") != "1", Expires: expires}
	if id == "" {
		c.MaxAge = -1
	}
	return c.String()
}
func init() {
	methods["accounts"] = func(_, _ string) (string, error) {
		return "", current.transaction([]statement{
			{SQL: "CREATE TABLE IF NOT EXISTS lily_users (principal VARCHAR(64) PRIMARY KEY, salt VARCHAR(64) NOT NULL, proof VARCHAR(128) NOT NULL)"},
			{SQL: "CREATE TABLE IF NOT EXISTS lily_sessions (ticket VARCHAR(64) PRIMARY KEY, principal VARCHAR(64) NOT NULL, expires BIGINT NOT NULL, FOREIGN KEY (principal) REFERENCES lily_users(principal))"},
		}, "lilyAccountsV1")
	}
	methods["user"] = func(cookie, _ string) (string, error) { return current.user(cookie) }
	for _, op := range []string{"signup", "login"} {
		methods[op] = func(cookie, body string) (string, error) {
			var in login
			if json.Unmarshal([]byte(body), &in) != nil {
				return "", invalid
			}
			ctx, cancel := timeout()
			defer cancel()
			issued, err := current.authenticate(ctx, in, op == "signup")
			if err != nil {
				return "", err
			}
			if old := token(cookie); old != "" {
				if _, err = current.pool.ExecContext(ctx, "DELETE FROM lily_sessions WHERE ticket="+current.mark(1), old); err != nil {
					return "", err
				}
			}
			return issued, nil
		}
	}
	methods["logout"] = func(cookie, _ string) (string, error) {
		ctx, cancel := timeout()
		defer cancel()
		_, err := current.pool.ExecContext(ctx, "DELETE FROM lily_sessions WHERE ticket="+current.mark(1), token(cookie))
		return makeCookie("", time.Unix(1, 0)), err
	}
}
