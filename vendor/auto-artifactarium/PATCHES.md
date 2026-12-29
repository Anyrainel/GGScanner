# Local capture-state patch

Source: https://github.com/konkers/auto-artifactarium at
`4ba25fac64b88970143af6bc2a2ef51338e620d0`. Upstream LICENSE and credits are retained.

The pinned source is kept locally to expose `key_exchange_captured()`, a boolean
derived from the token response's successfully decoded session-seed candidates.
No seeds or keys are exposed to the application.

Handshake requests and explicit disconnects now share a connection-state reset:
both KCP directions, the discovered key, session-seed candidates, timestamp and
retained client seed are discarded. A disconnect also blocks subsequent KCP
segments until a new handshake request is observed. Delayed packets from the
closed connection cannot repopulate the cleared inventory while that request is pending.
Initial late-start capture remains allowed as before. The generic established
control event alone cannot reopen a closed stream, because the existing parser
also uses that event for unknown short control codes.

These changes do not alter the upstream cryptographic algorithms. Tests exercise token recognition before inventory, ordinary
dispatch packets, handshake reset and synthetic encrypted KCP frames in both
directions: post-disconnect frames remain blocked until a new login request.
No private capture frames or session material are included in the tests.

## Genshin UID capture and command framing

The typed roster and inventory envelopes and their command IDs follow
[Irminsul's 7.3 dependency](https://github.com/konkers/auto-artifactarium/commit/971b063d65e1ab8a6a411f25422c7a01d4af783c).
The application also retains structural matching for rotated layouts.

GameCommand now retains PacketHead and protobuf body separately. Session seed
timing comes only from the header. A complete decrypted command can be rebuilt
with `to_bytes()` so debug dumps retain framing boundaries. Incoming direction
is preserved through KCP; only incoming dispatch responses whose RSA seed was
decoded establish a token response.

The identity reader recognizes the reviewed 7.3 (retcode 11, key ID 551, RSA
seed 253, game UID 9) and 7.2 (retcode 14, key ID 440, RSA seed 477, game UID 9)
login layouts and verifies the reviewed RSA seed field specifically before
accepting a game UID. Key ID must be supported. It rejects malformed, duplicate,
missing, or multi-schema conflicting identity fields. No account login
identifier, authentication token, seed or key is exported as identity. The
source and capture-validation evidence are recorded in `docs/GENSHIN_EXPORT.md`
and `docs/CAPTURE_UPSTREAM_AUDIT.md`.

Login responses are parsed once for both identity and diagnostics. The
diagnostic layout reports only sanitized field numbers and status values
(`retcode`, key ID, game-UID presence, RSA-seed field numbers and acceptance);
it never reports the UID, account identifier, seed or key. It helps separate a
server-rejected login from a response that decrypts but uses a layout not yet
reviewed. Diagnostic probing does not broaden identity acceptance.

Both KCP directions share one active conversation. Incoming explicit
establishment controls select it; delayed data and controls from retired
conversations cannot replace or clear it. Retired IDs stay blocked for the
listener's lifetime: an acknowledgment reusing an old ID cannot be distinguished
from delayed old traffic with the validated control information. Restart the
listener if the server reuses such an ID. Cryptographic algorithms remain
unchanged.
