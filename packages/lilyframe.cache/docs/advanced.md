# Distinguish recency from expiry

[Package guide](index.md) · [Setup](setup.md) · [Function reference](reference.md)

Reproduce a cache eviction without sleeping. A clock owned by the test lets the same run exercise an access just before expiry and another exactly on the deadline.

## Prepare the project

Use the [local manifest](examples/project.pad) and [advanced program](examples/advanced.flet) from the same directory. Follow the [setup instructions](setup.md) to install the dependencies, then check this entry point explicitly.

```sh
frog check --no-fix advanced.flet
```

## Walkthrough

Insert two records with a 10 millisecond lifetime. Read A at time 9 to protect it from capacity eviction. Inserting C should evict B. At time 10 read A again to check whether a hit extended its lifetime.

```froglet
import lilyframe.cache.{Cache};

var time = 0;
const entries = Cache(2, 10, fun(): Int { return time; });
entries.put("ada:1", "A");
entries.put("ada:2", "B");
time = 9;
print(entries.get("ada:1") ?? "unexpected miss");
entries.put("ada:3", "C");
print(entries.get("ada:2") ?? "evicted");
time = 10;
print(entries.get("ada:1") ?? "expired");
print(entries.hits);
print(entries.misses);
```

## Run the exercise

```sh
frog run advanced.flet
```

## Expected behavior and recovery

Expect A, then "evicted", then "expired", followed by one hit and two misses. Hits change recency but leave the original expiry intact. A miss may mean eviction, expiry or an unknown key.

## Extend the exercise

Set capacity to zero to test the uncached path. In an owner-scoped repository, include the owner and record id in each cache key and invalidate on writes.

[Review the API and failure cases](reference.md) · [Return to the guide](index.md)
