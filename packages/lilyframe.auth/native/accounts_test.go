package main

import (
	"fmt"
	"testing"
	"time"
)

// Somebody who tries thousands of invented names closes the door to nobody.
func TestOthersTriesRefuseNobody(t *testing.T) {
	if throttle("ada") {
		t.Fatal("refused at the first try")
	}
	for i := range 3 * 4096 {
		if throttle(fmt.Sprintf("invented%d", i)) {
			t.Fatalf("the invented name %d was refused at its first try", i)
		}
	}
	for _, name := range []string{"ada", "grace"} {
		if throttle(name) {
			t.Fatalf("%s is refused for the others' tries", name)
		}
	}
	refused := 0
	for range 12 {
		if throttle("linus") {
			refused++
		}
	}
	if refused != 4 {
		t.Fatalf("%d of 12 tries on one name were refused, not 4", refused)
	}
}

func TestTallyForgetsWhoEndsFirst(t *testing.T) {
	var all tally
	at := time.Now()
	for i := range mostKeys {
		all.count(fmt.Sprint(i), at.Add(time.Duration(i)*time.Millisecond))
	}
	if n := all.count("7", at.Add(5*time.Second)); n != 2 || len(all.keys) != mostKeys {
		t.Fatalf("a known key: %d, %d keys", n, len(all.keys))
	}
	all.count("new", at.Add(5*time.Second))
	if _, there := all.keys["0"]; there || len(all.keys) != mostKeys {
		t.Fatalf("the first is still there, of %d keys", len(all.keys))
	}
	if n := all.count("7", at.Add(2*time.Minute)); n != 1 {
		t.Fatalf("%d after its minute", n)
	}
}
