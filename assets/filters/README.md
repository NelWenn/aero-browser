# Block lists

What AERO’s protection knows. The lists are the work of their authors: `scripts/filters.py` only
resolves their include lines, writes `domain=site.*` out in full and leaves out the rules AERO can’t
apply. They ship next to AERO, in `filters`, as plain files anyone can read or replace.

| File | From | Licence |
| --- | --- | --- |
| `easylist.list` | [EasyList](https://easylist.to), by the EasyList authors | [GPL-3.0-or-later](https://www.gnu.org/licenses/gpl-3.0.html) or [CC BY-SA 3.0-or-later](https://creativecommons.org/licenses/by-sa/3.0/) |
| `easyprivacy.list` | [EasyPrivacy](https://easylist.to), by the EasyList authors | [GPL-3.0-or-later](https://www.gnu.org/licenses/gpl-3.0.html) or [CC BY-SA 3.0-or-later](https://creativecommons.org/licenses/by-sa/3.0/) |
| `liste-fr.list` | [Liste FR](https://github.com/easylist/listefr), by its authors | [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) |
| `ublock.list` | [uBlock filters](https://github.com/uBlockOrigin/uAssets), by Raymond Hill and contributors | GPL-3.0 |
| `danger.list` | uBlock filters, badware risks | GPL-3.0 |
| `neutral.list` | Harmless stand-ins for blocked scripts, from [uBlock Origin](https://github.com/gorhill/uBlock) 1.78.2 | GPL-3.0; `google-ima.js` is based on Mozilla code, [MPL-2.0](https://mozilla.org/MPL/2.0/) |

AERO changed these files on 27 December 2026, as described above, and nothing else in them. The text
of the GPL is in `LICENSE`, next to AERO.

AERO reads them with [adblock-rust](https://github.com/brave/adblock-rust), by Brave (MPL-2.0). None of
these projects is affiliated with AERO.

To update them:

```
python3 -I scripts/filters.py <folder for the downloads>
```
