# M3 legacy serialization baseline

Captured with the unmodified native shared types and recording codec at main
`3d90055`, before introducing any systems field. Inputs came from the existing
analytic derivative and autopilot fixtures; the aircraft came from the native
`trainer()` factory. No frozen trace or tolerance was edited.

The four JSON files contain the actual old native serializer output. Controls,
state and snapshot parse/write to the same bytes. The existing decimal parser
already changes some aircraft binary64 values on a JSON round-trip, so
`aircraft.roundtrip.json` captures that pre-change output separately. Tests
preserve both the original factory bytes and the old parse/write behavior; no
serde feature or parser change is hidden in this patch.

The corresponding `vfs-sim/tests/fixtures/m3-legacy` files preserve one complete
v2 recording as inspectable hexadecimal text, with its original canonical
aircraft/body/terrain digests. Tests decode, validate and re-encode every byte,
then construct a new recording from the old body and compare again. This covers
the exact-bit codec independently of decimal JSON parsing.

The separate `m3-systems/complete.json` file exercises the new schema, including
every electrical consumer kind, all optional groups and bit 63 in masks. It is a
serialization example, not an aircraft performance configuration.
