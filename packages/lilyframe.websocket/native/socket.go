package main

import (
	"context"
	"github.com/coder/websocket"
	"net/http"
	"sync"
	"time"
)

type subscriber struct {
	owner  string
	events chan string
}

var subscriptions = map[*subscriber]bool{}
var socketMu sync.Mutex

func init() {
	methods["sockets"] = func(_, _ string) (string, error) {
		mounts = append(mounts, func(mux *http.ServeMux) {
			mux.HandleFunc("/socket", func(w http.ResponseWriter, r *http.Request) {
				cookie := r.Header.Get("Cookie")
				user, err := current.user(cookie)
				if err != nil {
					http.Error(w, "sign in", 401)
					return
				}
				conn, err := websocket.Accept(w, r, nil)
				if err != nil {
					return
				}
				defer conn.CloseNow()
				sub := &subscriber{user, make(chan string, 16)}
				sub.events <- "ready"
				socketMu.Lock()
				subscriptions[sub] = true
				socketMu.Unlock()
				defer func() { socketMu.Lock(); delete(subscriptions, sub); socketMu.Unlock() }()
				ctx := conn.CloseRead(r.Context())
				timer := time.NewTicker(30 * time.Second)
				defer timer.Stop()
				for {
					select {
					case <-ctx.Done():
						return
					case <-timer.C:
						if who, e := current.user(cookie); e != nil || who != user {
							return
						}
					case msg, ok := <-sub.events:
						if !ok {
							return
						}
						if who, e := current.user(cookie); e != nil || who != user {
							return
						}
						call, cancel := context.WithTimeout(ctx, 4*time.Second)
						err = conn.Write(call, websocket.MessageText, []byte(msg))
						cancel()
						if err != nil {
							return
						}
					}
				}
			})
		})
		return "", nil
	}
	methods["publish"] = func(owner, msg string) (string, error) {
		socketMu.Lock()
		defer socketMu.Unlock()
		for s := range subscriptions {
			if s.owner != owner {
				continue
			}
			select {
			case s.events <- msg:
			default:
				close(s.events)
				delete(subscriptions, s)
			}
		}
		return "", nil
	}
}
