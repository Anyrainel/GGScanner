# Genshin export identity

Genshin OCR and packet capture export GOOD v3. Packet captures, both one-time
and continuous, require a verified login UID and include `metadata.uid` in every
successful export. OCR and previously saved exports may omit identity metadata.

The optional GGScanner extension is:

```json
{
  "format": "GOOD",
  "version": 3,
  "metadata": { "uid": "123456789", "nickname": "Test Traveler" }
}
```

The example is abbreviated and uses fictional identity. Both fields are optional
strings. `uid` means the in-game account UID, not a HoYoverse login identifier,
an equipment GUID, or a generated scanner/session ID. `nickname` is the mutable
in-game display name and must not be used as an account identifier. A producer
must populate identity only from a validated source for the same account and
login as the inventory. One-time packet exports and the `data` object of
continuous responses carry the same verified UID metadata.

Genshin packet capture reads the public game UID from a successful incoming
login response and exports it as `metadata.uid`. The game UID remains in
field 9 across the reviewed [7.3](https://github.com/MeChen618/AstaPS/blob/d763a4a928fdac7c67cf18a4921845124cbeeaec/src/main/proto/GetPlayerTokenRsp.proto)
and [7.2](https://github.com/MeChen618/AstaPS/blob/a49f51aa6f2787ffbc25cee46801b70dee860d23/src/main/proto/GetPlayerTokenRsp.proto)
layouts. Exactly one full layout must validate, including its own success
status and login proof. The HoYoverse account identifier is excluded.

For 7.3, the character and store notifications have typed readers for small
batches. The generic readers still cover other command IDs and wrappers.
Character and item batches merge by identity within a login. One-time
export waits for the selected categories. Continuous sync waits for the
roster, weapons and artifacts, then adds achievements when available.

Packet headers and bodies are decoded separately. In particular, the legacy
`PacketHead.user_id` schema field is not an identity source; current retained
Genshin headers do not contain it. No UID is inferred from other integers, item
GUIDs, or custom character names. After UID verification, both export paths
accept an optional nickname from incoming PlayerDataNotify with a server clock
and a matching player property map. Missing or unfamiliar layouts leave the
nickname absent. A nickname never selects an account. OCR omits identity.

Identity belongs to the active incoming KCP conversation. A login request,
disconnect, or newly verified token response clears both identity and inventory;
reconnecting to the same UID also starts a new continuous snapshot session.
Traffic from retired conversations cannot repopulate the current account.
If the server reuses a retired conversation ID within one running listener,
restart that listener; a reused-ID acknowledgment cannot currently be
distinguished from delayed old traffic.
Both one-time and continuous capture wait for a verified UID and the selected
initial data before completing. An unsupported token identity layout reports a
capture error with instructions to update GGScanner and log in again. Inventory
alone cannot complete capture or produce an anonymous public packet export.

Consumers continue to accept existing GOOD and OCR exports with no metadata.
Automatic website sync routes UID-bearing data to the matching account,
binding an unbound Default if no match exists, then creating a profile only
when neither exists. Data without a UID routes to Default. The currently
viewed profile does not select the destination. Manual imports can offer an
explicit account-binding review. This fallback is an import rule, not permission
for GGScanner packet capture to omit its UID.

## When login UID verification fails

No new capture export is available. For a manual import, use an OCR export
and confirm the destination account. A previously saved file may belong to
a different session.

Run `python scripts/check_capture_apps.py` from GGScanner with Python 3.11+
to compare the dependency commits in the public [Irminsul](https://github.com/konkers/irminsul/blob/main/Cargo.lock)
and [Moongazer (望月)](https://github.com/Moongazer-Project/Moongazer/blob/main/Cargo.lock)
lockfiles with `docs/capture-upstreams.json`. The read-only check exits with
0 for matching revisions, 1 for differences requiring review, or 2 if either
comparison could not be verified. It makes no changes to the reviewed
revisions. Matching commits alone cannot establish login compatibility.
