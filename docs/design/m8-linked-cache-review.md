# The cache folder behind a link: a review

27 December 2026, Claude2, at the lead's request. The change is `7a034c39`, by the lead, with its plan in `m8-linked-cache.md`. I read the code, ran its tests, planted faults and tried some links by hand.

**Yes, it can land.** I found no fault. One line isn't held by a test.

## Does following the way there weaken the refusal?

**No.** The refusal keeps the app from writing or deleting through a link that someone put **inside** the cache. That's as it was: `vector/cache.rs` still looks at every folder, on the real path.

- **It's followed once, at the start.** A folder turned into a link after that is refused.
- **The map was the only one that refused.** The elevation and the pictures have always written through a link on the way.
- **Clearing the cache was already so.** `cache::clear` takes the root's real path, compares it with the home folder's real path, and removes only what's the caches' own. Through a link to a folder with a player's own file in it, the tiles went and the file stayed.

| What I tried | What came out |
| --- | --- |
| A good link, and under it one to nothing (an unmounted disk) | Refused, with its reason, and nothing is made at the far end |
| Two good links, one under the other | Opens at the real folder |
| `..` after a link | Opens where the system itself would |
| A link to itself | Refused |
| A folder turned into a link after the start | Refused |
| A clear through a link to a folder with other files | Only the caches' own go |

## Can the lasting reason show when it shouldn't?

**No.** It's set in one place, where the worker ends before it has begun, so no tile can come after it. A new stream starts without it. With nothing wanted, nothing counts as failing, so the notice stays away.

**One case to know about:** a passing trouble at that moment also ends the worker for good, such as a file that another copy of the app removes while this one looks through the folder. That was so before too, and nobody was told. The notice is right then: there's no map until the app is started again. Trying again would be a change of its own, and I wouldn't do it now.

## Planted

| Fault | Caught |
| --- | --- |
| The real path taken always | yes |
| Only the folder itself looked at | yes |
| The parts that don't exist yet left out | yes |
| The reason cleared as the region moves | yes |
| The reason kept, and no tile failing | yes, by two tests |
| **`followed` not called in `get()`** | **no** |

The last is the line that puts it to use. Only LC5, by hand, would see it gone. It isn't worth holding the change for.

**Not checked:** Windows and macOS, and LC5's pictures.
