# lilyframe.cache

Bounded in-process TTL and LRU cache

Construct `Cache(capacity, ttl, clock)` with a millisecond clock. Use `get`, `put`, `forget` and `clear`. A
miss returns null. A zero capacity or TTL disables storage. Counters track hits and misses. Give each
authorization scope its own keys. The LRU list is designed for small caches and reorders entries linearly.
There is no cross-process invalidation.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
