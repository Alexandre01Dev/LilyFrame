package main

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/url"
	"regexp"
	"strings"
	"time"
)

type service struct {
	origin string
	client *http.Client
}

var targets = map[string]service{}
var safePath = regexp.MustCompile("^(/[a-zA-Z0-9_-]+)+$")

func init() {
	methods["connect"] = func(key, origin string) (string, error) {
		if !idPattern.MatchString(key) {
			return "", invalid
		}
		if _, exists := targets[key]; exists {
			return "", conflict
		}
		u, err := url.Parse(origin)
		if err != nil || u.Host == "" || u.User != nil || origin != u.Scheme+"://"+u.Host {
			return "", invalid
		}
		if u.Scheme != "https" && !(u.Scheme == "http" && (u.Hostname() == "127.0.0.1" || u.Hostname() == "::1")) {
			return "", denied
		}
		client := &http.Client{Timeout: 12 * time.Second, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
		targets[key] = service{origin, client}
		return "", nil
	}
	methods["fetch"] = func(key, payload string) (string, error) {
		svc, ok := targets[key]
		if !ok {
			return "", denied
		}
		var in struct{ Method, Path, Body string }
		if json.Unmarshal([]byte(payload), &in) != nil {
			return "", invalid
		}
		switch in.Method {
		case "GET", "POST", "PUT", "PATCH", "DELETE":
		default:
			return "", invalid
		}
		route, err := url.ParseRequestURI(in.Path)
		if err != nil || route.IsAbs() || route.Host != "" || !safePath.MatchString(route.Path) {
			return "", invalid
		}
		ctx, cancel := context.WithTimeout(context.Background(), 12*time.Second)
		defer cancel()
		request, err := http.NewRequestWithContext(ctx, in.Method, svc.origin+in.Path, strings.NewReader(in.Body))
		if err != nil {
			return "", invalid
		}
		request.Header.Set("Accept", "application/json")
		if in.Body != "" {
			request.Header.Set("Content-Type", "application/json")
		}
		reply, err := svc.client.Do(request)
		if err != nil {
			return "", fault("NETWORK")
		}
		defer reply.Body.Close()
		buf, err := io.ReadAll(io.LimitReader(reply.Body, (4<<20)+1))
		if err != nil || len(buf) > 4<<20 {
			return "", fault("LIMIT")
		}
		return encode(map[string]any{"status": reply.StatusCode, "body": string(buf)})
	}
}
