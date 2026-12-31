// The only C ABI is an owned UTF-8 string and its paired deallocator.
package main

// #include <stdlib.h>
import "C"
import (
	"encoding/json"
	"errors"
	"log"
	"regexp"
	"sync"
	"time"
	"unsafe"
)

type fault string

func (f fault) Error() string { return string(f) }

const (
	invalid  fault = "INVALID_INPUT"
	missing  fault = "NOT_FOUND"
	conflict fault = "CONFLICT"
	denied   fault = "DENIED"
)

type operation func(string, string) (string, error)

var methods = map[string]operation{
	"version": func(key, payload string) (string, error) { return "1", nil },
}

// How often each key came in the minute that began with its first time.
type tally struct {
	mu   sync.Mutex
	keys map[string]attempts
}
type attempts struct {
	until time.Time
	count int
}

const mostKeys = 4096

// Counts one more, and says how many. When there is no room for a new key, the one whose minute ends first is forgotten: nobody is
// refused for how many others came.
func (t *tally) count(key string, now time.Time) int {
	t.mu.Lock()
	defer t.mu.Unlock()
	v, known := t.keys[key]
	if !known && len(t.keys) >= mostKeys {
		first := ""
		for k, other := range t.keys {
			if first == "" || other.until.Before(t.keys[first].until) {
				first = k
			}
		}
		delete(t.keys, first)
	}
	if !now.Before(v.until) {
		v = attempts{until: now.Add(time.Minute)}
	}
	v.count++
	if t.keys == nil {
		t.keys = map[string]attempts{}
	}
	t.keys[key] = v
	return v.count
}

func encode(v any) (string, error) { data, err := json.Marshal(v); return string(data), err }
func invoke(op, k, body string) string {
	fn, ok := methods[op]
	if !ok {
		return "UNSUPPORTED"
	}
	result, err := fn(k, body)
	if err == nil {
		return "+" + result
	}
	var public fault
	if errors.As(err, &public) {
		return string(public)
	}
	log.Printf("lilyframe: %s failed (%T)", op, err)
	return "BACKEND"
}

//export lily_call
func lily_call(op, key, body *C.char) (reply *C.char) {
	defer func() {
		if recover() != nil {
			reply = C.CString("BACKEND")
		}
	}()
	return C.CString(invoke(C.GoString(op), C.GoString(key), C.GoString(body)))
}

//export lily_free
func lily_free(ptr *C.char) { C.free(unsafe.Pointer(ptr)) }
func main()                 {}

var idPattern = regexp.MustCompile("^[A-Za-z][A-Za-z0-9_]{0,47}$")
