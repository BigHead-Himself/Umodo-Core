# How searches are written

The same text works in the search bar, in saved searches (`.seek`), in filters, in triggers and on the command line. Nothing in it can be wrong: what isn't understood is searched as text, with a hint.

| Written as | Finds |
| --- | --- |
| `blue sky` | names with both words in them |
| `"blue sky"` | names with exactly this in them |
| `blue \| sky`, `blue OR sky` | one or the other. With spaces around it, `\|` divides the whole search; without them, only the two words beside it: `a\|b c` |
| `!sky` | names without it |
| `<blue \| grey> sky` | `< >` keep things together |
| `*.png`, `img?.png`, `a**b` | `*` is any text within a name, `?` one letter, `**` also goes across folders |
| `@song`, `@file`, `@folder`, `@disk` | items of this kind. `@disk` is files and folders. `file:` and `folder:` work too |
| `#travel`, `#!live` | items with this tag, or without it. `#travel` also finds `#travel/2026` |
| `rating:>4`, `rating:3..4`, `rating:=5` | infos compared with a value |
| `artist:nina`, `artist:"Nina Simone"`, `artist:=Nina` | infos with this text in them, or exactly this |
| `city:rome;florence` | one of several |
| `rating:*`, `rating:""` | items that have this info, or don't |
| `size:>50mb`, `size:1kb..2kb` | `size:1mb` finds everything that shows as 1 MB |
| `dm:today`, `dm:last-week`, `dm:last7days`, `dm:<2h`, `dm:>1y`, `dm:2026-07` | when it was changed (`dm`) or made (`dc`). `<2h` is less than two hours ago |
| `ext:png;jpg`, `path:umodo`, `in:C:/Work`, `depth:3`, `children:0`, `length:>200` | files by their extension, folders in their path, the folder they are below, how deep they are, how much is in them, how long their path is |
| `is:hidden`, `!is:system` | what the disk says about them |
| `parent(@album year:1965)` | items whose parent is found by the search in brackets. Also `child`, `sibling`, `relative`, `ancestor`, `descendant`, or `p c s r` |
| `=size / length > 5000` | a formula over the infos that comes out true |
| `case:Blue`, `word:sky`, `start:img`, `end:old`, `whole:readme`, `regex:^\d+$` | how a text is compared |
| `count:200`, `dupe:name`, `distinct:artist` | at most 200; only those that share their name with another one; one for each artist |

Capital letters and accents don't count unless they are asked for with `case:` or `accents:`.
