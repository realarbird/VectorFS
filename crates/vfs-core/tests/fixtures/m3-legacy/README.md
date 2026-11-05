# M3 legacy serialization baseline

Captured with the unmodified native shared types and recording codec at main
`3d90055`, before introducing any systems field. Inputs came from the existing
analytic derivative and autopilot fixtures; the aircraft came from the native
`trainer()` factory. No frozen trace or tolerance was edited.

The four JSON files contain the actual old native serializer output, and all
four parse and write back to the same bytes. At capture time serde_json's
default decimal parser read the aircraft's stall_clean one ulp off, so a
definition loaded from JSON hashed differently from the factory one. The
workspace now enables serde_json's `float_roundtrip`, which parses every decimal
to the nearest binary64. A JSON-loaded aircraft is now equal to the factory one,
digest included.

The corresponding `vfs-sim/tests/fixtures/m3-legacy` files preserve one complete
v2 recording as inspectable hexadecimal text, with its original canonical
aircraft/body/terrain digests. Tests decode, validate and re-encode every byte,
then construct a new recording from the old body and compare again. This covers
the exact-bit codec independently of decimal JSON parsing.

The separate `m3-systems/complete.json` file exercises the new schema, including
every electrical consumer kind, all optional groups and bit 63 in masks. It is a
serialization example, not an aircraft performance configuration.
