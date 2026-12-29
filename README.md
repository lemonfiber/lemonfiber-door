# lemonfiber-door

The guarded door in a [lemonfiber](https://github.com/lemonfiber/lemonfiber) stack: the
one service the household reaches the media server's bytes through. Before a stream, a
picture or a file goes out, it asks the media server whether the member presenting the
request may see that item, or asks lemonfiber's pass service about a live stream, and it
refuses what no question covers. What it enforces is the declaration lemonfiber applies
to it over the `stream.guard` contract, which it speaks itself.

This repository builds `ghcr.io/lemonfiber/door`. You do not run it yourself:
[`lemonfiber-plugins/door`](https://github.com/lemonfiber-plugins/door) runs it and pins it by digest.

## What is here

| Path | What it is |
| --- | --- |
| `src/` | The door: one Rust crate |
| `Dockerfile` | Its image, distroless and non-root |

It serves the household on 8096, and on 8920 with the certificate lemonfiber writes
into its configuration directory, read-only to it, and speaks `stream.guard@1` to
lemonfiber on 8081. The envelope lemonfiber applies is kept in `/state`, the one
directory it writes.

## What the door refuses

**An app that no longer updates by itself.** A media server tells an app what changes, such
as something new in the library or somebody pressing play from another room, over a
websocket. Where the media server's declaration says how a signed-in member is told apart,
the door opens one only for a member. An app that sends no token when it opens its
websocket no longer hears those changes and shows them when it asks again; signing in,
browsing and playing do not use it. Emby's and Jellyfin's own web clients send their token.
Not measured on Emby's apps. The door's log counts each websocket it refuses, without a
token or an address:

```text
door: websockets refused since it started: 3 with no token the media server accepts, 0 because the media server did not say whether it does
```

**What it does not hide.** Somebody who is signed in to Emby can ask who else is signed in,
on which device and from which address. Jellyfin tells that to its administrators alone,
and everybody else about their own devices.

**One of lemonfiber's own keys.** The door refuses a request that carries a key lemonfiber
made at the media server for a service of its own, and `lemonfiber doctor` names who tried.
Two uses are not seen: one from inside the stack's networks or on this machine, which does
not pass the door, and, on a media server whose tokens have no one length, such as Plex, a
key with another letter, digit, `.`, `_` or `-` written against it. The second is reasoned
from the declared shape and not measured on Plex.

**A very long request.** One whose address and headers are beyond 64 KiB together, or that
holds more than 2,048 stretches that could be a key, is answered `431`.

## Checks

```sh
just ci
```

Its format, its lints, its tests with every line they can reach reached, its dependency
policy, spelling and links. The image is built and run under the posture
`lemonfiber-plugins/door`'s manifest declares in CI.

## How it is published

A commit on `main` that changes what the image is built from builds `linux/amd64` and
`linux/arm64` under one index, tagged `main-<commit>`, and moves `lemonfiber-plugins/door`'s pin to
it on a pull request there. The release train never tags this repository. The
specification has the details:
[`30-repos/lemonfiber-door.md`](https://github.com/lemonfiber/spec/blob/main/30-repos/lemonfiber-door.md).

## Contributing and security

Read the [contributing guide](https://github.com/lemonfiber/spec/blob/main/50-governance/contributing.md)
before opening a pull request. Report a vulnerability as the
[security policy](https://github.com/lemonfiber/.github/blob/main/SECURITY.md)
describes, not in a public issue.

## Licence

[Hippocratic License 3.0](LICENSE).
