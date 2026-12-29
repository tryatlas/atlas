# ADR-0033: An account names its server, and everything follows the account

**Status:** Accepted (2026-12-29). Replaces the rule, kept until now in
`src-tauri/src/auth/config.rs`, that the sign-in host is fixed by the build and never stored.

**For agents:** there is no global service address. In Rust, take a request's address and token
together from one `atlas_endpoints::Access`, read per request; never cache a base URL. In the
renderer, a part of Atlas that lives on the server is asked about with `useServerFeature` before
it is drawn, and a link into the web app starts at `webOrigin()`.
`tests/server-address-contract.test.ts` fails on a service host typed anywhere else.

## Context

The Atlas server can be self-hosted (the community edition). It serves every service from one
address and leaves some of Atlas out: team chat, calls, Spaces, the organisation agent, remote
control and public links. The desktop had each service's address compiled in, in five places, and
a stored credential with nothing saying whose it was. The contract between that server and its
clients is `docs/client-contract.md` in `tryatlas/community`.

## Decision

- **A credential is a server and a token, and they travel together.** The session file records
  the server; one with none recorded is Atlas Cloud's, as every older file is. A 401 clears only
  the token that was refused, and work begun under one account cannot mint as the next.
- **Signing in starts from the choice, every time:** "Atlas Cloud" or "Local server", with the
  address shown in full. An address used before fills the field and is not contacted until
  Continue. The address is checked first: it must be an Atlas server that calls itself by that
  address. Over plain http it must be this computer, or a private-network address
  (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `fc00::/7`), and then the person is told the
  connection is not encrypted and has to choose to go on. Most servers on a home or office
  network have no certificate, and refusing them left no way in. A private address typed with no
  scheme is tried over https, and over http only when nothing answers there; a typed `https://`
  is never lowered. The last three addresses signed in at are offered again, and fill the field.
- **A device keeps one account per server, one of them in use.** Leaving one for another keeps
  it signed in, in a file as private as the active one, and nothing is sent to its server while
  it is aside. This goes further than the contract, which describes one account at a time.
- **Changing account moves the organisation on screen with it.** Organisations record their
  server; an id means nothing to another one. Choosing an organisation on another server changes
  to that account, after the usual questions about running agents and unsaved files. A local
  organisation is adopted by name for Atlas Cloud only.
- **A Project's record goes only where it was bound.** `.atlas/server.json` names the server; the
  outbox waits while another is signed in to, and says so.
- **What a server lacks is not drawn.** Not greyed, no request, no socket. A tab of it left open
  closes. A feature a server does not mention is off.
- **Atlas learns nothing about a self-hosted account.** No id, email, name or organisation goes
  to analytics or with feedback.

## Consequences

- Restoring a parked account can find its session expired; it then signs out like any other.
- A new server-side part of Atlas needs a feature name, in the contract and in `FEATURE_NAMES`
  (`server-name.ts`), and its commands refuse on a server without it (`require_feature`).
- A server that calls itself something else (its `APP_URL` is wrong) or answers over plain http
  outside a private network is refused, with the reason. A host name counts as outside: it does
  not say where it leads.
