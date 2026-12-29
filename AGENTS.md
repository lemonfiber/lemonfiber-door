# AGENTS.md — lemonfiber-door

> **Start at the roadmap and board on [lemonfiber.app](https://lemonfiber.app),
> rendered from the report of where every unreleased version stands. Then the
> rules** every repository shares:
> [working in the repositories](https://github.com/lemonfiber/spec/blob/main/50-governance/working-in-the-repositories.md)
> and [the rules for agents](https://github.com/lemonfiber/spec/blob/main/50-governance/ai-contributors.md).
> This file holds only what is true of this repository.

## What this repo is

The guarded door: `ghcr.io/lemonfiber/door`, which `lemonfiber-plugins/door` runs (`OPS-R93`). One
Rust crate that serves the household's ports, 8096 plain and 8920 encrypted, and
speaks `stream.guard@1.1` to the core on 8081, as its own upstream
([ADR-0056](https://github.com/lemonfiber/spec/blob/main/00-overview/decisions/0056-the-guarded-door-is-a-rust-service-that-checks-the-request-it-forwards.md)).
See the spec:
[`30-repos/lemonfiber-door.md`](https://github.com/lemonfiber/spec/blob/main/30-repos/lemonfiber-door.md).

| Module | What it holds |
| --- | --- |
| `target` | A request's target as it arrived, decoded once, and the normal form |
| `rules` | The envelope compiled, what it decides about one request, the token it reads, and the question it asks |
| `client` | Which client a request came from |
| `holding` | The envelope the core applies, kept owner-only under `/state`, and the certificate's digest |
| `kept` | The keys kept out, each as its SHA-256, and the search of a request for one |
| `tries` | Who tried a key kept out, kept under `/state` |
| `joining` | How many websockets were refused for want of a member |
| `keeping` | A file of `/state` written whole and owner-only |
| `serving` | Asking the question or the pass service, and forwarding the target checked |
| `playlist` | A playlist served on a pass, the pass written into every address it holds |
| `listening` | The plain and encrypted ports, HTTP/1.1 with upgrades and HTTP/2 |
| `tls` | The certificate the core writes, read again when it changes |
| `speaking` | `stream.guard@1.1` on the contract port |
| `stopping` | The signals that stop it |

## The rules you cannot break

- **It writes under `/state` alone.** `/config`, where the core writes its key and its
  certificate, is read-only to it; the envelope it is applied is kept in `/state`.
- **It fails closed.** Until the core applies an envelope it answers `503` to every
  household request, and an envelope it cannot compile is refused and never held.
- **A key lemonfiber made at the media server opens nothing here.** The door holds each as
  its SHA-256 alone. Before anything is asked or forwarded it searches the target, the
  host and every header, as they came and with percent-encoding undone once, and answers
  `403` where a key stands in any of them (`ARCH-R1038`). Under a declared token shape of
  one length it looks at every stretch of that length; under one of no one length, at every
  whole run of bytes a token may hold, so a key with such a byte written against it is
  not found there.
- **A key it cannot look for never stops it.** An envelope is enforced whatever it names in
  `kept_out`, and `guarding` answers the keys the door looks for, so the core reads which
  it does not.
- **A request it cannot search whole is refused**, `431`: one beyond 64 KiB, and one with
  more than 2,048 stretches that could be a key. That bounds what the search costs.
- **A try is kept as the key's SHA-256, an address, two moments and a count**, and never
  as anything else the request carried: the newest hundred, each for 30 days after its
  last, written at most once a minute.
- **It reads the target as it arrived and forwards that target.** Every pattern is
  matched against the path as it arrived and decoded once; a byte or live-stream path
  carries no `%` at all; what goes on is the checked target, byte for byte, with only
  `lfpass` taken off and a token put in the query where the declaration says.
- **It compares a path after putting it in order.** A path that goes on unasked is read
  from each of its segments on, and refused where a declared byte, live-stream or refused
  path begins at one. An exempt path, and the name of a web client's own file, is none
  (`ARCH-R304`).
- **It names no media server's routes.** What it enforces is the declaration in the
  envelope; nothing here knows Jellyfin.
- **A live-stream path decides before a refused one.** A request a live-stream path
  covers goes on only on a pass for the live stream it names, even where a refused path
  matches it too; every other request a refused path matches is answered `403` before
  anything is asked (`ARCH-R444`).
- **It believes `X-Forwarded-For` from the envelope's `proxy` alone**, takes that
  proxy's rightmost entry, and tells the media server that one client.
- **A session the pass service hands it goes only into the question and the request it
  forwards**, in a header and never in the query. It is never logged and never answered
  back: a playlist served on a pass loses every token parameter, and an answer whose
  headers or readable body still hold the session is answered `502`.
- **A websocket needs a member.** Where the declaration names `known_at`, a request to open
  one is asked about there with the token it carries, wherever the declaration names one
  read from. None, or a `401` there, is answered `403`; anything else but `200` is answered
  `503`, so an app does not take itself for signed out. No other upgrade is passed on.
  Each refusal is counted, and the log says how many without a token or an address.
- **A live stream named in a query parameter is a route the media server serves an item
  on too**, so the item a byte path places there is asked about with the member's token
  beside the pass.
- **A request carries one member's token**: it is read from the bearer header, the
  header it is presented in, each token parameter, each token header and each field of a
  header the declaration names; the same token in several of them is one token, and different tokens, one place
  carrying a token twice, another spelling and another shape are refused. An
  `Authorization` header naming the bearer scheme, in any case and after any leading
  space, with anything but one space and a token of the declared shape after it is
  refused on every path, and nothing is asked or forwarded. A value in the
  presentation header its template does not hold is no token where the question goes to
  the media server, and refused where it goes to the adapter.
- **A declared field is read as the media server reads it**: under its schemes in any
  case, quoted or not and percent-decoded once. A header naming it twice is refused; one
  holding no token there goes on only where nothing is asked and no other place carries a
  token (`ARCH-R1039`).
- **An item found in a query value is read decoded once**: the parameter carried once
  under its declared spelling, its value matched whole, holding no `+`, no `%` once
  decoded, no dot segment, doubled slash, `;`, backslash, fragment or control character,
  and the item made of unreserved bytes.
- **A question answers only for reading**: a request on a byte or live-stream path that
  is asked about, with any method but `GET` and `HEAD`, is refused.
- **Every query parameter the token reaches the media server in counts**, the one it is
  presented in among them, and a token in one holding `%` or `+` is refused.
- **The adapter is asked in the byte path's space**: `may?space={space}&item={item}`, and
  a byte path naming no space is never asked about there.
- **A question is built from parsed parts**: its scheme and host are those the envelope
  names, its target a path from the root; every item and space is made of plain bytes,
  every token put in a query is percent-encoded, and every pattern is anchored here,
  whatever the declaration writes, so nothing a request carries adds a parameter, a
  segment or a host to what is asked.
- **It reads a target as a lenient reader would**: a path segment ending in a dot or a
  space is refused, every path pattern is matched without regard to case, a query on an
  asked path holding `;` is refused, and a token holding a comma or a space is no token.
- **A question to the adapter carries the member's token alone**, presented as the
  declaration presents it to the media server, and no other header the request carried;
  a request carrying an `Authorization` header that is not that token is refused.
- **No `unwrap`, `expect`, `panic` or indexing** outside tests. The lints in
  `Cargo.toml` are the core's, and every line the tests can reach is reached.
- **Every base image is pinned by tag and digest** (ADR-0025).
- **The manifest is `lemonfiber-plugins/door`'s.** Its posture and its recordings live there, and a
  change here is proved against that manifest's `main`.
- **No Python here.** Every check is this crate's or spec's shared workflows'.
