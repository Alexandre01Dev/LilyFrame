# lilyframe.auth

Accounts and SQL sessions

Call `accounts(app)` after opening the database. `authenticated` guards private routes and supplies the
canonical principal as `ctx.state["user"]`. Signup requires LILY_SIGNUP=1. Names start with an ASCII letter
and use up to 48 letters, digits or underscores. Passwords require 12 characters and at most 512 UTF-8 bytes.
The adapter uses salted Argon2id, a limit of eight tries a minute on a name, random session cookies and hashed tickets in SQL.
Cookies use HttpOnly and SameSite=Strict, with Secure outside local HTTP mode. Set LILY_SESSION_TTL to a
duration such as 2h, default 12h. Supply your own account recovery and access policy.

[Integration example](../../examples/LilyDataDemo/README.md)

## License

Choose AGPL-3.0-only, Community if eligible, or Enterprise by written agreement.
The bundled [licence](LICENSE) includes all three options and the exclusions (EXCLUSIONS.md).
